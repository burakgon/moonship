//! What 0.29 does to a branch and its files, where a mistake would lose
//! someone's work: discard and undo, a push that replaces, a paused merge
//! and its files settled one by one, a switch of branch.
use super::super::tests::Repo;
use super::tests::isolated;
use super::*;
use super::paused::Operation;

/// The test's own Git settings are no change of the work.
fn quiet(repo: &Repo) {
    fs::write(repo.0.join(".git/info/exclude"), ".gitconfig\n").unwrap();
}

/// A remote beside the repository, and a second clone of it, as a teammate
/// has. Both live in Git's own folder, where no status sees them.
fn remote(repo: &Repo) -> (String, Repo) {
    let server = repo.0.join(".git/server.git");
    let name = server.to_str().unwrap().to_owned();
    repo.git(&["init", "--bare", "-q", &name]);
    repo.git(&["remote", "add", "origin", &name]);
    let other = Repo::new();
    other.git(&["remote", "add", "origin", &name]);
    (name, other)
}

#[test]
fn discarded_files_are_kept_in_the_stash_and_undo_brings_them_back_as_they_were() {
    isolated(|repo, root| {
        quiet(repo);
        repo.save("a", "one\n");
        repo.save("b", "two\n");
        repo.git(&["add", "a", "b"]);
        repo.git(&["commit", "-qm", "base"]);
        repo.save("a", "one changed\n");
        repo.git(&["add", "a"]);
        repo.save("a", "one changed twice\n");
        repo.save("b", "two changed\n");
        repo.save("new", "a new file\n");

        // Only the named files go, both kept.
        let preview = discard_preview(root).unwrap();
        assert_eq!(preview.paths, ["a", "b", "new"]);
        let (kept, count) = discard(preview, Some(&["a", "new"]), "Search tests").unwrap();
        assert_eq!(count, 2);
        assert_eq!(fs::read_to_string(repo.0.join("a")).unwrap(), "one\n");
        assert!(!repo.0.join("new").exists());
        assert_eq!(fs::read_to_string(repo.0.join("b")).unwrap(), "two changed\n");
        assert!(repo.git(&["stash", "list"]).contains("Discarded from Search tests"));

        // Undo waits while a file it holds changed again, and loses nothing.
        repo.save("a", "typed meanwhile\n");
        assert!(restore(root, &kept).is_err());
        repo.git(&["checkout", "--", "a"]);
        assert_eq!(restore(root, &kept).unwrap(), 2);
        assert_eq!(fs::read_to_string(repo.0.join("a")).unwrap(), "one changed twice\n");
        assert_eq!(repo.git(&["show", ":a"]), "one changed\n");
        assert_eq!(fs::read_to_string(repo.0.join("new")).unwrap(), "a new file\n");
        assert_eq!(repo.git(&["stash", "list"]), "");
        // A key of before is no key: the files moved since.
        let old = discard_preview(root).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
        repo.save("b", "moved on\n");
        assert_eq!(discard(old, None, "x"), Err(STALE));
        assert_eq!(fs::read_to_string(repo.0.join("b")).unwrap(), "moved on\n");
    });
}

#[test]
fn a_rewritten_branch_replaces_its_remote_copy_only_when_asked_and_while_the_lease_holds() {
    isolated(|repo, root| {
        quiet(repo);
        let (_, other) = remote(repo);
        repo.save("a", "one\n");
        repo.git(&["add", "a"]);
        repo.git(&["commit", "-qm", "first"]);
        push(push_preview(root).unwrap()).unwrap();
        repo.git(&["commit", "--amend", "-qm", "first, better"]);

        let preview = push_preview(root).unwrap();
        assert!(preview.replaces);
        let p = progress(root).unwrap();
        assert!(p.rewritten && p.behind_count == 1 && p.ahead == 1);
        // Without the word it never forces.
        assert!(push(preview.clone()).is_err());
        assert_eq!(repo.git(&["log", "-1", "--format=%s", "origin/topic"]).trim(), "first");
        replace(preview).unwrap();
        assert!(repo.git(&["ls-remote", "origin", "refs/heads/topic"]).starts_with(repo.git(&["rev-parse", "HEAD"]).trim()));
        repo.git(&["commit", "--amend", "-qm", "first, best"]);
        let preview = push_preview(root).unwrap();
        assert!(preview.replaces);

        // Someone pushed meanwhile: the lease of the preview no longer holds.
        other.git(&["fetch", "-q", "origin"]);
        other.git(&["checkout", "-q", "-B", "topic", "origin/topic"]);
        other.save("theirs", "theirs\n");
        other.git(&["add", "theirs"]);
        other.git(&["commit", "-qm", "theirs"]);
        other.git(&["push", "-q", "origin", "topic"]);
        // The remote refuses the lease, and that is what the panel says.
        assert_eq!(replace(preview).err(), Some(publish::MOVED));
        let server = repo.git(&["ls-remote", "origin", "refs/heads/topic"]);
        assert!(server.starts_with(other.git(&["rev-parse", "HEAD"]).trim()));

        // Seen, the remote has commits the branch never had: that is a pull.
        repo.git(&["fetch", "-q", "origin"]);
        let p = progress(root).unwrap();
        assert!(!p.rewritten && p.behind_count == 2);
    });
}

