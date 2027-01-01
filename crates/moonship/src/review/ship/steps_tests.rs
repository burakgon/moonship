//! A commit's menu, the stash and a repository's beginning in a real
//! repository: nothing that is not saved is written over, a branch a pick
//! does not apply to is left as it was, and no hook runs before the Allow.
use super::super::tests::Repo;
use super::steps;
use super::tests::{isolated, isolated_home};
use super::*;

fn quiet(repo: &Repo) {
    fs::write(repo.0.join(".git/info/exclude"), ".gitconfig\n.local/\n.tmp/\n").unwrap();
}

fn head(repo: &Repo) -> String {
    repo.git(&["rev-parse", "HEAD"]).trim().to_owned()
}

fn two_commits(repo: &Repo) -> String {
    quiet(repo);
    repo.save("a.txt", "one\n");
    repo.git(&["add", "."]);
    repo.git(&["commit", "-qm", "first"]);
    repo.save("a.txt", "one\ntwo\n");
    repo.git(&["commit", "-qam", "second"]);
    head(repo)
}

#[test]
fn a_revert_takes_a_commit_back_and_waits_while_files_are_changed() {
    isolated(|repo, root| {
        let second = two_commits(repo);
        repo.save("a.txt", "one\ntwo\nmine\n");
        assert_eq!(steps::revert(root, &second), Err("Commit or stash your changes first."));
        assert_eq!(fs::read_to_string(repo.0.join("a.txt")).unwrap(), "one\ntwo\nmine\n");
        repo.git(&["checkout", "--", "a.txt"]);
        assert_eq!(steps::revert(root, &second).unwrap(), "Reverted “second”.");
        assert_eq!(fs::read_to_string(repo.0.join("a.txt")).unwrap(), "one\n");
        assert!(repo.git(&["log", "-1", "--format=%s"]).starts_with("Revert \"second\""));
        // A commit that is not on the branch is refused.
        assert!(steps::revert(root, &"0".repeat(40)).is_err());
    });
}

#[test]
fn a_cherry_pick_onto_another_branch_moves_only_that_branch_and_one_that_does_not_apply_leaves_it_as_it_was() {
    isolated(|repo, root| {
        let second = two_commits(repo);
        repo.git(&["branch", "other", "HEAD~1"]);
        repo.git(&["branch", "clash", "HEAD~1"]);
        let here = head(repo);
        // Onto a branch no folder has open: picked in Moonship's own.
        assert_eq!(steps::cherry_pick(root, &second, "other").unwrap(), "Picked “second” onto other.");
        assert_eq!(repo.git(&["show", "other:a.txt"]), "one\ntwo\n");
        assert_eq!(head(repo), here);
        assert!(repo.git(&["worktree", "list"]).lines().count() == 1);
        // A clash: the branch stays where it was.
        repo.git(&["checkout", "-q", "clash"]);
        repo.save("a.txt", "one\nTHREE\n");
        repo.git(&["commit", "-qam", "clash"]);
        let clash = head(repo);
        repo.git(&["checkout", "-q", "-"]);
        assert!(steps::cherry_pick(root, &second, "clash").is_err());
        assert_eq!(repo.git(&["rev-parse", "clash"]).trim(), clash);
        assert!(repo.git(&["worktree", "list"]).lines().count() == 1);
    });
}

#[test]
fn a_checkout_of_a_commit_waits_while_files_are_changed() {
    isolated(|repo, root| {
        two_commits(repo);
        let first = repo.git(&["rev-parse", "HEAD~1"]).trim().to_owned();
        repo.save("a.txt", "kept\n");
        assert!(steps::checkout(root, &first).is_err());
        assert_eq!(fs::read_to_string(repo.0.join("a.txt")).unwrap(), "kept\n");
        repo.git(&["checkout", "--", "a.txt"]);
        steps::checkout(root, &first).unwrap();
        assert_eq!(head(repo), first);
    });
}

