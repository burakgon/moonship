//! A saved workspace through the same Projects calls as any client.
use super::*;

#[test]
fn bridge_push_requires_the_same_destination_tip_hooks_and_workspace() {
    let (there, here) = (Host::new(), Host::new());
    let repo = there.repo();
    let server = there.0.join("remote.git");
    git(&repo, &["init", "--bare", "-q", server.to_str().unwrap()]);
    git(&repo, &["remote", "add", "origin", server.to_str().unwrap()]);
    git(&repo, &["branch", "private"]);
    git(&repo, &["config", "push.default", "matching"]);
    git(&repo, &["config", "remote.origin.push", "refs/heads/private"]);
    let card = there.ok(&["projects", "add", repo.to_str().unwrap()]);
    let id = field(&card, "id");
    here.bridge_to(&there);
    let preview = || here.ok(&["--on", "studio", "projects", "push", id]);
    let first = preview();
    assert_eq!(first, there.ok(&["projects", "push", id]));
    assert_eq!(field(&first, "destination"), server.to_str().unwrap());
    assert_eq!(field(&first, "target"), "main");
    assert!(first.contains(r#""setUpstream":true"#));
    let refuse = |plan: &str| {
        here.fails(&["--on", "studio", "projects", "push", id, field(plan, "key")]);
        assert!(!server.join("refs/heads/main").exists());
    };
    git(&repo, &["commit", "--allow-empty", "-m", "Changed"]);
    refuse(&first);
    let second = preview();
    there.install("Orbit/.git/hooks/pre-push", "#!/bin/sh\nexit 0\n");
    // A hook of the Git folder runs once a person allowed it.
    there.allow_as_the_window(id, &repo);
    refuse(&second);
    let third = preview();
    assert!(third.contains(r#""hooks":true"#));
    let other = there.0.join("other.git");
    git(&repo, &["init", "--bare", "-q", other.to_str().unwrap()]);
    git(&repo, &["config", "remote.origin.pushurl", other.to_str().unwrap()]);
    refuse(&third);
    git(&repo, &["config", "--unset", "remote.origin.pushurl"]);
    let plan = preview();
    assert_eq!(field(&plan, "key").len(), 64);
    let result = here.ok(&["--on", "studio", "projects", "push", id, field(&plan, "key")]);
    assert_eq!(field(&result, "message"), "Pushed to origin/main.");
    assert!(!server.join("refs/heads/private").exists());
    assert_eq!(std::fs::read(server.join("refs/heads/main")).unwrap(), std::fs::read(repo.join(".git/refs/heads/main")).unwrap());
    assert!(preview().contains(r#""setUpstream":false"#));
}

#[test]
fn ask_cannot_confirm_a_push_here_or_over_a_bridge() {
    let (there, here) = (Host::new(), Host::new());
    let parent = here.ok(&["open", "--", "cat"]);
    here.bridge_to(&there);
    let prepare = |host: &Host| {
        let repo = host.0.join("Shipping");
        git(&host.0, &["init", "-q", "-b", "main", "Shipping"]);
        git(&repo, &["commit", "--allow-empty", "-m", "Base"]);
        let server = host.0.join("server.git");
        git(&repo, &["init", "--bare", "-q", server.to_str().unwrap()]);
        git(&repo, &["remote", "add", "origin", server.to_str().unwrap()]);
        let list = host.ok(&["projects", "add", repo.to_str().unwrap()]);
        let row = list.split(r#"{"id":""#).find(|row| row.contains("Shipping")).unwrap();
        let id = &row[..32];
        format!("projects push {id} {}", field(&host.ok(&["projects", "push", id]), "key"))
    };
    here.install(".config/moonship/agents/local", &format!(r#"#!/bin/sh
cat >/dev/null
unset MOONSHIP_TURN MOONSHIP_TERMINAL MOONSHIP_MODE
"$MOONSHIP_EXE" {} 2>&1
MOONSHIP_SETTINGS="$HOME/config/settings" "$MOONSHIP_EXE" --on studio {} 2>&1
echo done
"#, prepare(&here), prepare(&there)));
    let messages = here.ok(&["ask", "--parent", &parent, "local", "Check the branch"]);
    assert_eq!(messages.matches("Open Projects in the App or a shell").count(), 2, "{messages}");
    for host in [&here, &there] {
        assert!(!host.0.join("server.git/refs/heads/main").exists(), "{messages}");
    }
}

#[test]
fn commit_staged_files_on_a_saved_workspace_without_a_terminal() {
    let (there, here) = (Host::new(), Host::new());
    let repo = there.repo();
    git(&repo, &["config", "user.name", "Test"]);
    git(&repo, &["config", "user.email", "test@example.invalid"]);
    let card = there.ok(&["projects", "add", repo.to_str().unwrap()]);
    let id = field(&card, "id");
    here.bridge_to(&there);
    let preview = || here.ok(&["--on", "studio", "projects", "commit", id]);
    std::fs::write(repo.join("notes"), "one\n").unwrap();
    git(&repo, &["add", "notes"]);
    let first = preview();
    assert!(first.contains(r#""paths":["notes"]"#));
    std::fs::write(repo.join("notes"), "two\n").unwrap();
    git(&repo, &["add", "notes"]);
    here.fails(&["--on", "studio", "projects", "commit", id, field(&first, "key"), "Notes"]);
    let current = preview();
    std::fs::write(repo.join("notes"), "three\n").unwrap();
    let args = ["--on", "studio", "projects", "commit", id, field(&current, "key"), "Notes"];
    assert_eq!(field(&here.ok(&args), "message"), "Committed on main.");
    here.fails(&args);
    assert!(there.ok(&["layout"]).is_empty());
    git(&repo, &["diff", "--cached", "--exit-code"]);
}

/// A saved repository with three files, whose owner can commit.
fn with_files() -> (Host, PathBuf, String) {
    let host = Host::new();
    let (repo, id) = host.saved_repo();
    git(&repo, &["config", "user.name", "Test"]);
    git(&repo, &["config", "user.email", "test@example.invalid"]);
    for name in ["kept", "main.rs", "old"] {
        std::fs::write(repo.join(name), "one\n").unwrap();
    }
    std::fs::write(repo.join(".gitignore"), "*.log\n").unwrap();
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-q", "-m", "Files"]);
    (host, repo, id)
}

fn told(folder: &std::path::Path, args: &[&str]) -> String {
    let out = Command::new(crate::which::git()).env_clear().env("HOME", folder).current_dir(folder).args(args).output().unwrap();
    assert!(out.status.success(), "{args:?}: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap()
}

#[test]
fn a_commit_preview_tells_what_is_not_staged_and_names_the_first_commit_of_a_workspace() {
    let (host, repo, source) = with_files();
    let name = "Skip frames nothing changed in";
    host.ok(&["projects", "create", &source, name]);
    let list = host.ok(&["projects", "list"]);
    let row = list.split(r#"{"id":""#).find(|row| row.contains(name)).unwrap();
    let (id, folder) = (&row[..32], PathBuf::from(field(row, "folder")));
    let preview = |id: &str| host.ok(&["projects", "commit", id]);
    assert!(host.fails(&["projects", "commit", id]).contains("Nothing changed"));
    std::fs::write(folder.join("main.rs"), "two\n").unwrap();
    git(&folder, &["add", "main.rs"]);
    std::fs::write(folder.join("main.rs"), "three\n").unwrap();
    std::fs::write(folder.join("notes.txt"), "new\n").unwrap();
    std::fs::write(folder.join("trace.log"), "ignored\n").unwrap();
    std::fs::remove_file(folder.join("old")).unwrap();
    let first = preview(id);
    assert!(first.contains(r#""paths":["main.rs"],"unstaged":["main.rs","old","notes.txt"]"#), "{first}");
    assert_eq!(field(&first, "message"), name);
    // With nothing staged there is still something to choose from.
    git(&folder, &["reset", "-q"]);
    assert!(preview(id).contains(r#""paths":[],"unstaged":["main.rs","old","notes.txt"]"#));
    host.fails(&["projects", "commit", id, field(&preview(id), "key"), "Nothing staged"]);
    git(&folder, &["commit", "-q", "--allow-empty", "-m", "Mine"]);
    assert_eq!(field(&preview(id), "message"), "");
    // The project's own folder has no branch of its own.
    std::fs::write(repo.join("kept"), "two\n").unwrap();
    assert_eq!(field(&preview(&source), "message"), "");
}

#[test]
fn chosen_files_are_committed_as_they_are_on_disk_and_everything_else_stays() {
    let (host, repo, id) = with_files();
    let here = Host::new();
    here.bridge_to(&host);
    for name in ["part", "staged", "loose"] {
        std::fs::write(repo.join(name), "one\n").unwrap();
    }
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-q", "-m", "More"]);
    for name in ["part", "staged"] {
        std::fs::write(repo.join(name), "staged\n").unwrap();
    }
    git(&repo, &["add", "part", "staged"]);
    for name in ["part", "staged", "loose", "main.rs", "new", "other"] {
        std::fs::write(repo.join(name), "on disk\n").unwrap();
    }
    std::fs::remove_file(repo.join("old")).unwrap();
    let plan = here.ok(&["--on", "studio", "projects", "commit", &id]);
    // An agent goes on writing while the message is typed.
    std::fs::write(repo.join("main.rs"), "newest\n").unwrap();
    std::fs::write(repo.join("later"), "not in the preview\n").unwrap();
    let args = ["--on", "studio", "projects", "commit", &id, field(&plan, "key"), "Chosen", "--", "main.rs", "new", "old", "part"];
    assert_eq!(field(&here.ok(&args), "message"), "Committed on main.");
    assert_eq!(told(&repo, &["show", "--format=%s", "--name-status", "HEAD"]), "Chosen\n\nM\tmain.rs\nA\tnew\nD\told\nM\tpart\n");
    assert_eq!(told(&repo, &["show", "HEAD:main.rs"]), "newest\n");
    assert_eq!(told(&repo, &["show", "HEAD:part"]), "on disk\n");
    assert_eq!(told(&repo, &["show", ":staged"]), "staged\n");
    assert_eq!(told(&repo, &["status", "--porcelain"]), " M loose\nMM staged\n?? later\n?? other\n");
    // A confirmation is used up: the tip moved.
    here.fails(&args);
}

#[test]
fn chosen_files_need_the_branch_tip_and_index_of_the_preview() {
    let (host, repo, id) = with_files();
    std::fs::write(repo.join("main.rs"), "two\n").unwrap();
    std::fs::write(repo.join("kept"), "two\n").unwrap();
    let changes: [&[&str]; 3] = [&["add", "kept"], &["commit", "-q", "--allow-empty", "-m", "Another"], &["switch", "-q", "-c", "elsewhere"]];
    for change in changes {
        let plan = host.ok(&["projects", "commit", &id]);
        git(&repo, change);
        let tip = told(&repo, &["rev-parse", "HEAD"]);
        let error = host.fails(&["projects", "commit", &id, field(&plan, "key"), "Old", "--", "main.rs"]);
        assert!(error.contains("changed since the preview"), "{change:?}: {error}");
        assert_eq!(told(&repo, &["rev-parse", "HEAD"]), tip);
    }
}

#[test]
fn only_changed_files_can_be_chosen_and_names_are_never_patterns() {
    let (host, repo, id) = with_files();
    std::fs::create_dir(repo.join("src")).unwrap();
    for name in ["src/a", "*", "--all", ":(top)main.rs", "İş 1", "trace.log"] {
        std::fs::write(repo.join(name), "new\n").unwrap();
    }
    std::fs::write(repo.join("main.rs"), "two\n").unwrap();
    std::fs::write(host.0.join("outside"), "private\n").unwrap();
    let plan = host.ok(&["projects", "commit", &id]);
    let commit = ["projects", "commit", &id, field(&plan, "key"), "Chosen", "--"];
    let before = told(&repo, &["status", "--porcelain"]);
    for wrong in ["src", ".", "", "../outside", "/etc/hosts", "trace.log", "gone", ".git/config"] {
        host.fails(&[&commit[..], &["main.rs", wrong]].concat());
    }
    // No paths at all is not the same as everything that is staged.
    host.fails(&commit);
    // A file that has no change left has nothing to commit.
    host.fails(&[&commit[..], &["kept"]].concat());
    assert_eq!(told(&repo, &["status", "--porcelain"]), before);
    host.ok(&[&commit[..], &["kept", "*", "--all", ":(top)main.rs", "İş 1"]].concat());
    assert_eq!(told(&repo, &["-c", "core.quotePath=false", "show", "--format=", "--name-only", "HEAD"]), "*\n--all\n:(top)main.rs\nİş 1\n");
    assert_eq!(told(&repo, &["status", "--porcelain"]), " M main.rs\n?? src/\n");
}

#[test]
fn a_hook_that_refuses_chosen_files_leaves_the_index_as_it_was() {
    let (host, repo, id) = with_files();
    host.install("Orbit/.git/hooks/pre-commit", "#!/bin/sh\ngit diff --cached --name-only > \"$HOME/seen\"\nexit 1\n");
    host.allow_as_the_window(&id, &repo);
    std::fs::write(repo.join("kept"), "staged\n").unwrap();
    git(&repo, &["add", "kept"]);
    std::fs::write(repo.join("main.rs"), "two\n").unwrap();
    std::fs::write(repo.join("new"), "new\n").unwrap();
    let before = told(&repo, &["status", "--porcelain"]);
    let plan = host.ok(&["projects", "commit", &id]);
    assert!(plan.contains(r#""hooks":true"#));
    host.fails(&["projects", "commit", &id, field(&plan, "key"), "Refused", "--", "main.rs", "new"]);
    assert_eq!(std::fs::read_to_string(host.0.join("seen")).unwrap(), "main.rs\nnew\n");
    assert_eq!(told(&repo, &["status", "--porcelain"]), before);
    assert_eq!(told(&repo, &["log", "-1", "--format=%s"]), "Files\n");
}

#[test]
fn a_hook_that_formats_a_chosen_file_leaves_nothing_behind() {
    let (host, repo, id) = with_files();
    host.install("Orbit/.git/hooks/pre-commit", "#!/bin/sh\necho formatted > main.rs\necho formatted > new\ngit add main.rs new\n");
    host.allow_as_the_window(&id, &repo);
    std::fs::write(repo.join("main.rs"), "rough\n").unwrap();
    std::fs::write(repo.join("new"), "rough\n").unwrap();
    std::fs::write(repo.join("kept"), "staged\n").unwrap();
    git(&repo, &["add", "kept"]);
    let plan = host.ok(&["projects", "commit", &id]);
    host.ok(&["projects", "commit", &id, field(&plan, "key"), "Formatted", "--", "main.rs", "new"]);
    assert_eq!(told(&repo, &["show", "HEAD:main.rs"]), "formatted\n");
    assert_eq!(told(&repo, &["status", "--porcelain"]), "M  kept\n");
}

#[test]
fn a_file_that_became_a_folder_and_a_repository_inside_are_left_to_git() {
    let (host, repo, id) = with_files();
    std::fs::remove_file(repo.join("main.rs")).unwrap();
    std::fs::create_dir(repo.join("main.rs")).unwrap();
    std::fs::write(repo.join("main.rs/part"), "new\n").unwrap();
    std::fs::write(repo.join("kept"), "two\n").unwrap();
    git(&repo, &["init", "-q", "inner"]);
    std::fs::write(repo.join("inner/file"), "its own\n").unwrap();
    let plan = host.ok(&["projects", "commit", &id]);
    assert!(plan.contains(r#""paths":[],"unstaged":["kept","main.rs","main.rs/part"]"#), "{plan}");
    let ship = host.ok(&["projects", "ship", &id]);
    assert_eq!((integer(&ship, "files"), field(&ship, "next")), (3, "commit"), "{ship}");
    let before = told(&repo, &["status", "--porcelain"]);
    let commit = ["projects", "commit", &id, field(&plan, "key"), "Chosen", "--"];
    let error = host.fails(&[&commit[..], &["kept", "main.rs", "main.rs/part"]].concat());
    assert!(error.contains("became a folder"), "{error}");
    assert_eq!(told(&repo, &["status", "--porcelain"]), before);
    host.ok(&[&commit[..], &["kept"]].concat());
    assert_eq!(told(&repo, &["show", "--format=", "--name-only", "HEAD"]), "kept\n");
}

#[test]
fn renamed_files_and_the_first_commit_of_a_repository_can_be_chosen() {
    let (host, repo, id) = with_files();
    git(&repo, &["mv", "main.rs", "start.rs"]);
    let plan = host.ok(&["projects", "commit", &id]);
    assert!(plan.contains(r#""paths":["main.rs","start.rs"],"unstaged":[]"#), "{plan}");
    host.ok(&["projects", "commit", &id, field(&plan, "key"), "Rename", "--", "main.rs", "start.rs"]);
    assert_eq!(told(&repo, &["show", "--format=", "--name-status", "-M", "HEAD"]), "R100\tmain.rs\tstart.rs\n");
    assert_eq!(told(&repo, &["status", "--porcelain"]), "");
    let empty = host.0.join("Empty");
    git(&host.0, &["init", "-q", "-b", "main", "Empty"]);
    git(&empty, &["config", "user.name", "Test"]);
    git(&empty, &["config", "user.email", "test@example.invalid"]);
    let list = host.ok(&["projects", "add", empty.to_str().unwrap()]);
    let id = &list.split(r#"{"id":""#).find(|row| row.contains("Empty")).unwrap()[..32];
    std::fs::write(empty.join("a"), "a\n").unwrap();
    std::fs::write(empty.join("b"), "b\n").unwrap();
    let plan = host.ok(&["projects", "commit", id]);
    assert_eq!(field(&plan, "head"), "");
    host.ok(&["projects", "commit", id, field(&plan, "key"), "Start", "--", "a"]);
    assert_eq!(told(&empty, &["show", "--format=%s", "--name-only", "HEAD"]), "Start\n\na\n");
    assert_eq!(told(&empty, &["status", "--porcelain"]), "?? b\n");
}

#[test]
fn many_long_names_can_be_chosen_over_a_bridge() {
    let (host, repo, id) = with_files();
    let here = Host::new();
    here.bridge_to(&host);
    let folder = repo.join("a folder with a long name/and another inside it");
    std::fs::create_dir_all(&folder).unwrap();
    let names: Vec<_> = (0..700).map(|n| format!("a folder with a long name/and another inside it/file number {n:04}.txt")).collect();
    for name in &names {
        std::fs::write(repo.join(name), "x\n").unwrap();
    }
    let plan = here.ok(&["--on", "studio", "projects", "commit", &id]);
    let mut args = vec!["--on", "studio", "projects", "commit", &id, field(&plan, "key"), "Many", "--"];
    args.extend(names.iter().map(String::as_str));
    here.ok(&args);
    assert_eq!(told(&repo, &["show", "--format=", "--name-only", "HEAD"]).lines().count(), 700);
    assert_eq!(told(&repo, &["status", "--porcelain"]), "");
}

#[test]
fn local_step_counts_each_path_once_and_remembers_the_chosen_start() {
    let host = Host::new();
    let main = host.repo();
    git(&main, &["remote", "add", "origin", "https://github.com/team/Orbit.git"]);
    let source = field(&host.ok(&["projects", "add", main.to_str().unwrap()]), "id").to_owned();
    host.install("bin/gh", "#!/bin/sh\ntouch \"$HOME/network\"\nexit 1\n");
    git(&main, &["switch", "-c", "release"]);
    std::fs::write(main.join("notes"), "old\n").unwrap();
    git(&main, &["add", "notes"]);
    git(&main, &["commit", "-m", "Release"]);
    git(&main, &["switch", "main"]);
    let bases = host.ok(&["projects", "bases", &source]);
    let key = bases.split_once(r#""name":"release""#).unwrap().0.rsplit_once(r#""key":""#).unwrap().1;
    host.ok(&["projects", "create", &source, "Sidebar review", "--base", &key[..64]]);
    let folder = PathBuf::from(field(&bases, "destination")).join("sidebar-review");
    let list = host.ok(&["projects", "list"]);
    let id = &list.split(r#"{"id":""#).find(|row| row.contains("Sidebar review")).unwrap()[..32];
    let read = || host.ok(&["projects", "ship", id]);
    let initial = read();
    assert_eq!(field(&initial, "branch"), "ms/sidebar-review");
    assert_eq!(field(&initial, "base"), "release");
    assert_eq!(integer(&initial, "ahead"), 0);
    assert_eq!(field(&initial, "next"), "none");
    git(&folder, &["commit", "--allow-empty", "-m", "One"]);
    let ready = read();
    assert_eq!(field(&ready, "next"), "push");
    assert_eq!(integer(&ready, "ahead"), 1);
    assert!(ready.contains(r#""published":false"#) && ready.contains(r#""refresh":true"#));
    std::fs::write(folder.join("notes"), "first\n").unwrap();
    git(&folder, &["add", "notes"]);
    std::fs::write(folder.join("notes"), "second\nthird\n").unwrap();
    std::fs::write(folder.join("new"), "one\ntwo").unwrap();
    std::fs::write(folder.join("binary"), b"a\0b\n").unwrap();
    let dirty = read();
    assert_eq!(field(&dirty, "next"), "commit");
    assert_eq!(integer(&dirty, "files"), 3);
    assert_eq!(integer(&dirty, "added"), 4);
    assert_eq!(integer(&dirty, "removed"), 1);
    assert!(!host.0.join("network").exists());
}

#[test]
fn status_explains_plain_unborn_missing_remote_busy_and_other_servers() {
    let host = Host::new();
    let plain = host.ok(&["projects", "add", "~"]);
    let id = field(&plain, "id");
    let read = || host.ok(&["projects", "ship", id]);
    assert!(field(&read(), "reason").contains("git init"));
    git(&host.0, &["init", "-q", "-b", "main"]);
    std::fs::write(host.0.join(".gitignore"), "r/\nstate/\n").unwrap();
    git(&host.0, &["add", ".gitignore"]);
    let first = read();
    assert_eq!(field(&first, "next"), "commit", "{first}");
    assert_eq!(integer(&first, "added"), 2);
    git(&host.0, &["commit", "-m", "Start"]);
    git(&host.0, &["switch", "-q", "-c", "first"]);
    git(&host.0, &["commit", "-q", "--allow-empty", "-m", "Mine"]);
    assert!(field(&read(), "reason").contains("remote"));
    git(&host.0, &["switch", "-q", "main"]);
    git(&host.0, &["remote", "add", "origin", "https://example.invalid/team/Orbit"]);
    assert_eq!(field(&read(), "next"), "push");
    git(&host.0, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
    let published = read();
    assert_eq!((field(&published, "next"), field(&published, "reason")), ("none", ""));
    assert!(published.contains(r#""refresh":false"#));
    // Only a branch with something of its own has anything to open there.
    git(&host.0, &["switch", "-q", "-c", "topic"]);
    git(&host.0, &["update-ref", "refs/remotes/origin/topic", "HEAD"]);
    assert_eq!(field(&read(), "reason"), "");
    git(&host.0, &["commit", "-q", "--allow-empty", "-m", "Mine"]);
    git(&host.0, &["update-ref", "refs/remotes/origin/topic", "HEAD"]);
    assert!(field(&read(), "reason").contains("server"), "{}", read());
    git(&host.0, &["switch", "-q", "main"]);
    std::fs::write(host.0.join(".git/MERGE_HEAD"), "busy").unwrap();
    std::fs::write(host.0.join("changes"), "work\n").unwrap();
    let busy = read();
    assert_eq!(field(&busy, "next"), "none");
    assert!(field(&busy, "reason").contains("Finish"));
    assert_eq!(integer(&busy, "files"), 1);
}

#[test]
fn a_reason_is_only_given_for_a_step_somebody_can_want() {
    let host = Host::new();
    let repo = host.0.join("Orbit");
    git(&host.0, &["init", "-q", "-b", "main", "Orbit"]);
    let id = field(&host.ok(&["projects", "add", repo.to_str().unwrap()]), "id").to_owned();
    let told = || {
        let ship = host.ok(&["projects", "ship", &id]);
        (field(&ship, "next").to_owned(), field(&ship, "reason").to_owned())
    };
    let nothing = ("none".to_owned(), String::new());
    let commit = |name: &str| git(&repo, &["commit", "-q", "--allow-empty", "-m", name]);
    // Nothing was ever committed, and nothing is there to commit.
    assert_eq!(told(), nothing);
    // Nobody asked to push a project that has no remote. Who asks is told.
    commit("Start");
    assert_eq!(told(), nothing);
    let asked = host.run(&["projects", "pr", &id]);
    assert!(!asked.status.success() && String::from_utf8_lossy(&asked.stderr).contains("Add a Git remote"), "{asked:?}");
    git(&repo, &["switch", "-q", "-c", "topic"]);
    assert_eq!(told(), nothing);
    commit("Mine");
    assert!(told().1.contains("Add a Git remote"), "{told:?}", told = told());
    // With a remote it is asked for, also where that cannot be used.
    git(&repo, &["switch", "-q", "main"]);
    git(&repo, &["remote", "add", "origin", "http://example.invalid/Orbit"]);
    assert!(told().1.contains("Use one HTTPS"), "{told:?}", told = told());
    git(&repo, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
    assert_eq!(told(), nothing);
    commit("More");
    assert!(told().1.contains("Use one HTTPS"), "{told:?}", told = told());
    // That others went on matters once something is to go there, too.
    git(&repo, &["remote", "set-url", "origin", "https://example.invalid/team/Orbit"]);
    git(&repo, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
    git(&repo, &["reset", "-q", "--hard", "HEAD~1"]);
    assert_eq!(told(), nothing);
    commit("Apart");
    assert!(told().1.contains("up to date"), "{told:?}", told = told());
    git(&repo, &["switch", "-q", "-c", "shared", "main~1"]);
    commit("Ours");
    commit("Theirs");
    git(&repo, &["update-ref", "refs/remotes/origin/shared", "HEAD"]);
    git(&repo, &["reset", "-q", "--hard", "HEAD~1"]);
    assert!(told().1.contains("up to date"), "{told:?}", told = told());
    git(&repo, &["reset", "-q", "--hard", "HEAD~1"]);
    assert_eq!(told(), nothing);
    git(&repo, &["switch", "-q", "main"]);
    git(&repo, &["remote", "set-url", "origin", "http://example.invalid/Orbit"]);
    // Looking at an old version needs no branch. What is committed there does.
    git(&repo, &["checkout", "-q", "--detach", "HEAD~1"]);
    assert_eq!(told(), nothing);
    commit("Loose");
    assert!(told().1.contains("Check out a branch"), "{told:?}", told = told());
    // So do programs that this repository's own settings run, until they
    // are allowed. A setting that runs nothing asks nothing.
    git(&repo, &["config", "http.postBuffer", "524288000"]);
    git(&repo, &["config", "core.sshCommand", "ssh -i team.key"]);
    git(&repo, &["switch", "-q", "main"]);
    assert!(told().1.contains("run programs"), "{told:?}", told = told());
    git(&repo, &["update-ref", "refs/remotes/origin/main", "main"]);
    assert_eq!(told(), nothing);
    git(&repo, &["config", "--unset", "core.sshCommand"]);
    // What is under way has to be finished, whatever changed.
    git(&repo, &["switch", "-q", "main"]);
    std::fs::write(repo.join(".git/MERGE_HEAD"), "busy").unwrap();
    assert!(told().1.contains("Finish"), "{told:?}", told = told());
}

#[test]
fn what_github_would_be_asked_for_is_the_only_thing_to_miss_it_for() {
    let t = Topic::new();
    let untold = |why: &str| {
        let ship = t.refresh();
        assert_eq!((field(&ship, "next"), field(&ship, "reason")), ("none", ""), "{why}: {ship}");
    };
    git(&t.folder, &["update-ref", "refs/remotes/origin/main", "main"]);
    git(&t.folder, &["config", "branch.topic.moonshipbase", "main"]);
    // The starting branch matters once there is something to open.
    let without_base = t.reply("").replace(&format!(r#""base":{{"name":"main","target":{{"oid":"{}"}}}}"#, t.base), r#""base":null"#);
    t.save(&without_base);
    assert!(field(&t.refresh(), "reason").contains("starting branch"), "{}", t.refresh());
    git(&t.folder, &["reset", "-q", "--hard", "main"]);
    t.save(&without_base.replace(&t.tip, &t.base));
    untold("an empty branch has nothing to open");
    // Signed out, a branch that is there still has something to ask for.
    std::fs::write(t.host.0.join("signed-out"), "").unwrap();
    git(&t.folder, &["update-ref", "refs/remotes/origin/topic", "topic"]);
    assert!(field(&t.refresh(), "reason").contains("gh auth login"), "{}", t.refresh());
    git(&t.folder, &["update-ref", "-d", "refs/remotes/origin/topic"]);
    untold("a branch only this computer has");
    git(&t.folder, &["switch", "-q", "main"]);
    untold("the project's own branch");
    let next = |expected: &str, silent: bool, why: &str| {
        let ship = t.refresh();
        assert_eq!((field(&ship, "next"), field(&ship, "reason").is_empty()), (expected, silent), "{why}: {ship}");
    };
    std::fs::write(t.folder.join("notes"), "one\n").unwrap();
    next("commit", true, "a file to commit on the project's own branch");
    git(&t.folder, &["switch", "-q", "topic"]);
    next("commit", true, "a branch that was never pushed");
    git(&t.folder, &["update-ref", "refs/remotes/origin/topic", "topic"]);
    next("commit", false, "one that can have a pull request, which is missing now");
    std::fs::remove_file(t.folder.join("notes")).unwrap();
    git(&t.folder, &["switch", "-q", "main"]);
    git(&t.folder, &["commit", "-q", "--allow-empty", "-m", "Straight to main"]);
    next("push", true, "a push to the project's own branch");
    git(&t.folder, &["reset", "-q", "--hard", "HEAD~1"]);
    // Somebody merged there, and nothing waits here for that.
    std::fs::remove_file(t.host.0.join("signed-out")).unwrap();
    let unseen = |text: String, branch: &str| {
        let head = format!(r#""head":{{"name":"topic","target":{{"oid":"{}"}}}}"#, t.tip);
        assert!(text.contains(&head), "{text}");
        text.replace(&head, &format!(r#""head":{{"name":"{branch}","target":{{"oid":"2222222222222222222222222222222222222222"}}}}"#))
    };
    t.save(&unseen(t.reply(""), "main"));
    untold("a project that is behind GitHub");
    // Its pull request can still be looked at.
    git(&t.folder, &["switch", "-q", "topic"]);
    git(&t.folder, &["reset", "-q", "--hard", &t.tip]);
    git(&t.folder, &["update-ref", "refs/remotes/origin/topic", "topic"]);
    let updated = t.pr("OPEN", "SUCCESS").replace(&t.tip, "2222222222222222222222222222222222222222");
    t.save(&unseen(t.reply(&updated), "topic"));
    next("view", true, "a pull request GitHub brought up to date");
    t.save(&unseen(t.reply(""), "topic"));
    next("none", false, "a pull request to open waits for what others pushed");
}

#[test]
fn each_changed_file_comes_once_with_its_own_lines_against_the_last_commit() {
    let (host, repo, id) = with_files();
    std::fs::write(repo.join("long"), "1\n2\n3\n4\n5\n6\n").unwrap();
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-q", "-m", "Long"]);
    git(&repo, &["mv", "long", "longer"]);
    std::fs::write(repo.join("longer"), "1\n2\n3\n4\n5\n6\n7\n").unwrap();
    std::fs::write(repo.join("main.rs"), "staged\n").unwrap();
    git(&repo, &["add", "main.rs"]);
    std::fs::write(repo.join("main.rs"), "one\ntwo\nthree\n").unwrap();
    std::fs::remove_file(repo.join("old")).unwrap();
    std::fs::create_dir(repo.join("docs")).unwrap();
    std::fs::write(repo.join("docs/\"new\" file"), "a\nb").unwrap();
    std::fs::write(repo.join("picture"), b"a\0b\n").unwrap();
    let all = host.ok(&["projects", "ship", &id]);
    let rows = [
        r#"{"path":"docs/\"new\" file","from":"","status":"A","staged":false,"unstaged":true,"added":2,"removed":0}"#,
        // Staged in part: each half's own lines too, at the row's end (0.31);
        // the staged rename moved six lines and changed none of them.
        r#"{"path":"longer","from":"long","status":"R","staged":true,"unstaged":true,"added":1,"removed":0,"stagedLines":[0,0],"unstagedLines":[1,0]}"#,
        r#"{"path":"main.rs","from":"","status":"M","staged":true,"unstaged":true,"added":2,"removed":0,"stagedLines":[1,1],"unstagedLines":[3,1]}"#,
        r#"{"path":"old","from":"","status":"D","staged":false,"unstaged":true,"added":0,"removed":1}"#,
        r#"{"path":"picture","from":"","status":"A","staged":false,"unstaged":true,"added":null,"removed":null}"#,
    ].join(",");
    assert!(all.contains(&format!(r#""changes":[{rows}]"#)), "{all}");
    assert_eq!([integer(&all, "files"), integer(&all, "added"), integer(&all, "removed")], [5, 5, 1], "{all}");
    assert!(all.contains(r#""git":true"#) && all.contains(r#""linesComplete":true"#));
    git(&repo, &["reset", "-q", "--hard"]);
    git(&repo, &["clean", "-fdq"]);
    let clean = host.ok(&["projects", "ship", &id]);
    assert!(clean.contains(r#""changes":[]"#) && clean.contains(r#""commits":null"#), "{clean}");
    // Between two commits there is no branch, but still something to see.
    git(&repo, &["checkout", "-q", "--detach"]);
    std::fs::write(repo.join("main.rs"), "detached\n").unwrap();
    let loose = host.ok(&["projects", "ship", &id]);
    assert!(loose.contains(r#""path":"main.rs""#) && loose.contains(r#""added":1,"removed":1"#), "{loose}");
    assert_eq!((field(&loose, "next"), integer(&loose, "files")), ("none", 1));
    assert!(field(&loose, "reason").contains("Check out a branch"));
}

#[test]
fn a_branch_lists_its_own_commits_and_what_they_come_to() {
    let (host, repo, id) = with_files();
    let read = || host.ok(&["projects", "ship", &id]);
    git(&repo, &["switch", "-q", "-c", "topic"]);
    assert!(read().contains(r#""list":[],"more":false,"added":0,"removed":0}"#), "{}", read());
    let commit = |name: &str, text: &str| {
        std::fs::write(repo.join("kept"), text).unwrap();
        git(&repo, &["commit", "-q", "-am", name]);
    };
    commit("First \"try\"", "one\ntwo\n");
    commit("Second", "three\n");
    // What others did on the base since does not count as this branch's.
    git(&repo, &["switch", "-q", "main"]);
    std::fs::write(repo.join("main.rs"), "elsewhere\n").unwrap();
    git(&repo, &["commit", "-q", "-am", "Theirs"]);
    git(&repo, &["switch", "-q", "topic"]);
    let two = read();
    let commits = two.split_once(r#""commits":"#).unwrap().1;
    assert_eq!(commits.matches(r#""subject":"#).count(), 2, "{two}");
    assert!(commits.find("Second") < commits.find(r#"First \"try\""#), "{two}");
    assert!(commits.contains(r#""more":false,"added":1,"removed":1"#), "{two}");
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    assert!(now - integer(commits, "time") < 60);
    for n in 0..49 {
        git(&repo, &["commit", "-q", "--allow-empty", "-m", &format!("More {n}")]);
    }
    let many = read();
    assert_eq!(many.matches(r#""subject":"#).count(), 50);
    assert!(many.contains(r#""more":true"#));
}

struct Topic {
    host: Host,
    folder: PathBuf,
    id: String,
    tip: String,
    base: String,
}

impl Topic {
    fn new() -> Self {
        let host = Host::new();
        let folder = host.repo();
        git(&folder, &["remote", "add", "origin", "git@github.com:team/Orbit.git"]);
        git(&folder, &["switch", "-c", "topic"]);
        git(&folder, &["commit", "--allow-empty", "-m", "Fix the search bar"]);
        let id = field(&host.ok(&["projects", "add", folder.to_str().unwrap()]), "id").into();
        let hash = |branch: &str| std::fs::read_to_string(folder.join(".git/refs/heads").join(branch)).unwrap().trim().to_owned();
        let (tip, base) = (hash("topic"), hash("main"));
        host.install("bin/gh", include_str!("ship-gh"));
        Self { host, folder, id, tip, base }
    }

    fn refresh(&self) -> String {
        self.host.ok(&["projects", "ship", &self.id, "--refresh"])
    }

    fn reply(&self, pulls: &str) -> String {
        let text = format!(r#"{{"data":{{"repository":{{
          "id":"R_123","nameWithOwner":"team/Orbit","viewerPermission":"WRITE",
          "defaultBranchRef":{{"name":"main","target":{{"oid":"{base}"}}}},
          "base":{{"name":"main","target":{{"oid":"{base}"}}}},
          "head":{{"name":"topic","target":{{"oid":"{head}"}}}},
          "pullRequestTemplates":[],
          "pullRequests":{{"nodes":[{pulls}],"pageInfo":{{"hasNextPage":false}}}}
        }}}}}}"#, base = self.base, head = self.tip);
        self.save(&text);
        text
    }

    fn save(&self, text: &str) {
        std::fs::write(self.host.0.join("reply"), text).unwrap();
    }

    fn pr(&self, state: &str, check: &str) -> String {
        format!(r#"{{"number":12,"url":"https://github.com/team/Orbit/pull/12","title":"Search",
        "isCrossRepository":false,"headRefName":"topic","headRefOid":"{head}","baseRefName":"main",
        "state":"{state}","isDraft":false,"commits":{{"nodes":[{{"commit":{{"oid":"{head}",
        "statusCheckRollup":{{"state":"{check}"}}}}}}]}}}}"#, head = self.tip)
    }
}

#[test]
fn github_updates_only_the_branch_in_this_repository_and_keeps_git_on_failure() {
    let t = Topic::new();
    t.reply("");
    assert_eq!(field(&t.refresh(), "next"), "open");
    for (state, check, expected) in [("OPEN", "PENDING", "running"), ("OPEN", "FAILURE", "failing"), ("CLOSED", "SUCCESS", "passing")] {
        let pull = t.pr(state, check);
        let fork = pull.replace("false", "true").replace("Search", "Someone else");
        t.reply(&format!("{fork},{pull}"));
        let view = t.refresh();
        assert_eq!(field(&view, "next"), "view", "{view}");
        assert!(view.contains(r#""published":true"#) && view.contains(r#""checked":true"#));
        assert_eq!(field(&view, "title"), "Search");
        assert_eq!(field(&view, "state"), state.to_lowercase());
        assert_eq!(field(&view, "checks"), expected);
        assert_eq!(integer(&view, "ahead"), 0);
        assert_eq!(integer(&view, "number"), 12);
    }
    t.reply(&t.pr("OPEN", "PENDING").replace(r#""isDraft":false"#, r#""isDraft":true"#));
    assert_eq!(field(&t.refresh(), "state"), "draft");
    t.reply(&t.pr("OPEN", "SUCCESS").replace("team/Orbit/pull/12", "someone/else/pull/12"));
    let blocked = t.refresh();
    assert!(blocked.contains(r#""pr":null"#) && !blocked.contains("someone"));
    let denied = t.reply("");
    t.save(&denied.replace("WRITE", "READ").replace(
        &format!(r#""head":{{"name":"topic","target":{{"oid":"{}"}}}}"#, t.tip), r#""head":null"#));
    let denied = t.refresh();
    assert!(field(&denied, "reason").contains("access"), "{denied}");
    std::fs::write(t.host.0.join("signed-out"), "").unwrap();
    let offline = t.refresh();
    assert!(field(&offline, "reason").contains("gh auth login") && !offline.contains("private-account"));
    assert_eq!(field(&offline, "branch"), "topic");
    assert_eq!(integer(&offline, "ahead"), 1);
    assert!(offline.contains(r#""checked":false"#));
}

#[test]
fn a_slow_lookup_leaves_the_bridge_free_and_cannot_hide_new_edits() {
    use std::process::Stdio;
    let t = Topic::new();
    t.reply(&t.pr("MERGED", "SUCCESS"));
    let here = Host::new();
    here.bridge_to(&t.host);
    let wait = t.host.0.join("wait");
    std::fs::write(&wait, "").unwrap();
    let args = ["--on", "studio", "projects", "ship", &t.id, "--refresh"];
    let pending = here.command(&args).stdout(Stdio::piped()).spawn().unwrap();
    until(|| t.host.0.join("read").exists());
    std::fs::write(t.folder.join("new"), "work\n").unwrap();
    let local = here.ok(&args[..5]);
    assert_eq!(field(&local, "next"), "commit");
    assert!(here.ok(&["--on", "studio", "projects", "list"]).contains(&t.id));
    std::fs::remove_file(wait).unwrap();
    let full = String::from_utf8(pending.wait_with_output().unwrap().stdout).unwrap();
    assert_eq!(field(&full, "next"), "commit", "{full}");
    assert_eq!(field(&full, "state"), "merged");
    assert!(full.contains(r#""checked":true"#));
}

#[test]
fn the_form_offers_the_workspace_name_commits_and_template_and_confirms_a_draft_once() {
    let t = Topic::new();
    let here = Host::new();
    here.bridge_to(&t.host);
    t.host.ok(&["projects", "share", &t.id, "Search in files"]);
    let list = t.host.ok(&["projects", "list"]);
    let id = &list.split(r#"{"id":""#).find(|row| row.contains("Search in files")).unwrap()[..32];
    let empty = t.reply("");
    let template = empty.replace(r#""pullRequestTemplates":[]"#,
        r###""pullRequestTemplates":[{"filename":"pull_request_template.md","body":"## Tests\n- [ ] Tried it"}]"###);
    t.save(&template);
    let preview = || here.ok(&["--on", "studio", "projects", "pr", id]);
    let first = preview();
    assert_eq!(field(&first, "title"), "Search in files");
    assert!(first.contains("## Tests") && first.contains("Fix the search bar"));
    assert_eq!(field(&first, "base"), "main");
    let key = field(&first, "key");
    let body = "One\n\n$HOME $(touch unsafe) \"quote\"";
    let mut confirm = ["--on", "studio", "projects", "pr", id, key, "draft", "New title", body];
    for (i, bad) in [(5, ""), (6, "true"), (7, "\n"), (7, "x\ny"), (8, &"x".repeat(24577))] {
        let mut invalid = confirm;
        invalid[i] = bad;
        here.fails(&invalid);
    }
    t.save(&empty);
    here.fails(&confirm);
    t.save(&template.replace(&t.tip, &t.base));
    here.fails(&confirm);
    assert!(!t.host.0.join("writes").exists());
    let draft = t.pr("OPEN", "PENDING").replace("Search", "New title").replace(r#""isDraft":false"#, r#""isDraft":true"#);
    let after = t.reply(&draft);
    std::fs::write(t.host.0.join("after"), after).unwrap();
    std::fs::write(t.host.0.join("created"), format!(r#"{{"data":{{"createPullRequest":{{"pullRequest":{draft}}}}}}}"#)).unwrap();
    t.save(&template);
    let result = here.ok(&confirm);
    assert!(result.contains(r#""created":true"#), "{result}");
    assert_eq!(field(&result, "state"), "draft");
    assert_eq!(field(&result, "title"), "New title");
    assert!(preview().contains(r#""created":false"#));
    assert!(here.ok(&confirm).contains(r#""created":false"#));
    confirm[4] = &t.id;
    assert!(here.ok(&confirm).contains(r#""created":false"#));
    let writes = std::fs::read_to_string(t.host.0.join("writes")).unwrap();
    assert_eq!(writes.lines().count(), 1);
    for part in [r#""headRefName":"topic""#, r#""baseRefName":"main""#, r#""draft":true"#, r#""title":"New title""#,
        r#""repositoryId":"R_123""#, r#"One\u000a\u000a$HOME $(touch unsafe) \"quote\""#] {
        assert!(writes.contains(part), "{writes}");
    }
    assert!(!t.folder.join("unsafe").exists());
}

#[test]
fn a_lost_reply_never_repeats_the_write_even_if_the_read_is_stale() {
    let t = Topic::new();
    let empty = t.reply("");
    let preview = t.host.ok(&["projects", "pr", &t.id]);
    assert_eq!(field(&preview, "title"), "Fix the search bar");
    std::fs::write(t.host.0.join("after"), empty).unwrap();
    std::fs::write(t.host.0.join("lost"), "").unwrap();
    let args = ["projects", "pr", &t.id, field(&preview, "key"), "ready", "Reviewed", ""];
    t.host.fails(&args);
    t.host.fails(&args);
    t.reply(&t.pr("OPEN", "PENDING"));
    let existing = t.host.ok(&args);
    assert!(existing.contains(r#""created":false"#));
    assert_eq!(integer(&existing, "number"), 12);
    let writes = std::fs::read_to_string(t.host.0.join("writes")).unwrap();
    assert_eq!(writes.lines().count(), 1);
    assert!(writes.contains(r#""draft":false"#));
}

impl Topic {
    fn worktree() -> Self {
        let mut t = Self::new();
        git(&t.folder, &["switch", "main"]);
        t.host.ok(&["projects", "create", &t.id, "Find"]);
        let list = t.host.ok(&["projects", "list"]);
        let row = list.split(r#"{"id":""#).find(|row| row.contains("ms/find")).unwrap();
        t.id = row[..32].into();
        let work = PathBuf::from(field(row, "folder"));
        std::fs::write(work.join("notes"), "search\n").unwrap();
        git(&work, &["add", "notes"]);
        git(&work, &["commit", "-m", "Search"]);
        t.tip = std::fs::read_to_string(t.folder.join(".git/refs/heads/ms/find")).unwrap().trim().into();
        // A squash on main has the same files but a different object ID.
        git(&t.folder, &["merge", "--squash", "ms/find"]);
        git(&t.folder, &["commit", "-m", "Search (#12)"]);
        t.base = std::fs::read_to_string(t.folder.join(".git/refs/heads/main")).unwrap().trim().into();
        t.folder = work;
        let reply = t.reply(&t.pr("MERGED", "SUCCESS")).replace("topic", "ms/find");
        t.save(&reply.replace(&format!(r#""head":{{"name":"ms/find","target":{{"oid":"{}"}}}}"#, t.tip), r#""head":null"#));
        t
    }

    fn plan(&self) -> String {
        self.host.ok(&["projects", "delete", &self.id])
    }
}

#[test]
fn a_verified_squash_keeps_deletion_offline_after_pruning_the_remote_branch() {
    let t = Topic::worktree();
    assert_eq!(integer(&t.plan(), "commits"), 1);
    let here = Host::new();
    here.bridge_to(&t.host);
    git(&t.folder, &["update-ref", "refs/remotes/origin/ms/find", "HEAD"]);
    let merged = here.ok(&["--on", "studio", "projects", "ship", &t.id, "--refresh"]);
    assert_eq!(field(&merged, "next"), "delete", "{merged}");
    assert!(merged.contains(r#""published":false"#));
    git(&t.folder, &["update-ref", "-d", "refs/remotes/origin/ms/find"]);
    t.host.install("bin/gh", "#!/bin/sh\ntouch \"$HOME/unexpected\"\nexit 1\n");
    let plan = t.plan();
    assert_eq!(integer(&plan, "commits"), 0, "{plan}");
    let result = t.host.ok(&["projects", "delete", &t.id, field(&plan, "key")]);
    assert_eq!(field(&result, "branch"), "");
    assert!(!t.folder.exists());
    assert!(!t.host.0.join("Orbit/.git/refs/heads/ms/find").exists());
    assert!(!t.host.0.join("unexpected").exists());
}

#[test]
fn merge_evidence_never_promotes_an_old_confirmation_or_covers_a_new_commit() {
    let t = Topic::worktree();
    let old = t.plan();
    let reply = std::fs::read_to_string(t.host.0.join("reply")).unwrap();
    for wrong in [
        reply.replace(&t.tip, &t.base),
        reply.replace("MERGED", "CLOSED"),
        reply.replace("ms/find", "ms/fork"),
        reply.replace(r#""isCrossRepository":false"#, r#""isCrossRepository":true"#),
        reply.replace(&format!(r#""oid":"{}""#, t.tip), &format!(r#""oid":"{}""#, t.base)),
    ] {
        t.save(&wrong);
        assert_ne!(field(&t.refresh(), "next"), "delete");
        assert_eq!(integer(&t.plan(), "commits"), 1);
    }
    t.save(&reply);
    assert_eq!(field(&t.refresh(), "next"), "delete");
    t.host.fails(&["projects", "delete", &t.id, field(&old, "key")]);
    let current = t.plan();
    assert_eq!(integer(&current, "commits"), 0);
    git(&t.folder, &["remote", "set-url", "origin", "git@github.com:another/Orbit.git"]);
    assert_eq!(integer(&t.plan(), "commits"), 1);
    git(&t.folder, &["remote", "set-url", "origin", "git@github.com:team/Orbit.git"]);
    git(&t.folder, &["commit", "--allow-empty", "-m", "More work"]);
    t.host.fails(&["projects", "delete", &t.id, field(&current, "key")]);
    let plan = t.plan();
    assert_eq!(integer(&plan, "commits"), 2);
    let kept = t.host.ok(&["projects", "delete", &t.id, field(&plan, "key")]);
    assert_eq!(field(&kept, "branch"), "ms/find");
    assert!(t.host.0.join("Orbit/.git/refs/heads/ms/find").exists());
}

#[test]
fn only_refresh_uses_the_host_login_to_find_gh_and_its_account() {
    if std::path::Path::new("/usr/bin/gh").exists() {
        // The system's own is found first, and nothing is left to look for.
        return;
    }
    let t = Topic::new();
    let here = Host::new();
    t.reply("");
    std::fs::remove_file(t.host.0.join("bin/gh")).unwrap();
    t.host.install("tools/gh", &include_str!("ship-gh").replace("set -eu", r#"set -eu
[ "$GH_TOKEN" = test-token ] && [ -z "${OTHER_LOGIN_VALUE-}" ] || exit 1"#));
    t.host.install("zsh", r#"#!/bin/sh
touch "$HOME/login"
export GH_TOKEN=test-token GH_REPO=ignored GIT_DIR=invalid OTHER_LOGIN_VALUE=private
export PATH="$HOME/tools:/usr/bin:/bin"
exec /bin/sh -c "$4"
"#);
    let shell = t.host.0.join("zsh");
    here.bridge_with_shell(&t.host, shell.to_str().unwrap(), "/usr/bin:/bin");
    let args = ["--on", "studio", "projects", "ship", &t.id, "--refresh"];
    let local = here.ok(&args[..5]);
    assert_eq!(field(&local, "next"), "push");
    assert!(!t.host.0.join("login").exists());
    let result = here.ok(&args);
    assert_eq!(field(&result, "next"), "open", "{result}");
    assert!(!result.contains("test-token"));
}

#[test]
fn missing_gh_and_a_denied_push_help_without_showing_credentials() {
    let t = Topic::new();
    std::fs::remove_file(t.host.0.join("bin/gh")).unwrap();
    let output = t.host.command(&["projects", "ship", &t.id, "--refresh"])
        .env("SHELL", "/bin/false").env("PATH", t.host.0.join("empty")).output().unwrap();
    assert!(output.status.success());
    let status = String::from_utf8(output.stdout).unwrap();
    assert!(field(&status, "reason").contains("Install GitHub CLI"));
    assert_eq!(field(&status, "next"), "push");
    let server = t.host.0.join("server.git");
    git(&t.folder, &["init", "--bare", "-q", server.to_str().unwrap()]);
    git(&t.folder, &["remote", "set-url", "origin", server.to_str().unwrap()]);
    t.host.install("Orbit/.git/hooks/pre-push", r#"#!/bin/sh
set -eu
[ "$GIT_TERMINAL_PROMPT" = 0 ] && [ "$GIT_ASKPASS" = /usr/bin/false ] || exit 2
[ "$SSH_ASKPASS_REQUIRE" = never ] && [ "$GCM_INTERACTIVE" = never ] || exit 2
case "$GIT_SSH_COMMAND" in *BatchMode=yes*) ;; *) exit 2 ;; esac
echo private-diagnostic >&2
touch "$HOME/denied"
exit 1
"#);
    t.host.allow_as_the_window(&t.id, &t.folder);
    let here = Host::new();
    here.bridge_to(&t.host);
    let preview = here.ok(&["--on", "studio", "projects", "push", &t.id]);
    assert!(!t.host.0.join("denied").exists());
    let error = here.fails(&["--on", "studio", "projects", "push", &t.id, field(&preview, "key")]);
    assert!(t.host.0.join("denied").exists());
    assert!(!error.contains("private") && error.contains("passwordless"), "{error}");
    assert!(!server.join("refs/heads/topic").exists());
}

#[test]
fn a_missing_local_base_never_silently_retargets_a_pull_request() {
    let t = Topic::new();
    git(&t.folder, &["branch", "release", "main"]);
    let bases = t.host.ok(&["projects", "bases", &t.id]);
    let key = bases.split_once(r#""name":"release""#).unwrap().0.rsplit_once(r#""key":""#).unwrap().1;
    t.host.ok(&["projects", "create", &t.id, "Search", "--base", &key[..64]]);
    let list = t.host.ok(&["projects", "list"]);
    let row = list.split(r#"{"id":""#).find(|row| row.contains("ms/search")).unwrap();
    let id = &row[..32];
    let folder = PathBuf::from(field(row, "folder"));
    git(&folder, &["merge", "--ff-only", "topic"]);
    git(&t.folder, &["branch", "-m", "release", "other"]);
    let reply = t.reply("").replace("topic", "ms/search")
        .replace(r#""base":{"name":"main""#, r#""base":{"name":"release""#);
    t.save(&reply);
    let form = t.host.ok(&["projects", "pr", id]);
    assert_eq!(field(&form, "base"), "release");
    assert_eq!(field(&form, "title"), "Search");
    let local = t.host.ok(&["projects", "ship", id]);
    assert_eq!(field(&local, "base"), "release");
    assert_eq!(integer(&local, "ahead"), 1);
}

#[test]
fn no_pull_request_is_offered_when_the_base_already_contains_every_commit() {
    let mut t = Topic::new();
    git(&t.folder, &["switch", "main"]);
    git(&t.folder, &["merge", "--ff-only", "topic"]);
    git(&t.folder, &["commit", "--allow-empty", "-m", "Next task"]);
    git(&t.folder, &["switch", "topic"]);
    t.base = std::fs::read_to_string(t.folder.join(".git/refs/heads/main")).unwrap().trim().into();
    t.reply("");
    let reviewed = t.refresh();
    assert_eq!(field(&reviewed, "next"), "none");
    assert!(reviewed.contains(r#""published":true"#));
    t.host.fails(&["projects", "pr", &t.id]);
    assert!(!t.host.0.join("writes").exists());
}

#[test]
fn large_new_files_are_counted_once_and_incomplete_line_totals_are_explicit() {
    let t = Topic::new();
    let path = t.folder.join("data");
    std::fs::write(&path, "A\nB").unwrap();
    let status = || t.host.ok(&["projects", "ship", &t.id]);
    let small = status();
    assert!(small.contains(r#""linesComplete":true"#));
    assert_eq!(integer(&small, "added"), 2);
    let file = std::fs::File::create(&path).unwrap();
    file.set_len(1 << 30).unwrap();
    std::fs::write(t.folder.join("other"), "C\n").unwrap();
    let large = status();
    assert_eq!(integer(&large, "files"), 2);
    assert_eq!(integer(&large, "added"), 1);
    assert!(large.contains(r#""linesComplete":false"#));
    assert_eq!(field(&large, "next"), "commit");
}

#[test]
fn a_newer_unfetched_base_does_not_block_the_first_push() {
    let t = Topic::new();
    let reply = t.reply("")
        .replace(&t.base, "1111111111111111111111111111111111111111")
        .replace(&format!(r#""head":{{"name":"topic","target":{{"oid":"{}"}}}}"#, t.tip), r#""head":null"#);
    t.save(&reply);
    let status = t.refresh();
    assert_eq!(field(&status, "next"), "push", "{status}");
    assert_eq!(integer(&status, "ahead"), 1);
    assert!(status.contains(r#""published":false"#));
    // An unknown tip on the destination itself needs a fetch.
    t.save(&reply.replace(r#""head":null"#, r#""head":{"name":"topic","target":{"oid":"2222222222222222222222222222222222222222"}}"#));
    let changed = t.refresh();
    assert_eq!(field(&changed, "next"), "none", "{changed}");
    assert!(field(&changed, "reason").contains("remote"));
}

/// A repository whose settings put its files in another folder: no Git
/// runs, and the words name both folders.
#[test]
fn a_repository_whose_files_are_in_another_folder_is_left_alone_and_both_folders_are_named() {
    let (host, repo, id) = with_files();
    let other = host.0.join("elsewhere");
    std::fs::create_dir(&other).unwrap();
    std::fs::write(other.join("notes"), "mine\n").unwrap();
    git(&repo, &["config", "core.worktree", other.to_str().unwrap()]);
    let status = host.ok(&["projects", "ship", &id]);
    let reason = field(&status, "reason");
    assert!(reason.contains(repo.to_str().unwrap()) && reason.contains(other.to_str().unwrap()), "{status}");
    assert_eq!(integer(&status, "files"), 0);
    let said = host.fails(&["projects", "discard", &id]);
    assert!(said.contains(other.to_str().unwrap()), "{said}");
    assert_eq!(std::fs::read_to_string(other.join("notes")).unwrap(), "mine\n");
}

/// A repository whose own settings run programs: the panel's answer lists
/// them, each step names them, and only the window allows them, after
/// which Git runs them as it does.
#[test]
fn a_repositorys_own_programs_are_listed_and_only_the_window_allows_them() {
    let (host, repo, id) = with_files();
    let mark = host.0.join("filtered");
    git(&repo, &["config", "filter.x.clean", &format!("touch '{}'; cat", mark.display())]);
    std::fs::write(repo.join(".git/info/attributes"), "* filter=x\n").unwrap();
    std::fs::write(repo.join("kept"), "two\n").unwrap();
    let status = host.ok(&["projects", "ship", &id]);
    assert!(status.contains(r#""programs":{"version":1,"hash":""#) && status.contains(r#""key":"filter.x.clean""#), "{status}");
    assert_eq!(integer(&status, "files"), 1);
    let said = host.fails(&["projects", "discard", &id]);
    assert!(said.contains("filter.x.clean") && said.contains("press Allow in the project’s Changes panel"), "{said}");
    let listed = host.ok(&["projects", "programs", &id]);
    let hash = field(&listed, "hash").to_owned();
    assert!(!mark.exists());
    // A program in a Terminal cannot allow them, nor a person's command
    // line: only the window.
    let out = host.0.join("inside");
    let line = format!(
        "HOME='{home}' MOONSHIP_RUNTIME_DIR='{home}/r' MOONSHIP_RESTORE='{home}/state/restore' '{bin}' projects allow-programs '{id}' '{hash}' > '{out}' 2>&1; echo \"exit $?\" >> '{out}'",
        home = host.0.display(), bin = env!("CARGO_BIN_EXE_moonship"), out = out.display()
    );
    host.ok(&["open", "--", "/bin/sh", "-c", &line]);
    until(|| std::fs::read_to_string(&out).is_ok_and(|t| t.contains("exit")));
    let said = std::fs::read_to_string(&out).unwrap();
    assert!(said.contains("Only the Moonship window allows") && !said.contains("exit 0"), "{said}");
    assert!(host.fails(&["projects", "allow-programs", &id, &hash]).contains("Only the Moonship window allows"));
    assert!(host.ok(&["projects", "ship", &id]).contains(r#""allowed":false"#));
    // Allowed in the window, Git runs them as it does from then on.
    host.allow_as_the_window(&id, &repo);
    let status = host.ok(&["projects", "ship", &id]);
    assert!(status.contains(r#""allowed":true"#), "{status}");
    assert!(mark.exists());
    // Ask Again is a person's too, and then nothing of them runs.
    let line = line.replace(&format!("allow-programs '{id}' '{hash}'"), &format!("forget-programs '{id}'"));
    std::fs::remove_file(&out).unwrap();
    host.ok(&["open", "--", "/bin/sh", "-c", &line]);
    until(|| std::fs::read_to_string(&out).is_ok_and(|t| t.contains("exit")));
    let said = std::fs::read_to_string(&out).unwrap();
    assert!(said.contains("Only the Moonship window") && !said.contains("exit 0"), "{said}");
    assert!(host.fails(&["projects", "forget-programs", &id]).contains("Only the Moonship window"));
    assert!(host.ok(&["projects", "ship", &id]).contains(r#""allowed":true"#));
    // Stopped in the window, nothing of them runs.
    std::fs::remove_file(host.0.join("state/restore.actions")).unwrap();
    std::fs::remove_file(&mark).unwrap();
    std::fs::write(repo.join("kept"), "three\n").unwrap();
    let status = host.ok(&["projects", "ship", &id]);
    assert!(status.contains(r#""allowed":false"#), "{status}");
    assert!(!mark.exists());
}

/// Runs `script` in a Terminal of `host`, gone to the background with
/// MOONSHIP_TERMINAL taken away, as the who tests do: what it wrote.
fn in_a_terminal_ran(host: &Host, folder: &std::path::Path, script: &str) -> String {
    let (path, out) = (host.0.join("asks.sh"), host.0.join("asked-out"));
    std::fs::write(&path, format!("{script}\necho end\n")).unwrap();
    let line = format!("( env -u MOONSHIP_TERMINAL sh '{}' > '{}' 2>&1 & ); exec cat", path.display(), out.display());
    // In the project's own folder, as an agent at work in it is.
    let opened = host.command(&["open", "--", "/bin/sh", "-c", &line]).current_dir(folder).output().unwrap();
    assert!(opened.status.success(), "{opened:?}");
    until(|| std::fs::read_to_string(&out).is_ok_and(|text| text.ends_with("end\n")));
    std::fs::read_to_string(&out).unwrap()
}

/// Making a repository on GitHub in the person's name, private or public,
/// and dropping a stash, are a person's: a program in a Terminal is refused
/// in the Core's words and `gh` is never started; the person publishes.
#[test]
fn a_program_in_a_terminal_cannot_publish_or_drop_and_the_person_can() {
    let host = Host::new();
    let folder = host.repo();
    let id: String = field(&host.ok(&["projects", "add", folder.to_str().unwrap()]), "id").into();
    host.install("bin/gh", "#!/bin/sh\necho \"$@\" >> \"$HOME/gh-called\"\necho https://127.0.0.1:9/me/$3\n");
    std::fs::write(folder.join("README.md"), "kept\n").unwrap();
    let said = |args: &[&str]| String::from_utf8(std::process::Command::new(crate::which::git()).current_dir(&folder).args(args).output().unwrap().stdout).unwrap().trim().to_owned();
    git(&folder, &["stash", "push", "-q", "-u", "-m", "Mine"]);
    let stash = said(&["rev-parse", "stash@{0}"]);
    let ms = format!(
        "HOME='{home}' TMPDIR='{home}' MOONSHIP_RUNTIME_DIR='{home}/r' MOONSHIP_RESTORE='{home}/state/restore' MOONSHIP_SETTINGS='{home}/config/settings' PATH='{home}/bin:/usr/bin:/bin' '{bin}' projects",
        home = host.0.display(),
        bin = env!("CARGO_BIN_EXE_moonship"),
    );
    // A workspace's publish, either way; the project folder's; a drop.
    let asks = [("public", format!("publish {id} copy public")), ("private", format!("publish {id} copy private")), ("folder", "publish . private copy".to_owned()), ("drop", format!("stash-drop {id} {stash}"))];
    let script: Vec<String> = asks.iter().map(|(name, act)| format!("echo '== {name}'; {ms} {act} 2>&1; echo \"exit $?\"")).collect();
    let ran = in_a_terminal_ran(&host, &folder, &script.join("\n"));
    let answer = |asked: &str| ran.split(&format!("== {asked}\n")).nth(1).and_then(|rest| rest.split("\n== ").next()).unwrap_or_default().trim_end().trim_end_matches("end").trim_end().to_owned();
    for (name, _) in &asks {
        let told = answer(name);
        assert!(told.contains("Moonship cannot tell a person from a program inside a Terminal") && told.ends_with("exit 1"), "{name}: {ran}");
    }
    assert!(answer("public").contains("make a repository on GitHub in your name"), "{ran}");
    assert!(!host.0.join("gh-called").exists(), "gh was started for a program");
    assert_eq!(said(&["rev-parse", "stash@{0}"]), stash);
    // The person, outside every Terminal: GitHub is asked, private.
    let made = host.ok(&["projects", "publish", &id, "copy", "private"]);
    assert!(made.contains("on GitHub"), "{made}");
    assert_eq!(std::fs::read_to_string(host.0.join("gh-called")).unwrap().trim(), "repo create copy --private");
    host.ok(&["projects", "stash-drop", &id, &stash]);
    assert!(said(&["stash", "list"]).is_empty());
}