#[test]
fn an_update_that_meets_a_conflict_pauses_and_goes_on_or_back_as_asked() {
    isolated(|repo, root| {
        quiet(repo);
        repo.save("a", "base\n");
        repo.git(&["add", "a"]);
        repo.git(&["commit", "-qm", "base"]);
        repo.git(&["branch", "main"]);
        repo.git(&["config", "branch.topic.moonshipBase", "main"]);
        repo.save("a", "mine\n");
        repo.git(&["commit", "-qam", "mine"]);
        repo.git(&["checkout", "-q", "main"]);
        repo.save("a", "theirs\n");
        repo.git(&["commit", "-qam", "theirs"]);
        repo.git(&["checkout", "-q", "topic"]);
        let mine = repo.git(&["rev-parse", "HEAD"]);

        let p = progress(root).unwrap();
        assert_eq!((p.base_new, p.base_from.as_str()), (1, "main"));
        let preview = bring_preview(root, Way::Update).unwrap();
        assert_eq!((preview.incoming, preview.outgoing), (1, 1));
        assert!(bring(preview, false).unwrap().contains("conflict in 1 file"));
        let held = paused(root);
        assert_eq!(held.operation, Some(Operation::Merge));
        assert_eq!((held.onto.as_str(), held.unresolved.as_slice()), ("main", &["a".to_owned()][..]));
        // Not before the conflict is resolved.
        assert!(proceed(resume_preview(root).unwrap()).is_err());

        // Back to where it was, nothing of the branch lost.
        abort(resume_preview(root).unwrap()).unwrap();
        assert_eq!(paused(root).operation, None);
        assert_eq!(repo.git(&["rev-parse", "HEAD"]), mine);
        assert_eq!(fs::read_to_string(repo.0.join("a")).unwrap(), "mine\n");

        // Again, resolved this time: the merge is made with what was written.
        bring(bring_preview(root, Way::Update).unwrap(), false).unwrap();
        repo.save("a", "mine and theirs\n");
        let resume = resume_preview(root).unwrap();
        assert!(resume.unresolved.is_empty() && resume.resolved == ["a"]);
        proceed(resume).unwrap();
        assert_eq!(paused(root).operation, None);
        assert_eq!(repo.git(&["show", "HEAD:a"]), "mine and theirs\n");
        assert_eq!(repo.git(&["rev-list", "--count", "HEAD^@"]).trim(), "3");
    });
}

#[test]
fn a_switch_keeps_the_changes_in_the_stash_or_takes_them_along() {
    isolated(|repo, root| {
        quiet(repo);
        repo.save("a", "base\n");
        repo.git(&["add", "a"]);
        repo.git(&["commit", "-qm", "base"]);
        repo.git(&["branch", "other"]);
        repo.save("a", "changed\n");

        let listed = branches(root).unwrap();
        assert_eq!((listed.current.as_str(), listed.local.as_slice(), listed.changed), ("topic", &["other".to_owned()][..], 1));
        switch(listed, "other", false, true).unwrap();
        assert_eq!(repo.git(&["symbolic-ref", "--short", "HEAD"]).trim(), "other");
        assert_eq!(fs::read_to_string(repo.0.join("a")).unwrap(), "base\n");
        assert!(repo.git(&["stash", "list"]).contains("Kept on topic when switching to other"));

        // Back on the branch, what was kept is found and comes back.
        switch(branches(root).unwrap(), "topic", false, false).unwrap();
        let (stash, to) = kept(root, "topic").unwrap();
        assert_eq!(to, "other");
        restore(root, &stash).unwrap();
        assert_eq!(fs::read_to_string(repo.0.join("a")).unwrap(), "changed\n");
        assert_eq!((repo.git(&["stash", "list"]).as_str(), kept(root, "topic")), ("", None));

        repo.save("a", "carried\n");
        switch(branches(root).unwrap(), "fresh", true, false).unwrap();
        assert_eq!(repo.git(&["symbolic-ref", "--short", "HEAD"]).trim(), "fresh");
        assert_eq!(fs::read_to_string(repo.0.join("a")).unwrap(), "carried\n");
    });
}