#[test]
fn a_stash_with_new_files_comes_back_and_stays_in_the_list_until_it_is_dropped() {
    isolated(|repo, root| {
        two_commits(repo);
        repo.save("a.txt", "changed\n");
        repo.save("new file.txt", "new\n");
        steps::stash(root, "Half done").unwrap();
        assert_eq!(fs::read_to_string(repo.0.join("a.txt")).unwrap(), "one\ntwo\n");
        assert!(!repo.0.join("new file.txt").exists());
        let list = steps::stashes(root).unwrap();
        assert_eq!(list.len(), 1);
        assert!(list[0].message.ends_with("Half done"));
        steps::stash_apply(root, &list[0].hash).unwrap();
        assert_eq!(fs::read_to_string(repo.0.join("a.txt")).unwrap(), "changed\n");
        assert_eq!(fs::read_to_string(repo.0.join("new file.txt")).unwrap(), "new\n");
        assert_eq!(steps::stashes(root).unwrap().len(), 1);
        // Applied again over the same files: Git refuses, nothing is lost.
        repo.save("a.txt", "changed again\n");
        assert!(steps::stash_apply(root, &list[0].hash).is_err());
        assert_eq!(fs::read_to_string(repo.0.join("a.txt")).unwrap(), "changed again\n");
        steps::stash_drop(root, &list[0].hash).unwrap();
        assert!(steps::stashes(root).unwrap().is_empty());
        assert!(steps::stash_drop(root, &list[0].hash).is_err());
    });
}

#[test]
fn a_folder_becomes_a_repository_with_a_first_commit_and_its_env_files_left_out() {
    isolated(|repo, _| {
        let folder = repo.0.join(".tmp").join("plain");
        fs::create_dir_all(folder.join("src")).unwrap();
        fs::write(folder.join("src/main.rs"), "fn main() {}\n").unwrap();
        fs::write(folder.join(".env"), "TOKEN=secret\n").unwrap();
        let root = folder.to_str().unwrap();
        // Inside the test's own repository: refused, nothing made.
        assert_eq!(steps::init(root), Err("This folder is already in a Git repository."));
        // The same files where no repository is around them.
        // Where no repository is around it: the run's own folder for
        // temporary files, which holds this case's disposable home.
        let home = std::path::PathBuf::from(std::env::var_os("HOME").unwrap());
        let run = home.parent().unwrap();
        assert!(run.ancestors().all(|at| !at.join(".git").exists()), "This case makes a folder in its TMPDIR, {}, which must be outside every repository.", run.display());
        let outside = run.join(format!("ms-init-{}", std::process::id()));
        fs::write(home.join(".gitconfig"), "[user]\n\tname = Test\n\temail = test@example.invalid\n").unwrap();
        fs::create_dir_all(outside.join("src")).unwrap();
        fs::write(outside.join("src/main.rs"), "fn main() {}\n").unwrap();
        fs::write(outside.join(".env"), "TOKEN=secret\n").unwrap();
        let root = outside.to_str().unwrap();
        let said = steps::init(root);
        let git = |args: &[&str]| String::from_utf8(std::process::Command::new(crate::review::ship::which::git()).current_dir(&outside).args(args).output().unwrap().stdout).unwrap();
        let files = git(&["ls-files"]);
        let branch = git(&["branch", "--show-current"]);
        let _ = fs::remove_dir_all(&outside);
        assert!(said.as_deref().is_ok_and(|said| said.contains("1 file that looks like a key was left out: .env.")), "{said:?}");
        assert_eq!(files, "src/main.rs\n");
        assert_eq!(branch, "main\n");
        // The home folder is never made one.
        let home = std::env::var("HOME").unwrap();
        assert!(steps::init(&home).is_err());
    });
}

#[test]
fn a_commit_on_a_new_branch_leaves_the_default_branch_where_it_was() {
    isolated(|repo, root| {
        two_commits(repo);
        repo.git(&["branch", "-M", "main"]);
        let main = head(repo);
        assert_eq!(steps::default_branch(root).as_deref(), Some("main"));
        repo.save("a.txt", "one\ntwo\nthree\n");
        repo.git(&["add", "a.txt"]);
        let p = commit_preview(root).unwrap();
        steps::branch_here(root, "ms/three").unwrap();
        let p2 = commit_preview(root).unwrap();
        assert_ne!(p, p2);
        commit(p2, "Three").unwrap();
        assert_eq!(repo.git(&["rev-parse", "main"]).trim(), main);
        assert_eq!(repo.git(&["branch", "--show-current"]).trim(), "ms/three");
        assert!(steps::branch_here(root, "ms/three").is_err());
        assert!(steps::branch_here(root, "bad..name").is_err());
    });
}

