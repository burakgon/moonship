use super::super::tests::Repo;
use super::*;

// Git may have signing, hooks and push helpers in the account's config.
// Run each case in a fresh process with a disposable home and no credentials.
pub(in crate::review) fn isolated(test: impl FnOnce(&Repo, &str)) {
    with_config("", test);
}

/// As `isolated`, in the disposable home itself, which is a repository too.
pub(in crate::review) fn isolated_home(test: impl FnOnce(&Repo, &str)) {
    isolated(|_, _| {
        // The case that started this one takes it away.
        let home = std::mem::ManuallyDrop::new(Repo(std::env::var_os("HOME").unwrap().into()));
        test(&home, home.0.to_str().unwrap());
    });
}

fn with_config(config: &str, test: impl FnOnce(&Repo, &str)) {
    let repo = Repo::new();
    if std::env::var_os("MOONSHIP_TEST_SHIP").is_some() {
        test(&repo, repo.0.to_str().unwrap());
        return;
    }
    repo.save(".gitconfig", config);
    let mut command = std::process::Command::new(std::env::current_exe().unwrap());
    command
        .args([
            "--exact",
            std::thread::current().name().unwrap(),
            "--nocapture",
        ])
        .env_clear()
        .current_dir(&repo.0)
        .env("MOONSHIP_TEST_SHIP", "1")
        .env("HOME", &repo.0)
        .env("PATH", "/usr/bin:/bin");
    // A temporary folder and, on Linux, the XDG folders of the disposable
    // home: a program the case starts that runs Moonship again finds no
    // runtime folder of the person who runs the tests, nor their Core.
    let temporary = repo.0.join(".tmp");
    std::fs::create_dir_all(temporary.join("run")).unwrap();
    std::fs::set_permissions(temporary.join("run"), std::os::unix::fs::PermissionsExt::from_mode(0o700)).unwrap();
    command.env("TMPDIR", &temporary);
    if cfg!(target_os = "linux") {
        command
            .env("XDG_RUNTIME_DIR", temporary.join("run"))
            .env("XDG_CONFIG_HOME", repo.0.join(".config"))
            .env("XDG_STATE_HOME", repo.0.join(".local/state"))
            .env("XDG_DATA_HOME", repo.0.join(".local/share"))
            .env("XDG_CACHE_HOME", repo.0.join(".cache"));
    }
    let result = command.output().unwrap();
    assert!(
        result.status.success() && String::from_utf8_lossy(&result.stdout).contains("1 passed"),
        "{}\n{}",
        String::from_utf8_lossy(&result.stdout),
        String::from_utf8_lossy(&result.stderr)
    );
}

/// A case runs where Moonship's runtime folder, as it finds it with none
/// of its own variables, is the disposable home's.
#[test]
fn a_case_finds_the_runtime_folder_of_its_own_home() {
    isolated(|_, _| {
        let home = std::env::var_os("HOME").map(std::path::PathBuf::from).unwrap();
        assert!(std::env::vars_os().all(|(name, _)| name == "MOONSHIP_TEST_SHIP" || !name.to_string_lossy().starts_with("MOONSHIP_")));
        let found = crate::runtime::Runtime::locate().dir;
        assert!(found.starts_with(&home), "{} {}", found.display(), home.display());
    });
}

#[test]
fn user_configured_hooks_are_disclosed_without_invoking_them() {
    with_config(
        "[hook \"check\"]\n event = pre-commit\n command = touch ran\n[push]\n gpgSign = if-asked\n",
        |repo, root| {
            origin(repo);
            repo.git(&["commit", "--allow-empty", "-m", "base"]);
            staged(repo);
            assert!(commit_preview(root).unwrap().hooks);
            let push = push_preview(root).unwrap();
            assert!(push.signed && !push.hooks);
            assert!(!repo.0.join("ran").exists());
        },
    );
}