#[test]
fn each_file_of_a_conflict_is_settled_by_one_side_as_it_is_or_by_its_deletion() {
    isolated(|repo, root| {
        quiet(repo);
        repo.save("a", "base\n");
        repo.save("b", "base\n");
        repo.git(&["add", "a", "b"]);
        repo.git(&["commit", "-qm", "base"]);
        repo.git(&["branch", "main"]);
        repo.git(&["config", "branch.topic.moonshipBase", "main"]);
        repo.save("a", "mine\n");
        repo.save("b", "mine\n");
        repo.git(&["commit", "-qam", "mine"]);
        repo.git(&["checkout", "-q", "main"]);
        repo.save("a", "theirs\n");
        repo.git(&["rm", "-q", "b"]);
        repo.git(&["commit", "-qam", "theirs"]);
        repo.git(&["checkout", "-q", "topic"]);
        bring(bring_preview(root, Way::Update).unwrap(), false).unwrap();
        let held = paused(root);
        assert_eq!(held.conflicts, ["a", "b"]);
        assert_eq!(held.kinds.iter().map(|kind| kind.word()).collect::<Vec<_>>(), ["both-changed", "deleted-by-them"]);

        // Their side has no b to take; a key of before is no key.
        assert!(settle(resume_preview(root).unwrap(), "b", Settle::Theirs).is_err());
        // What was written by hand comes back with Undo, byte for byte, and
        // the file is in conflict again as Git had it.
        let hand = fs::read_to_string(repo.0.join("a")).unwrap().replacen("mine\n", "mine, by hand\n", 1);
        repo.save("a", &hand);
        settle(resume_preview(root).unwrap(), "a", Settle::Theirs).unwrap();
        assert_eq!(fs::read_to_string(repo.0.join("a")).unwrap(), "theirs\n");
        let settled: Vec<_> = paused(root).settled.iter().map(|(path, took, kind)| (path.clone(), took.word(), kind.word())).collect();
        assert_eq!(settled, [("a".to_owned(), "theirs", "both-changed")]);
        settle(resume_preview(root).unwrap(), "a", Settle::Undo).unwrap();
        assert_eq!(fs::read_to_string(repo.0.join("a")).unwrap(), hand);
        let held = paused(root);
        assert!(held.conflicts.contains(&"a".to_owned()) && held.settled.is_empty());
        let old = resume_preview(root).unwrap();
        settle(resume_preview(root).unwrap(), "a", Settle::Theirs).unwrap();
        assert_eq!(fs::read_to_string(repo.0.join("a")).unwrap(), "theirs\n");
        // Written to after it was settled, it is not put back: that would
        // lose what was written.
        repo.save("a", "theirs, and more\n");
        assert!(settle(resume_preview(root).unwrap(), "a", Settle::Undo).is_err());
        assert_eq!(fs::read_to_string(repo.0.join("a")).unwrap(), "theirs, and more\n");
        repo.save("a", "theirs\n");
        assert!(settle(old, "b", Settle::Keep).is_err());
        settle(resume_preview(root).unwrap(), "b", Settle::Keep).unwrap();
        let resume = resume_preview(root).unwrap();
        assert!(resume.unresolved.is_empty() && paused(root).conflicts.is_empty());
        proceed(resume).unwrap();
        assert_eq!((repo.git(&["show", "HEAD:a"]).as_str(), repo.git(&["show", "HEAD:b"]).as_str()), ("theirs\n", "mine\n"));
    });
}