#[test]
fn a_revert_and_a_checkout_run_no_hook_of_the_repository_before_it_is_allowed() {
    isolated(|repo, root| {
        let second = two_commits(repo);
        let mark = repo.0.join(".git").join("hooked");
        let hooks = repo.0.join(".git").join("own-hooks");
        fs::create_dir_all(&hooks).unwrap();
        for name in ["pre-commit", "post-checkout"] {
            let hook = hooks.join(name);
            fs::write(&hook, format!("#!/bin/sh\ntouch '{}'\n", mark.display())).unwrap();
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).unwrap();
        }
        repo.git(&["config", "core.hooksPath", hooks.to_str().unwrap()]);
        assert_eq!(steps::revert(root, &second), Err(UNALLOWED));
        assert_eq!(steps::checkout(root, &second), Err(UNALLOWED));
        assert!(steps::cherry_pick(root, &second, "nothing").is_err());
        assert!(!mark.exists());
        assert_eq!(fs::read_to_string(repo.0.join("a.txt")).unwrap(), "one\ntwo\n");
    });
}

#[test]
fn a_drop_never_takes_another_stash_made_between_the_look_and_the_drop() {
    isolated(|repo, root| {
        two_commits(repo);
        repo.save("a.txt", "mine\n");
        steps::stash(root, "Mine").unwrap();
        let mine = steps::stashes(root).unwrap()[0].hash.clone();
        // An agent stashes its own after the panel read the list.
        repo.save("a.txt", "the agent's\n");
        repo.git(&["stash", "push", "-q", "-m", "The agent's"]);
        let agents = repo.git(&["rev-parse", "stash@{0}"]).trim().to_owned();
        // The list the drop was asked from is the old one: by its place,
        // stash@{0} is the agent's now. Nothing of it may go.
        let before: Vec<String> = steps::stashes(root).unwrap().into_iter().map(|stash| stash.hash).collect();
        steps::stash_drop(root, &mine).unwrap();
        let after: Vec<String> = steps::stashes(root).unwrap().into_iter().map(|stash| stash.hash).collect();
        assert!(after.contains(&agents) && !after.contains(&mine), "{before:?} {after:?}");
        // Applied by its commit, wherever it is in the list.
        repo.save("a.txt", "mine\n");
        steps::stash(root, "Mine again").unwrap();
        let again = steps::stashes(root).unwrap()[0].hash.clone();
        repo.save("b.txt", "unrelated\n");
        repo.git(&["stash", "push", "-q", "-u", "-m", "Between"]);
        steps::stash_apply(root, &again).unwrap();
        assert_eq!(fs::read_to_string(repo.0.join("a.txt")).unwrap(), "mine\n");
        assert!(!repo.0.join("b.txt").exists());
    });
}

#[test]
fn a_drop_that_git_does_at_another_place_puts_that_stash_back_and_drops_nothing() {
    isolated(|repo, root| {
        two_commits(repo);
        repo.save("a.txt", "mine\n");
        steps::stash(root, "Mine").unwrap();
        repo.save("a.txt", "theirs\n");
        steps::stash(root, "Theirs").unwrap();
        // The person's look found "Mine" at stash@{1}; another stash comes
        // before the drop and moves it to stash@{2}.
        let mine = steps::stashes(root).unwrap()[1].hash.clone();
        let raced = steps::stash_drop_at(root, &mine, "stash@{0}");
        assert_eq!(raced, Err(steps::MOVED));
        let after: Vec<String> = steps::stashes(root).unwrap().into_iter().map(|stash| stash.message).collect();
        assert_eq!(after.len(), 2, "{after:?}");
        assert!(after.iter().any(|message| message.ends_with("Theirs")) && after.iter().any(|message| message.ends_with("Mine")), "{after:?}");
    });
}