#[test]
fn confirm_commits_the_reviewed_index_only_using_the_configured_identity() {
    isolated(|repo, root| {
        repo.save("reviewed text", "first\n");
        repo.git(&["add", "reviewed text"]);
        repo.save("reviewed text", "second\n");
        repo.save("private", "never include this file\n");

        let first = commit_preview(root).unwrap();
        assert_eq!(first.branch, "topic");
        assert_eq!(first.head, "");
        assert_eq!(first.staged, 1);
        assert_eq!(first.paths, ["reviewed text"]);
        assert!(!first.hooks && !first.signed);
        let message = "-m Test\n\nA body with $HOME and $(touch danger)";
        commit(first, message).unwrap();
        assert_eq!(repo.git(&["show", "HEAD:reviewed text"]), "first\n");
        assert_eq!(
            repo.git(&["log", "-1", "--format=%an <%ae>%n%B"]).trim(),
            format!("Test <test@example.invalid>\n{message}")
        );
        assert_eq!(
            repo.git(&["status", "--porcelain"]),
            " M \"reviewed text\"\n?? private\n"
        );
        assert!(!repo.0.join("danger").exists());
        assert!(commit_preview(root).is_err());
    });
}

fn origin(repo: &Repo) -> String {
    let remote = repo.0.join("server.git");
    let name = remote.to_str().unwrap();
    repo.git(&["init", "--bare", "-q", name]);
    repo.git(&["remote", "add", "origin", name]);
    name.into()
}

#[test]
fn first_push_publishes_only_the_reviewed_tip_and_sets_its_upstream() {
    isolated(|repo, root| {
        let dest = origin(repo);
        assert!(push_preview(root).is_err());
        repo.git(&["commit", "--allow-empty", "-m", "initial"]);
        repo.git(&["branch", "private"]);
        repo.git(&["tag", "-a", "local", "-m", "for local use only"]);
        repo.git(&["config", "push.followTags", "true"]);
        repo.git(&["config", "push.default", "matching"]);
        let tip = repo.git(&["rev-parse", "HEAD"]);
        let draft = push_preview(root).unwrap();
        assert_eq!(draft.branch, "topic");
        assert_eq!(draft.head, tip[..10]);
        assert_eq!(draft.remote, "origin");
        assert_eq!(draft.destination, dest);
        assert_eq!(draft.target, "topic");
        assert!(draft.set_upstream && !draft.signed && !draft.hooks);
        assert_eq!(repo.git(&["--git-dir=server.git", "for-each-ref"]), "");
        push(draft).unwrap();
        assert_eq!(
            repo.git(&["--git-dir=server.git", "show-ref"]),
            format!("{} refs/heads/topic\n", tip.trim())
        );
        assert_eq!(
            repo.git(&["rev-parse", "--abbrev-ref", "@{upstream}"]),
            "origin/topic\n"
        );
        assert!(!push_preview(root).unwrap().set_upstream);
    });
}

fn staged(repo: &Repo) {
    repo.save("readme", "review me\n");
    repo.git(&["add", "readme"]);
}

#[test]
fn unsafe_remote_tracking_cannot_target_unrelated_local_refs() {
    isolated(|repo, root| {
        origin(repo);
        repo.git(&["commit", "--allow-empty", "-m", "initial"]);
        repo.git(&[
            "config",
            "remote.origin.fetch",
            "+refs/heads/*:refs/heads/private/*",
        ]);
        assert!(push_preview(root).is_err());
        assert_eq!(repo.git(&["--git-dir=server.git", "for-each-ref"]), "");
    });
}

#[test]
fn fingerprint_repeats_for_the_same_preview_but_changes_for_new_content_and_authority() {
    isolated(|repo, root| {
        staged(repo);
        let first = commit_preview(root).unwrap();
        let id = first.fingerprint();
        assert_eq!(id, commit_preview(root).unwrap().fingerprint());
        repo.save("readme", "unstaged\n");
        assert_eq!(id, commit_preview(root).unwrap().fingerprint());
        repo.git(&["add", "readme"]);
        assert_ne!(id, commit_preview(root).unwrap().fingerprint());
        assert_eq!(commit(first, "outdated"), Err(STALE));
        let second = commit_preview(root).unwrap();
        repo.git(&["config", "user.name", "Different"]);
        assert_ne!(
            second.fingerprint(),
            commit_preview(root).unwrap().fingerprint()
        );
        assert_eq!(commit(second, "outdated"), Err(STALE));
        assert_eq!(repo.git(&["for-each-ref"]), "");
    });
}