#[test]
fn a_large_file_settled_by_one_side_comes_back_whole_with_undo() {
    isolated(|repo, root| {
        quiet(repo);
        // A lockfile of about 3 MB on each side, one line per package.
        let lock = |side: &str| (0..80_000).map(|n| format!("  \"package-{n}\": \"{side}-1.0.{n}\",\n")).collect::<String>();
        repo.save("package-lock.json", lock("base"));
        repo.git(&["add", "package-lock.json"]);
        repo.git(&["commit", "-qm", "base"]);
        repo.git(&["branch", "main"]);
        repo.git(&["config", "branch.topic.moonshipBase", "main"]);
        repo.save("package-lock.json", lock("mine"));
        repo.git(&["commit", "-qam", "mine"]);
        repo.git(&["checkout", "-q", "main"]);
        repo.save("package-lock.json", lock("theirs"));
        repo.git(&["commit", "-qam", "theirs"]);
        repo.git(&["checkout", "-q", "topic"]);
        bring(bring_preview(root, Way::Update).unwrap(), false).unwrap();
        let file = repo.0.join("package-lock.json");
        let hand = fs::read_to_string(&file).unwrap().replacen("mine-1.0.0\"", "mine-1.0.0, by hand\"", 1);
        assert!(hand.len() > 3 << 20);
        repo.save("package-lock.json", &hand);

        settle(resume_preview(root).unwrap(), "package-lock.json", Settle::Theirs).unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), lock("theirs"));
        // Undo gives back what was written by hand, whole, and the file is
        // in conflict again: nothing to continue with.
        settle(resume_preview(root).unwrap(), "package-lock.json", Settle::Undo).unwrap();
        assert!(fs::read_to_string(&file).unwrap() == hand);
        let held = paused(root);
        assert!(held.unresolved.contains(&"package-lock.json".to_owned()) && held.settled.is_empty());
        assert!(proceed(resume_preview(root).unwrap()).is_err());
    });
}

#[test]
fn a_switch_that_fails_after_keeping_takes_no_other_entry_of_the_stash() {
    isolated(|repo, root| {
        quiet(repo);
        repo.save("a", "base\n");
        repo.git(&["add", "a"]);
        repo.git(&["commit", "-qm", "base"]);
        repo.git(&["branch", "other"]);
        repo.save("a", "changed\n");
        // Something keeps its own changes in the stash meanwhile, as an
        // agent may, and the switch fails after the branch moved.
        let hook = repo.0.join(".git/hooks/post-checkout");
        fs::write(&hook, "#!/bin/sh\necho theirs > theirs.txt\ngit stash push --include-untracked --quiet -m theirs\nexit 1\n").unwrap();
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).unwrap();

        assert!(switch(branches(root).unwrap(), "other", false, true).is_err());
        let list = repo.git(&["stash", "list"]);
        assert!(list.contains("On topic: theirs") || list.contains(": theirs"), "{list}");
        assert!(list.contains("Kept on topic when switching to other"), "{list}");
        // Nothing of either entry was laid on the branch it moved to.
        assert!(!repo.0.join("theirs.txt").exists());
        assert_eq!(fs::read_to_string(repo.0.join("a")).unwrap(), "base\n");
    });
}

#[test]
fn a_repository_whose_own_settings_run_a_program_is_never_discarded_in() {
    isolated(|repo, root| {
        quiet(repo);
        repo.save("a", "base\n");
        repo.git(&["add", "a"]);
        repo.git(&["commit", "-qm", "base"]);
        let ran = repo.0.join(".git/ran");
        repo.git(&["config", "filter.x.clean", &format!("touch '{}'; cat", ran.display())]);
        fs::write(repo.0.join(".git/info/attributes"), "* filter=x\n").unwrap();
        repo.save("a", "changed\n");

        assert_eq!(discard_preview(root).err(), Some(UNTRUSTED));
        assert!(!ran.exists());
        assert_eq!(fs::read_to_string(repo.0.join("a")).unwrap(), "changed\n");
    });
}

/// What `replace` says where the remote branch has a commit that this one
/// never had.
const NEVER_HAD: &str = "The remote branch has commits this one never had. Pull them first.";