#[test]
fn a_first_commit_leaves_out_what_looks_like_a_key_and_publish_names_one_in_its_history() {
    isolated(|_, _| {
        let home = std::path::PathBuf::from(std::env::var_os("HOME").unwrap());
        let run = home.parent().unwrap();
        assert!(run.ancestors().all(|at| !at.join(".git").exists()), "This case makes a folder in its TMPDIR, {}, which must be outside every repository.", run.display());
        fs::write(home.join(".gitconfig"), "[user]\n\tname = Test\n\temail = test@example.invalid\n").unwrap();
        let folder = run.join(format!("ms-keys-{}", std::process::id()));
        fs::create_dir_all(folder.join("deploy")).unwrap();
        for (name, text) in [("src.rs", "fn main() {}\n"), ("id_rsa", "-----BEGIN KEY-----\n"), ("deploy/server.pem", "pem\n"), (".npmrc", "//registry:_authToken=x\n"), ("deploy/service-account-prod.json", "{}\n"), ("notes.md", "no key\n")] {
            fs::write(folder.join(name), text).unwrap();
        }
        let root = folder.to_str().unwrap();
        let said = steps::init(root);
        let git = |args: &[&str]| String::from_utf8(std::process::Command::new(crate::review::ship::which::git()).current_dir(&folder).args(args).output().unwrap().stdout).unwrap();
        let committed = git(&["ls-files"]);
        // A key committed by the person afterwards is named before a publish.
        git(&["add", "id_rsa"]);
        git(&["-c", "user.name=T", "-c", "user.email=t@example.invalid", "commit", "-qm", "On purpose"]);
        let named = steps::secrets_to_push(root);
        let _ = fs::remove_dir_all(&folder);
        assert_eq!(committed, "notes.md\nsrc.rs\n");
        assert!(said.as_deref().is_ok_and(|said| said.contains("4 files that look like keys were left out")), "{said:?}");
        assert_eq!(named, Ok(vec!["id_rsa".to_owned()]));
        assert!(steps::secret_like("a/b/client_secret_123.json") && !steps::secret_like("src/keyboard.rs"));
    });
}

/// A home where `git init` was typed: what Git follows is looked at and put
/// aside, and every other file of the person stays in its place. A home whose
/// repository ignores their folders is as any other.
#[test]
fn of_a_whole_home_only_what_git_follows_is_listed_and_put_aside() {
    isolated_home(|repo, root| {
        let changed = || super::super::list(&repo.0).unwrap().files.into_iter().map(|file| file.path).collect::<Vec<_>>();
        let there = || ["Documents/letter.txt", "notes.txt"].map(|name| repo.0.join(name).exists());
        quiet(repo);
        repo.save(".zshrc", "one\n");
        repo.git(&["add", ".zshrc"]);
        repo.git(&["commit", "-qm", "first"]);
        repo.git(&["branch", "other"]);
        fs::create_dir(repo.0.join("Documents")).unwrap();
        repo.save("Documents/letter.txt", "mine\n");
        repo.save("notes.txt", "mine\n");
        repo.save(".zshrc", "two\n");
        assert_eq!(changed(), [".zshrc"]);
        // A switch that keeps what changed, and Stash.
        let preview = switch::branches(root).unwrap();
        assert_eq!(preview.changed, 1);
        assert!(switch::switch(preview, "other", false, true).unwrap().starts_with("Switched to other."));
        assert_eq!((fs::read_to_string(repo.0.join(".zshrc")).unwrap().as_str(), there()), ("one\n", [true, true]));
        repo.save(".zshrc", "three\n");
        steps::stash(root, "Aside").unwrap();
        assert_eq!((fs::read_to_string(repo.0.join(".zshrc")).unwrap().as_str(), there()), ("one\n", [true, true]));
        assert_eq!(steps::stash(root, "Aside"), Err("There was nothing to stash."));
        // Added by the person, a new file is listed.
        repo.git(&["add", "notes.txt"]);
        assert_eq!(changed(), ["notes.txt"]);
        repo.git(&["rm", "-q", "--cached", "notes.txt"]);
        for folder in ["Library/Containers", "Library/Preferences"] {
            fs::create_dir_all(repo.0.join(folder)).unwrap();
        }
        repo.save("Library/Preferences/own.plist", "mine\n");
        // Each of the folders a Mac asks about, and not only some.
        repo.save(".gitignore", "/Documents/\n");
        assert!(changed().is_empty(), "{:?}", changed());
        repo.save(".gitignore", "/Documents/\n/Library/*\n!/Library/Preferences/\n");
        assert_eq!(changed(), [".gitignore", "Library/Preferences/own.plist", "notes.txt"]);
        steps::stash(root, "All").unwrap();
        assert_eq!(there(), [true, false]);
    });
}