#[test]
fn hooks_and_signing_are_reported_but_never_run_until_confirmation() {
    use std::os::unix::fs::PermissionsExt;
    isolated(|repo, root| {
        staged(repo);
        repo.git(&["config", "core.hooksPath", ".hooks"]);
        repo.git(&["config", "commit.gpgSign", "true"]);
        // A hooks folder of the repository's own runs only once allowed.
        assert_eq!(commit_preview(root).err(), Some(UNALLOWED));
        allow(root, &programs(root).unwrap().hex()).unwrap();
        let before = commit_preview(root).unwrap();
        assert!(before.signed && !before.hooks);
        fs::create_dir(repo.0.join(".hooks")).unwrap();
        repo.save(
            ".hooks/pre-commit",
            "#!/bin/sh\necho confirmed > marker\necho 'sensitive diagnostic' >&2\nexit 1\n",
        );
        fs::set_permissions(
            repo.0.join(".hooks/pre-commit"),
            fs::Permissions::from_mode(0o700),
        )
        .unwrap();
        let preview = commit_preview(root).unwrap();
        assert!(preview.signed && preview.hooks);
        assert_ne!(before.fingerprint(), preview.fingerprint());
        assert_eq!(commit(before, "obsolete"), Err(STALE));
        assert!(!repo.0.join("marker").exists());
        // What the hook printed is kept for the person and the agent.
        assert_eq!(commit(preview, "confirmed"), Err(REFUSED));
        assert!(repo.0.join("marker").is_file());
        assert_eq!(repo.git(&["for-each-ref"]), "");
    });
}

#[test]
fn commit_requires_an_explicit_message_identity_and_stable_branch() {
    isolated(|repo, root| {
        staged(repo);
        let preview = commit_preview(root).unwrap();
        for msg in ["  ", "second\0part", &"a".repeat(65537)] {
            assert!(commit(preview.clone(), msg).is_err());
        }
        repo.git(&["branch", "-m", "elsewhere"]);
        let now = commit_preview(root).unwrap();
        assert_ne!(preview.fingerprint(), now.fingerprint());
        assert_eq!(commit(preview, "obsolete"), Err(STALE));
        repo.git(&["config", "--unset", "user.name"]);
        assert_eq!(commit_preview(root), Err(IDENTITY));
        assert_eq!(repo.git(&["for-each-ref"]), "");
    });
}

#[test]
fn linked_checkouts_are_distinct_and_in_progress_or_detached_review_is_read_only() {
    isolated(|repo, root| {
        repo.git(&["commit", "--allow-empty", "-m", "base"]);
        repo.git(&["worktree", "add", "-b", "side", "side"]);
        staged(repo);
        repo.save("side/readme", "review me\n");
        repo.git(&["-C", "side", "add", "readme"]);
        let main = commit_preview(root).unwrap();
        let side = commit_preview(&format!("{root}/side")).unwrap();
        assert_eq!(side.branch, "side");
        assert_eq!(side.head, main.head);
        assert_ne!(side.fingerprint(), main.fingerprint());
        commit(side, "side only").unwrap();
        assert_eq!(repo.git(&["log", "-1", "--format=%s"]), "base\n");
        repo.save(".git/MERGE_HEAD", repo.git(&["rev-parse", "side"]));
        assert_eq!(commit_preview(root), Err(IN_PROGRESS));
        assert_eq!(commit(main, "obsolete"), Err(STALE));
        repo.git(&["-C", "side", "switch", "--detach"]);
        repo.save("side/readme", "again\n");
        repo.git(&["-C", "side", "add", "readme"]);
        assert!(commit_preview(&format!("{root}/side")).is_err());
    });
}