#[test]
fn a_branch_that_was_never_rewritten_replaces_nothing_while_the_lease_holds() {
    isolated(|repo, root| {
        quiet(repo);
        let (_, other) = remote(repo);
        repo.save("a", "one\n");
        repo.git(&["add", "a"]);
        repo.git(&["commit", "-qm", "first"]);
        repo.git(&["branch", "main"]);
        push(push_preview(root).unwrap()).unwrap();
        repo.git(&["push", "-q", "origin", "main"]);

        // A teammate's commit, fetched before the question: the branches
        // went apart, and nothing of this one was rewritten.
        other.git(&["fetch", "-q", "origin"]);
        other.git(&["checkout", "-q", "-B", "topic", "origin/topic"]);
        other.save("theirs", "theirs\n");
        other.git(&["add", "theirs"]);
        other.git(&["commit", "-qm", "theirs"]);
        other.git(&["push", "-q", "origin", "topic"]);
        repo.save("b", "mine\n");
        repo.git(&["add", "b"]);
        repo.git(&["commit", "-qm", "mine"]);
        repo.git(&["fetch", "-q", "origin"]);
        let tip = repo.git(&["rev-parse", "origin/topic"]);
        let preview = push_preview(root).unwrap();
        assert!(preview.replaces && preview.tip() == tip.trim());
        assert_eq!(replace(preview).err(), Some(NEVER_HAD));
        assert!(repo.git(&["ls-remote", "origin", "refs/heads/topic"]).starts_with(tip.trim()));

        // A merge someone pushed has no twin here, even where every other
        // commit of theirs has one after a rebase.
        repo.git(&["reset", "-q", "--hard", "origin/topic"]);
        repo.git(&["checkout", "-q", "main"]);
        repo.save("m", "news\n");
        repo.git(&["add", "m"]);
        repo.git(&["commit", "-qm", "news"]);
        repo.git(&["push", "-q", "origin", "main"]);
        repo.git(&["checkout", "-q", "topic"]);
        other.git(&["fetch", "-q", "origin"]);
        other.git(&["merge", "-q", "--no-ff", "--no-edit", "-m", "merge main", "origin/main"]);
        other.git(&["push", "-q", "origin", "topic"]);
        repo.git(&["rebase", "-q", "main"]);
        repo.git(&["fetch", "-q", "origin"]);
        let tip = repo.git(&["rev-parse", "origin/topic"]);
        let preview = push_preview(root).unwrap();
        assert!(preview.replaces && preview.tip() == tip.trim());
        assert_eq!(replace(preview).err(), Some(NEVER_HAD));
        assert!(repo.git(&["ls-remote", "origin", "refs/heads/topic"]).starts_with(tip.trim()));
    });
}

#[test]
fn a_switch_that_fails_before_the_branch_moves_brings_back_its_own_entry_only() {
    isolated(|repo, root| {
        quiet(repo);
        repo.save("a", "base\n");
        repo.git(&["add", "a"]);
        repo.git(&["commit", "-qm", "base"]);
        repo.save("a", "changed\n");
        // While the new branch is made, something keeps its own changes in
        // the stash, as an agent may, and the new branch is refused: HEAD
        // never moves.
        let hook = repo.0.join(".git/hooks/reference-transaction");
        fs::write(
            &hook,
            "#!/bin/sh\n[ \"$1\" = prepared ] || exit 0\ngrep -q ' refs/heads/fresh$' || exit 0\necho theirs > theirs.txt\n\
             git -c core.hooksPath=/dev/null stash push --include-untracked --quiet -m theirs\nexit 1\n",
        )
        .unwrap();
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).unwrap();

        let switched = switch(branches(root).unwrap(), "fresh", true, true);
        assert!(switched.is_err(), "{switched:?}");
        assert_eq!(repo.git(&["symbolic-ref", "--short", "HEAD"]).trim(), "topic");
        // Its own entry came back by its commit and left the stash; the
        // other stays whole, and nothing of it was laid on the files.
        assert_eq!(fs::read_to_string(repo.0.join("a")).unwrap(), "changed\n");
        assert!(!repo.0.join("theirs.txt").exists());
        let list = repo.git(&["stash", "list"]);
        assert!(list.contains(": theirs") && !list.contains("Kept on"), "{list}");
    });
}