/// `git status` has the index for as long as it looks through the folder, also
/// where an agent, an editor or a prompt runs it. What is pressed just then waits
/// for it, and is done once. A lock that was left there is told of, as ever.
#[test]
fn a_git_that_has_the_index_for_a_moment_is_waited_for() {
    isolated(|repo, root| {
        repo.git(&["commit", "--allow-empty", "-m", "base"]);
        staged(repo);
        let lock = repo.0.join(".git/index.lock");
        let meanwhile = |pressed: &mut dyn FnMut()| {
            fs::write(&lock, "").unwrap();
            std::thread::scope(|all| {
                all.spawn(|| {
                    std::thread::sleep(Duration::from_millis(300));
                    fs::remove_file(&lock).unwrap();
                });
                pressed();
            });
        };
        let mut preview = None;
        meanwhile(&mut || preview = Some(commit_preview(root).unwrap()));
        let preview = preview.unwrap();
        // It can come between the last look and the commit as well.
        meanwhile(&mut || assert_eq!(preview.clone().make("once", Take::Index, false), Ok("Committed on topic.".into())));
        assert_eq!(repo.git(&["log", "--format=%s"]), "once\nbase\n");
        repo.save("new", "new\n");
        meanwhile(&mut || staging::stage(root, &["new"]).unwrap());
        assert_eq!(repo.git(&["diff", "--cached", "--name-only"]), "new\n");
        meanwhile(&mut || staging::unstage(root, &["new"]).unwrap());
        assert_eq!(repo.git(&["diff", "--cached", "--name-only"]), "");

        // A hook whose own Git found it taken has run: it does not run again.
        repo.git(&["add", "new"]);
        repo.save(".git/hooks/pre-commit", "#!/bin/sh\necho ran >> .git/hooks/times\necho \"fatal: Unable to create '$PWD/.git/index.lock': File exists.\" >&2\nexit 128\n");
        fs::set_permissions(repo.0.join(".git/hooks/pre-commit"), std::os::unix::fs::PermissionsExt::from_mode(0o700)).unwrap();
        allow(root, &programs(root).unwrap().hex()).unwrap();
        assert_eq!(commit(commit_preview(root).unwrap(), "refused"), Err(REFUSED));
        assert_eq!(fs::read_to_string(repo.0.join(".git/hooks/times")).unwrap(), "ran\n");

        // Left by a Git that was ended long ago, or held by one at work.
        fs::write(&lock, "").unwrap();
        fs::File::options().write(true).open(&lock).unwrap().set_modified(std::time::SystemTime::now() - Duration::from_secs(600)).unwrap();
        assert_eq!(commit_preview(root), Err(IN_PROGRESS));
        assert_eq!(preview.make("never", Take::Index, false), Err(IN_PROGRESS));
        assert_eq!(repo.git(&["log", "--format=%s"]), "once\nbase\n");
        assert!(lock.exists());
    });
}

#[test]
fn push_respects_the_selected_upstream_and_never_forces_an_older_local_tip() {
    isolated(|repo, root| {
        origin(repo);
        repo.git(&["commit", "--allow-empty", "-m", "base"]);
        repo.git(&["config", "branch.topic.remote", "origin"]);
        repo.git(&["config", "branch.topic.merge", "refs/heads/review"]);
        repo.git(&[
            "config",
            "remote.origin.push",
            "+refs/heads/topic:refs/heads/unrelated",
        ]);
        let before = push_preview(root).unwrap();
        assert_eq!(before.target, "review");
        assert!(!before.set_upstream);
        repo.git(&["commit", "--allow-empty", "-m", "next"]);
        assert_eq!(push(before), Err(STALE));
        push(push_preview(root).unwrap()).unwrap();
        let remote = repo.git(&["--git-dir=server.git", "show-ref"]);
        assert_eq!(
            remote,
            format!(
                "{} refs/heads/review\n",
                repo.git(&["rev-parse", "HEAD"]).trim()
            )
        );
        repo.git(&["switch", "-c", "older", "HEAD~"]);
        repo.git(&["config", "branch.older.remote", "origin"]);
        repo.git(&["config", "branch.older.merge", "refs/heads/review"]);
        assert!(push(push_preview(root).unwrap()).is_err());
        assert_eq!(repo.git(&["--git-dir=server.git", "show-ref"]), remote);
    });
}