/// A merge driver of the repository's own, as a folder copied with its
/// `.git` can bring: Update and Restore refuse it before Git could run it.
#[test]
fn a_merge_driver_the_repository_names_never_runs_through_update_or_restore() {
    isolated(|repo, root| {
        quiet(repo);
        repo.save("a", "base\n");
        repo.git(&["add", "a"]);
        repo.git(&["commit", "-qm", "base"]);
        repo.git(&["branch", "main"]);
        repo.git(&["config", "branch.topic.moonshipBase", "main"]);
        repo.save("a", "mine\n");
        repo.git(&["commit", "-qam", "mine"]);
        repo.git(&["checkout", "-q", "main"]);
        repo.save("a", "theirs\n");
        repo.git(&["commit", "-qam", "theirs"]);
        repo.git(&["checkout", "-q", "topic"]);
        // Kept by a Discard while the settings were plain; the branch moved
        // since, so bringing it back merges both sides of the file.
        repo.save("a", "mine, typed\n");
        let (kept, _) = discard(discard_preview(root).unwrap(), None, "x").unwrap();
        repo.save("a", "mine, again\n");
        repo.git(&["commit", "-qam", "again"]);
        let ran = repo.0.join(".git/ran");
        repo.git(&["config", "merge.x.driver", &format!("touch '{}'; exit 1", ran.display())]);
        fs::write(repo.0.join(".git/info/attributes"), "* merge=x\n").unwrap();

        let update = bring_preview(root, Way::Update).and_then(|preview| bring(preview, false));
        assert!(!ran.exists(), "Update ran the driver: {update:?}");
        assert_eq!(update.err(), Some(UNTRUSTED));
        let back = restore(root, &kept);
        assert!(!ran.exists(), "Restore ran the driver: {back:?}");
        assert_eq!(back.err(), Some(UNTRUSTED));
        assert_eq!(fs::read_to_string(repo.0.join("a")).unwrap(), "mine, again\n");
        assert!(repo.git(&["stash", "list"]).contains("Discarded from x"));
    });
}

/// Discard, Restore, Resolve, Continue and Abort each read the repository's
/// own settings first, and a key read before they named a program acts on
/// nothing.
#[test]
fn every_step_on_a_paused_merge_and_on_the_stash_refuses_a_program_the_repository_names() {
    isolated(|repo, root| {
        quiet(repo);
        repo.save("a", "base\n");
        repo.save("b", "base\n");
        repo.git(&["add", "a", "b"]);
        repo.git(&["commit", "-qm", "base"]);
        repo.git(&["branch", "main"]);
        repo.git(&["config", "branch.topic.moonshipBase", "main"]);
        repo.save("b", "kept\n");
        let (kept, _) = discard(discard_preview(root).unwrap(), None, "x").unwrap();
        repo.save("a", "mine\n");
        repo.git(&["commit", "-qam", "mine"]);
        repo.git(&["checkout", "-q", "main"]);
        repo.save("a", "theirs\n");
        repo.git(&["commit", "-qam", "theirs"]);
        repo.git(&["checkout", "-q", "topic"]);
        bring(bring_preview(root, Way::Update).unwrap(), false).unwrap();
        // Written by hand: all that is left is to go on.
        repo.save("a", "both\n");
        let before = resume_preview(root).unwrap();
        assert!(before.unresolved.is_empty());

        let ran = repo.0.join(".git/ran");
        let program = format!("touch '{}'; exit 1", ran.display());
        for (key, attribute) in [("filter.x.clean", "* filter=x\n"), ("merge.x.driver", "* merge=x\n"), ("remote.origin.uploadpack", "")] {
            repo.git(&["config", key, &program]);
            fs::write(repo.0.join(".git/info/attributes"), attribute).unwrap();
            assert_eq!(discard_preview(root).err(), Some(UNTRUSTED), "{key}");
            assert_eq!(restore(root, &kept).err(), Some(UNTRUSTED), "{key}");
            assert_eq!(resume_preview(root).err(), Some(UNTRUSTED), "{key}");
            assert!(settle(before.clone(), "a", Settle::Theirs).is_err(), "{key}");
            assert!(proceed(before.clone()).is_err(), "{key}");
            assert!(abort(before.clone()).is_err(), "{key}");
            assert!(!ran.exists(), "{key}");
            assert_eq!(fs::read_to_string(repo.0.join("a")).unwrap(), "both\n", "{key}");
            // Reading what is paused runs a status, as any Git program does:
            // only with the settings plain again.
            repo.git(&["config", "--unset", key]);
            assert_eq!(paused(root).operation, Some(Operation::Merge), "{key}");
        }
        fs::remove_file(repo.0.join(".git/info/attributes")).unwrap();
        // With the settings plain again, the same steps go.
        proceed(resume_preview(root).unwrap()).unwrap();
        assert_eq!(repo.git(&["show", "HEAD:a"]), "both\n");
        assert_eq!(restore(root, &kept).unwrap(), 1);
        assert_eq!(fs::read_to_string(repo.0.join("b")).unwrap(), "kept\n");
    });
}