#[test]
fn moving_the_push_destination_or_upstream_invalidates_the_receipt() {
    isolated(|repo, root| {
        origin(repo);
        repo.git(&["commit", "--allow-empty", "-m", "base"]);
        let first = push_preview(root).unwrap();
        let other = format!("{root}/other.git");
        repo.git(&["init", "--bare", "-q", &other]);
        repo.git(&["config", "remote.origin.pushurl", &other]);
        let changed = push_preview(root).unwrap();
        assert_eq!(changed.destination, other);
        assert_eq!(push(first), Err(STALE));
        repo.git(&["config", "branch.topic.remote", "origin"]);
        repo.git(&["config", "branch.topic.merge", "refs/heads/elsewhere"]);
        assert_eq!(push(changed), Err(STALE));
        for dir in ["--git-dir=server.git", "--git-dir=other.git"] {
            assert_eq!(repo.git(&[dir, "for-each-ref"]), "");
        }
    });
}

#[test]
fn previews_refuse_embedded_credentials_unsafe_helpers_and_multiple_destinations() {
    isolated(|repo, root| {
        let dest = origin(repo);
        repo.git(&["commit", "--allow-empty", "-m", "initial"]);
        staged(repo);
        for url in [
            "https://user:secret@example.invalid/a/b",
            "https://example.invalid/a/b?token=secret",
            "ssh://secret@example.invalid/a/b",
            "ext::touch marker",
        ] {
            repo.git(&["config", "remote.origin.pushurl", url]);
            let error = push_preview(root).unwrap_err();
            assert!(!error.contains("secret") && !error.contains("example.invalid"));
        }
        repo.git(&["config", "remote.origin.pushurl", &dest]);
        repo.git(&["config", "--add", "remote.origin.pushurl", &dest]);
        assert!(push_preview(root).is_err());
        repo.git(&["config", "--unset-all", "remote.origin.pushurl"]);
        for cmd in [
            "credential.helper",
            "core.sshCommand",
            "gpg.program",
            "filter.local.clean",
        ] {
            repo.git(&["config", cmd, "!touch marker"]);
            assert_eq!(commit_preview(root), Err(UNALLOWED));
            assert_eq!(push_preview(root), Err(UNALLOWED));
            repo.git(&["config", "--unset", cmd]);
        }
        assert!(!repo.0.join("marker").exists());
        assert_eq!(repo.git(&["--git-dir=server.git", "for-each-ref"]), "");
    });
}

#[test]
fn a_local_git_server_can_also_run_hooks_only_after_confirmation() {
    use std::os::unix::fs::PermissionsExt;
    isolated(|repo, root| {
        origin(repo);
        repo.git(&["commit", "--allow-empty", "-m", "base"]);
        let earlier = push_preview(root).unwrap();
        let hook = "server.git/hooks/pre-receive";
        repo.save(hook, "#!/bin/sh\necho confirmed > marker\nexit 1\n");
        fs::set_permissions(repo.0.join(hook), fs::Permissions::from_mode(0o700)).unwrap();
        let current = push_preview(root).unwrap();
        assert!(current.hooks);
        assert_eq!(push(earlier), Err(STALE));
        assert!(!repo.0.join("server.git/marker").exists());
        assert!(push(current).is_err());
        assert!(repo.0.join("server.git/marker").exists());
        assert_eq!(repo.git(&["--git-dir=server.git", "for-each-ref"]), "");
    });
}

#[test]
fn read_only_previews_support_standard_git_transports_and_disabled_helpers() {
    isolated(|repo, root| {
        let dest = origin(repo);
        repo.git(&["commit", "--allow-empty", "-m", "base"]);
        staged(repo);
        repo.git(&["config", "core.fsmonitor", "false"]);
        repo.git(&["config", "core.hooksPath", "/dev/null"]);
        assert!(!commit_preview(root).unwrap().hooks);
        for url in [
            "https://example.invalid/team/project.git",
            "git@example.invalid:team/project.git",
            "ssh://git@example.invalid:2222/team/project.git",
            &format!("file://{dest}"),
        ] {
            repo.git(&["config", "remote.origin.pushurl", url]);
            assert_eq!(push_preview(root).unwrap().destination, url);
        }
        assert_eq!(repo.git(&["--git-dir=server.git", "for-each-ref"]), "");
    });
}
