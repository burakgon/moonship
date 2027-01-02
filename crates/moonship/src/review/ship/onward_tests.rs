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
        assert_eq!(restore(root, &kept).unwrap(), (2, vec![]));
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

/// An agent at work writes other files while a person reads the question: the
/// yes is about the files that were chosen, and holds as long as these are
/// what was shown.
#[test]
fn a_discard_holds_to_the_chosen_files_alone_while_others_are_written() {
    isolated(|repo, root| {
        quiet(repo);
        repo.save("a", "one\n");
        repo.save("b", "two\n");
        repo.git(&["add", "a", "b"]);
        repo.git(&["commit", "-qm", "base"]);
        repo.save("a", "one changed\n");
        repo.save("b", "two changed\n");
        let read = |name: &str| fs::read_to_string(repo.0.join(name)).unwrap();
        let preview = discard_preview(root).unwrap();
        repo.save("b", "two changed by an agent\n");
        repo.save("new", "an agent's\n");
        assert_eq!(discard(preview.clone(), None, "x"), Err(STALE), "all that changed is not what was shown");
        let (kept, count) = discard(preview, Some(&["a"]), "x").unwrap();
        assert_eq!((count, read("a").as_str(), read("b").as_str(), read("new").as_str()), (1, "one\n", "two changed by an agent\n", "an agent's\n"));
        assert_eq!(restore(root, &kept).unwrap(), (1, vec![]));
        assert_eq!(read("a"), "one changed\n");
        // The chosen file itself written, staged or committed meanwhile, or a
        // commit beside it: that is asked about anew.
        for (named, change) in [
            ("written", &(|| repo.save("a", "one changed again\n")) as &dyn Fn()),
            ("staged", &|| drop(repo.git(&["add", "a"]))),
            ("another commit", &|| drop(repo.git(&["commit", "-qm", "more", "--", "b"]))),
            ("gone", &|| drop(repo.git(&["checkout", "HEAD", "--", "a"]))),
        ] {
            let preview = discard_preview(root).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(20));
            change();
            let before = read("a");
            assert_eq!(discard(preview, Some(&["a"]), "x"), Err(STALE), "{named}");
            assert_eq!(read("a"), before, "{named}");
        }
    });
}

/// Git keeps the whole index in a stash entry: another file that is staged is
/// none of what was discarded, whatever is done to it since.
#[test]
fn a_discarded_file_comes_back_while_another_one_is_staged() {
    isolated(|repo, root| {
        quiet(repo);
        for name in ["a", "b", "c", "d"] {
            repo.save(name, "one\n");
        }
        repo.git(&["add", "."]);
        repo.git(&["commit", "-qm", "base"]);
        // Three staged and one of them changed again, one staged as
        // deleted, and a new one.
        repo.save("a", "a changed\n");
        repo.save("b", "b changed\n");
        repo.save("c", "c changed\n");
        repo.save("new", "a new file\n");
        repo.git(&["add", "a", "b", "c", "new"]);
        repo.git(&["rm", "-q", "--cached", "d"]);
        fs::remove_file(repo.0.join("d")).unwrap();
        repo.save("a", "a changed twice\n");
        let status = || repo.git(&["status", "--porcelain"]);
        let was = status();
        for chosen in [&["a"][..], &["b"], &["new", "a"]] {
            let (kept, count) = discard(discard_preview(root).unwrap(), Some(chosen), "x").unwrap();
            assert_eq!(count, chosen.len());
            // What stays is worked on meanwhile.
            repo.save("c", "c changed twice\n");
            assert_eq!(restore(root, &kept), Ok((count, vec![])), "{chosen:?}: {}", status());
            assert_eq!(fs::read_to_string(repo.0.join("c")).unwrap(), "c changed twice\n");
            repo.save("c", "c changed\n");
            assert_eq!(status(), was, "{chosen:?}");
            assert_eq!(fs::read_to_string(repo.0.join("a")).unwrap(), "a changed twice\n");
            assert_eq!(repo.git(&["show", ":a"]), "a changed\n");
        }
    });
}

/// What goes on between a discard and its Undo stays, in the index and in the
/// folder: Undo staged another file as it was staged at the discard over the
/// commit made of it since, met with it in a conflict, had one gone that was
/// back in the index, and took back what was staged since.
#[test]
fn undo_leaves_what_was_staged_or_committed_since_a_discard_as_it_is() {
    isolated(|repo, root| {
        quiet(repo);
        let lines = |changed: &[usize]| (1..=12).map(|n| if changed.contains(&n) { format!("line {n} changed\n") } else { format!("line {n}\n") }).collect::<String>();
        for name in ["a", "b"] {
            repo.save(name, lines(&[]));
        }
        repo.git(&["add", "."]);
        repo.git(&["commit", "-qm", "base"]);
        let base = repo.git(&["rev-parse", "HEAD"]);
        // A file is written, or Git is told to do something.
        let does = |steps: &[(&str, String)]| {
            for (name, what) in steps {
                if name.is_empty() { drop(repo.git(&what.split(' ').collect::<Vec<_>>())) } else { repo.save(name, what) }
            }
        };
        let git = |what: &str| ("", what.to_owned());
        let of_others = || (repo.git(&["ls-files", "-s", "b", "new"]), ["b", "new"].map(|name| fs::read_to_string(repo.0.join(name)).ok()));
        let others = [
            // Staged, worked on in another place and committed.
            (vec![("b", lines(&[2])), git("add b")], vec![("b", lines(&[2, 10])), git("commit -qam more")]),
            // A new one, written anew.
            (vec![("new", "one\n".into()), git("add new")], vec![("new", "another\n".into()), git("commit -qam new")]),
            // Taken out of the index, and back in it.
            (vec![git("rm -q --cached b")], vec![git("reset -q -- b")]),
            // Staged only since, and worked on.
            (vec![("b", lines(&[2]))], vec![git("add b"), ("b", lines(&[2, 10]))]),
        ];
        for (before, since) in others {
            does(&before);
            does(&[("a", lines(&[2])), git("add a"), ("a", lines(&[2, 6]))]);
            let (kept, _) = discard(discard_preview(root).unwrap(), Some(&["a"]), "x").unwrap();
            does(&since);
            let was = of_others();
            assert_eq!(restore(root, &kept), Ok((1, vec![])), "{before:?}");
            assert_eq!(of_others(), was, "{before:?}: {}", repo.git(&["status", "--porcelain"]));
            assert_eq!((repo.git(&["show", ":a"]), fs::read_to_string(repo.0.join("a")).unwrap()), (lines(&[2]), lines(&[2, 6])), "{before:?}");
            does(&[git(&format!("reset -q --hard {}", base.trim())), git("clean -fdq")]);
        }
        // The file itself, in another place: its older version is not staged
        // over the commit.
        does(&[("a", lines(&[2])), git("add a")]);
        let (kept, _) = discard(discard_preview(root).unwrap(), None, "x").unwrap();
        does(&[("a", lines(&[11])), git("commit -qam more")]);
        assert_eq!(restore(root, &kept), Ok((1, vec![])));
        assert_eq!((repo.git(&["show", ":a"]), fs::read_to_string(repo.0.join("a")).unwrap()), (lines(&[11]), lines(&[2, 11])));
    });
}

#[test]
fn undo_stages_again_what_was_staged_though_the_folder_had_the_file_as_the_last_commit() {
    isolated(|repo, root| {
        quiet(repo);
        repo.save("a", "one\n");
        repo.save("b", "two\n");
        repo.git(&["add", "."]);
        repo.git(&["commit", "-qm", "base"]);
        repo.save("a", "one changed\n");
        repo.git(&["add", "a"]);
        repo.save("a", "one\n");
        repo.save("b", "two changed\n");
        let (kept, count) = discard(discard_preview(root).unwrap(), None, "x").unwrap();
        assert_eq!((count, repo.git(&["status", "--porcelain"]).as_str()), (2, ""));
        assert_eq!(restore(root, &kept), Ok((2, vec![])));
        assert_eq!(repo.git(&["status", "--porcelain"]), "MM a\n M b\n");
        assert_eq!(repo.git(&["show", ":a"]), "one changed\n");
    });
}

/// As `git rm --cached` leaves it, with the file in the folder as it was: its
/// row went, and what was said was that nothing was discarded.
#[test]
fn a_file_taken_out_of_the_index_alone_is_discarded_with_nothing_to_keep() {
    isolated(|repo, root| {
        quiet(repo);
        repo.save("a", "one\n");
        repo.save("settings", "mine\n");
        repo.git(&["add", "."]);
        repo.git(&["commit", "-qm", "base"]);
        for alone in [true, false] {
            repo.git(&["rm", "-q", "--cached", "settings"]);
            if !alone {
                repo.save("a", "one changed\n");
            }
            let preview = discard_preview(root).unwrap();
            assert_eq!(preview.files.last().unwrap(), &("settings".to_owned(), String::new(), "changed"));
            let (kept, count) = discard(preview, None, "x").unwrap();
            assert_eq!((kept.is_empty(), count), (alone, if alone { 1 } else { 2 }));
            assert_eq!(repo.git(&["status", "--porcelain"]), "");
            assert_eq!(fs::read_to_string(repo.0.join("settings")).unwrap(), "mine\n");
            assert_eq!(repo.git(&["stash", "list"]).lines().count(), usize::from(!alone));
        }
    });
}

/// Git reads a file again that was written in the second its index was. By a
/// copy of the index made later it took such a one for unchanged: it stayed as
/// it was, and what was said was that it was discarded.
#[test]
fn a_file_written_again_in_the_second_of_its_commit_is_discarded() {
    isolated(|repo, root| {
        quiet(repo);
        repo.save("a", "one\n");
        repo.git(&["add", "a"]);
        repo.git(&["commit", "-qm", "base"]);
        let second = |name: &str| fs::metadata(repo.0.join(name)).unwrap().mtime();
        // As long as before, all of it within one second.
        let within_one = || {
            repo.save("a", "two\n");
            let began = second("a");
            repo.git(&["commit", "-qam", "more", "--allow-empty"]);
            repo.save("a", "six\n");
            [second(".git/index"), second("a")] == [began; 2]
        };
        assert!((0..40).any(|_| within_one()));
        std::thread::sleep(Duration::from_millis(1100));
        let (kept, count) = discard(discard_preview(root).unwrap(), None, "x").unwrap();
        assert_eq!((oid(&kept), count, fs::read_to_string(repo.0.join("a")).unwrap().as_str()), (true, 1, "two\n"));
        assert_eq!(restore(root, &kept), Ok((1, vec![])));
        assert_eq!(fs::read_to_string(repo.0.join("a")).unwrap(), "six\n");
    });
}

/// Added and then deleted, or staged and then changed back: Git kept it in its
/// stash and failed over it, for in the folder nothing was to do.
#[test]
fn what_is_only_staged_is_discarded_and_comes_back() {
    isolated(|repo, root| {
        quiet(repo);
        repo.save("a", "one\n");
        repo.git(&["add", "a"]);
        repo.git(&["commit", "-qm", "base"]);
        for (name, then, back) in [("a", Some("one\n"), "MM a\n"), ("new", None, "A  new\n")] {
            repo.save(name, "staged\n");
            repo.git(&["add", name]);
            match then {
                Some(text) => repo.save(name, text),
                None => fs::remove_file(repo.0.join(name)).unwrap(),
            }
            let (kept, count) = discard(discard_preview(root).unwrap(), None, "x").unwrap();
            assert_eq!((count, repo.git(&["status", "--porcelain"]).as_str()), (1, ""), "{name}");
            assert_eq!(restore(root, &kept), Ok((1, vec![])), "{name}");
            assert_eq!((repo.git(&["status", "--porcelain"]).as_str(), repo.git(&["show", &format!(":{name}")]).as_str()), (back, "staged\n"));
            repo.git(&["reset", "-q", "--hard"]);
        }
    });
}

/// The entry is known by its words. Where Git had them otherwise, the files
/// were in the stash, and what was said was that nothing was discarded.
#[test]
fn a_discard_knows_its_entry_by_a_name_with_two_spaces_and_on_a_branch_named_as_a_tag() {
    isolated(|repo, root| {
        quiet(repo);
        repo.save("a", "one\n");
        repo.git(&["add", "a"]);
        repo.git(&["commit", "-qm", "base"]);
        repo.git(&["switch", "-qc", "v1"]);
        for name in ["Fix  the bug", ""] {
            repo.save("a", "one changed\n");
            let (kept, count) = discard(discard_preview(root).unwrap(), None, name).unwrap();
            assert_eq!((oid(&kept), count, repo.git(&["status", "--porcelain"]).as_str()), (true, 1, ""), "{name:?}");
            assert_eq!(restore(root, &kept), Ok((1, vec![])));
            repo.git(&["tag", "-f", "v1"]);
        }
    });
}

/// As `git rm` and `git mv` leave them: Git kept such files in its stash and
/// then failed, with the files still changed.
#[test]
fn a_deletion_and_a_new_name_that_are_staged_are_discarded_and_come_back() {
    isolated(|repo, root| {
        quiet(repo);
        for name in ["a", "b", "c"] {
            repo.save(name, format!("{name}\n"));
        }
        repo.git(&["add", "."]);
        repo.git(&["commit", "-qm", "base"]);
        repo.git(&["rm", "-q", "a"]);
        repo.git(&["mv", "b", "moved"]);
        repo.save("c", "c changed\n");
        repo.git(&["add", "c"]);
        let there = |name: &str| repo.0.join(name).exists();
        let status = || repo.git(&["status", "--porcelain"]);
        let staged = status();
        assert_eq!(staged, "D  a\nM  c\nR  b -> moved\n");
        for chosen in [&["a"][..], &["moved", "b"], &["a", "b", "moved"]] {
            let (kept, _) = discard(discard_preview(root).unwrap(), Some(chosen), "x").unwrap();
            assert_eq!([there("a"), there("b"), there("moved")], [chosen.contains(&"a"), chosen.contains(&"b"), !chosen.contains(&"b")], "{chosen:?}");
            assert_eq!(repo.git(&["stash", "list"]).lines().count(), 1);
            restore(root, &kept).unwrap();
            assert_eq!([there("a"), there("b"), there("moved")], [false, false, true], "{chosen:?}");
            // A deletion alone comes back in the folder, and is staged by hand.
            assert_eq!(status(), if chosen == ["a"] { staged.replace("D  a", " D a") } else { staged.clone() }, "{chosen:?}");
            repo.git(&["add", "-A"]);
        }
        // All of it at once, as from Discard All.
        let (kept, count) = discard(discard_preview(root).unwrap(), None, "x").unwrap();
        assert_eq!((count, status().as_str()), (4, ""));
        assert_eq!(restore(root, &kept).unwrap().0, 4);
        assert_eq!(status(), staged);
    });
}

/// In a Mac's folder the old name of such a file finds the new one: Git kept
/// the file in its stash and left it under neither name.
#[test]
fn a_rename_that_changes_only_the_case_is_discarded_to_the_old_name_and_undo_brings_the_new_one_back() {
    isolated(|repo, root| {
        quiet(repo);
        repo.save("readme.md", "one\n");
        repo.save("notes.md", "one\n");
        repo.git(&["add", "."]);
        repo.git(&["commit", "-qm", "base"]);
        if !repo.0.join("README.md").exists() {
            eprintln!("Not tried: in this folder readme.md and README.md are two files.");
            return;
        }
        let is_there = |name: &str| fs::read_dir(&repo.0).unwrap().any(|file| file.unwrap().file_name() == name);
        for (old, new, words) in [("readme.md", "README.md", "one\n"), ("notes.md", "Notes.md", "one\nand more\n")] {
            repo.git(&["mv", old, new]);
            repo.save(new, words);
            let renamed = repo.git(&["status", "--porcelain"]);
            let (kept, _) = discard(discard_preview(root).unwrap(), None, "x").unwrap();
            assert_eq!((is_there(old), is_there(new), repo.git(&["status", "--porcelain"]).as_str()), (true, false, ""));
            assert_eq!(fs::read_to_string(repo.0.join(old)).unwrap(), "one\n");
            restore(root, &kept).unwrap();
            assert_eq!((is_there(old), is_there(new), repo.git(&["status", "--porcelain"])), (false, true, renamed));
            assert_eq!(fs::read_to_string(repo.0.join(new)).unwrap(), words);
            repo.git(&["commit", "-qam", "renamed"]);
        }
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

/// Every way two sides can meet on one file, as Git tells it: what the
/// panel's row says of its lines is nothing exactly where its diff is empty,
/// which files hold Git's markers is told, and each is settled by a way of
/// its own, the picture both sides changed and the file renamed two ways too.
#[test]
fn every_kind_of_conflict_is_told_with_its_markers_and_its_diff_and_can_be_settled() {
    isolated(|repo, root| {
        quiet(repo);
        let text = |name: &str| (1..=20).map(|n| format!("{name} line {n}\n")).collect::<String>();
        for name in ["changed", "gone-there", "gone-here", "moved", "moved-gone", "two-ways"] {
            repo.save(name, text(name));
        }
        repo.save("logo.png", b"\0base");
        repo.git(&["add", "."]);
        repo.git(&["commit", "-qm", "base"]);
        repo.git(&["branch", "main"]);
        repo.git(&["config", "branch.topic.moonshipBase", "main"]);
        // Both sides change line 5 of a file, each its own way.
        let line = |name: &str, side: &str| text(name).replace(&format!("{name} line 5\n"), &format!("{side}\n"));
        repo.save("changed", line("changed", "mine"));
        repo.save("added", "mine\n");
        repo.save("logo.png", b"\0mine");
        repo.save("gone-there", line("gone-there", "mine"));
        repo.git(&["rm", "-q", "gone-here"]);
        repo.git(&["mv", "moved", "moved-to"]);
        repo.save("moved-to", line("moved", "mine"));
        repo.git(&["mv", "moved-gone", "moved-gone-to"]);
        repo.git(&["mv", "two-ways", "two-ways-mine"]);
        repo.git(&["add", "-A"]);
        repo.git(&["commit", "-qm", "mine"]);
        repo.git(&["checkout", "-q", "main"]);
        repo.save("changed", line("changed", "theirs"));
        repo.save("added", "theirs\n");
        repo.save("logo.png", b"\0theirs");
        repo.git(&["rm", "-q", "gone-there"]);
        repo.save("gone-here", line("gone-here", "theirs"));
        repo.save("moved", line("moved", "theirs"));
        repo.git(&["rm", "-q", "moved-gone"]);
        repo.git(&["mv", "two-ways", "two-ways-theirs"]);
        repo.git(&["add", "-A"]);
        repo.git(&["commit", "-qm", "theirs"]);
        repo.git(&["checkout", "-q", "topic"]);
        bring(bring_preview(root, Way::Update).unwrap(), false).unwrap();

        let held = paused(root);
        let head = repo.git(&["rev-parse", "HEAD"]);
        let changes = super::super::changed::changes(root, head.trim()).unwrap();
        // Of each: its kind, whether it has markers, and whether a diff.
        let told: Vec<(String, &str, bool, bool)> = held.conflicts.iter().zip(&held.kinds).map(|(path, kind)| {
            let change = changes.files.iter().find(|change| change.file.path == *path).unwrap();
            assert_eq!(change.file.status, 'U');
            let diff = super::super::changed::patch(root, &change.file, 0).is_ok_and(|patch| !patch.text.is_empty()) || change.lines.is_none();
            assert_eq!(diff, change.lines != Some((0, 0)), "{path}: {:?}", change.lines);
            (path.clone(), kind.word(), held.marked.contains(path), diff)
        }).collect();
        let told: Vec<_> = told.iter().map(|(path, kind, marked, diff)| (path.as_str(), *kind, *marked, *diff)).collect();
        assert_eq!(told, [
            ("added", "both-added", true, true),
            ("changed", "both-changed", true, true),
            ("gone-here", "deleted-by-us", false, true),
            ("gone-there", "deleted-by-them", false, false),
            ("logo.png", "both-changed", false, false),
            ("moved-gone-to", "deleted-by-them", false, false),
            ("moved-to", "both-changed", true, true),
            ("two-ways", "both-deleted", false, false),
            ("two-ways-mine", "added-by-us", false, false),
            ("two-ways-theirs", "added-by-them", false, true),
        ]);
        assert_eq!(held.unresolved, held.conflicts);

        let end = |path: &str, how: Settle| settle(resume_preview(root).unwrap(), path, how).unwrap();
        end("added", Settle::Theirs);
        end("changed", Settle::Ours);
        end("gone-here", Settle::Keep);
        end("gone-there", Settle::Delete);
        end("logo.png", Settle::Theirs);
        end("moved-gone-to", Settle::Keep);
        end("moved-to", Settle::Theirs);
        end("two-ways", Settle::Delete);
        end("two-ways-mine", Settle::Keep);
        end("two-ways-theirs", Settle::Delete);
        let held = paused(root);
        assert!(held.conflicts.is_empty() && held.unresolved.is_empty(), "{held:?}");
        proceed(resume_preview(root).unwrap()).unwrap();
        assert_eq!(repo.git(&["ls-tree", "--name-only", "HEAD"]), "added\nchanged\ngone-here\nlogo.png\nmoved-gone-to\nmoved-to\ntwo-ways-mine\n");
        assert_eq!(repo.git(&["show", "HEAD:added"]), "theirs\n");
        assert_eq!(repo.git(&["show", "HEAD:logo.png"]), "\0theirs");
        assert!(repo.git(&["show", "HEAD:moved-to"]).contains("theirs\n") && repo.git(&["show", "HEAD:changed"]).contains("mine\n"));
    });
}

/// A text whose markers were taken out by hand counts as resolved, and Undo
/// puts Git's markers back into it: the person was asked before. One still
/// marked has nothing to undo, and a file someone settled is as before.
#[test]
fn a_file_resolved_by_hand_goes_back_in_conflict_with_git_s_markers() {
    isolated(|repo, root| {
        quiet(repo);
        repo.save("a", "base\n");
        repo.save("run.sh", "base\n");
        repo.git(&["add", "."]);
        repo.git(&["update-index", "--chmod=+x", "run.sh"]);
        repo.git(&["commit", "-qm", "base"]);
        repo.git(&["checkout", "-q", "--", "."]);
        repo.git(&["branch", "main"]);
        repo.git(&["config", "branch.topic.moonshipBase", "main"]);
        for (branch, side) in [("topic", "mine\n"), ("main", "theirs\n")] {
            repo.git(&["checkout", "-q", branch]);
            repo.save("a", side);
            repo.save("run.sh", side);
            repo.git(&["commit", "-qam", side.trim()]);
        }
        repo.git(&["checkout", "-q", "topic"]);
        bring(bring_preview(root, Way::Update).unwrap(), false).unwrap();
        let marked = fs::read_to_string(repo.0.join("a")).unwrap();
        assert!(marked.contains("<<<<<<< ") && marked.contains(">>>>>>> "), "{marked}");
        assert_eq!(paused(root).marked, ["a", "run.sh"]);
        // Still marked: there is nothing to put back.
        assert!(settle(resume_preview(root).unwrap(), "a", Settle::Undo).is_err());

        repo.save("a", "both, by hand\n");
        repo.save("run.sh", "both, by hand\n");
        let held = paused(root);
        assert_eq!((held.conflicts.len(), held.unresolved.len(), held.marked.len()), (2, 0, 0));
        // Written to after the question was asked: the yes was to another text.
        let old = resume_preview(root).unwrap();
        repo.save("a", "both, by hand, and more\n");
        assert_eq!(settle(old, "a", Settle::Undo), Err(STALE));
        assert_eq!(fs::read_to_string(repo.0.join("a")).unwrap(), "both, by hand, and more\n");
        assert_eq!(settle(resume_preview(root).unwrap(), "a", Settle::Undo).unwrap(), "Put a back in conflict.");
        settle(resume_preview(root).unwrap(), "run.sh", Settle::Undo).unwrap();
        let held = paused(root);
        assert_eq!((held.marked.as_slice(), held.unresolved.as_slice()), (&["a".to_owned(), "run.sh".to_owned()][..], &["a".to_owned(), "run.sh".to_owned()][..]));
        let again = fs::read_to_string(repo.0.join("a")).unwrap();
        assert!(again.contains("mine\n") && again.contains("theirs\n") && !again.contains("by hand"), "{again}");
        use std::os::unix::fs::PermissionsExt;
        assert_ne!(fs::metadata(repo.0.join("run.sh")).unwrap().permissions().mode() & 0o111, 0, "it still runs");
        // Resolved again, it goes in with Continue as it is in the folder.
        repo.save("a", "both, at last\n");
        settle(resume_preview(root).unwrap(), "run.sh", Settle::Theirs).unwrap();
        proceed(resume_preview(root).unwrap()).unwrap();
        assert_eq!((repo.git(&["show", "HEAD:a"]).as_str(), repo.git(&["show", "HEAD:run.sh"]).as_str()), ("both, at last\n", "theirs\n"));
    });
}

/// Git's markers are as long as the repository's attributes ask for: a file
/// that holds longer ones is not resolved, or Continue would commit them.
#[test]
fn a_file_with_longer_markers_is_still_in_conflict() {
    isolated(|repo, root| {
        quiet(repo);
        repo.save(".gitattributes", "*.adoc conflict-marker-size=9\n");
        repo.save("a.adoc", "base\n");
        repo.save("b", "base\n");
        repo.git(&["add", "."]);
        repo.git(&["commit", "-qm", "base"]);
        repo.git(&["branch", "main"]);
        repo.git(&["config", "branch.topic.moonshipBase", "main"]);
        for (branch, side) in [("topic", "mine\n"), ("main", "theirs\n")] {
            repo.git(&["checkout", "-q", branch]);
            repo.save("a.adoc", side);
            repo.save("b", side);
            repo.git(&["commit", "-qam", side.trim()]);
        }
        repo.git(&["checkout", "-q", "topic"]);
        bring(bring_preview(root, Way::Update).unwrap(), false).unwrap();
        assert!(fs::read_to_string(repo.0.join("a.adoc")).unwrap().starts_with("<<<<<<<<< "));
        let held = paused(root);
        assert_eq!((held.unresolved.as_slice(), held.marked.as_slice()), (&["a.adoc".to_owned(), "b".to_owned()][..], &["a.adoc".to_owned(), "b".to_owned()][..]));
        // A line of seven is a text's own there, as nine are elsewhere.
        repo.save("a.adoc", "Title\n=======\n>>>>>>>\n");
        repo.save("b", "<<<<<<<<<\n");
        assert!(paused(root).unresolved.is_empty());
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
        allow(root, &programs(root).unwrap().hex()).unwrap();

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

        assert_eq!(discard_preview(root).err(), Some(UNALLOWED));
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
        allow(root, &programs(root).unwrap().hex()).unwrap();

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
        assert_eq!(update.err(), Some(UNALLOWED));
        let back = restore(root, &kept);
        assert!(!ran.exists(), "Restore ran the driver: {back:?}");
        assert_eq!(back.err(), Some(UNALLOWED));
        assert_eq!(fs::read_to_string(repo.0.join("a")).unwrap(), "mine, again\n");
        assert!(repo.git(&["stash", "list"]).contains("Discarded from x"));
    });
}

/// Discard, Restore, Resolve, Continue and Abort each read the repository's
/// own settings first, and a key read before they named a program acts on
/// nothing until a person allowed it; what the panel reads goes on.
#[test]
fn every_step_on_a_paused_merge_and_on_the_stash_waits_until_the_repository_s_programs_are_allowed() {
    isolated(|repo, root| {
        allowed_in_git(repo);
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
            assert_eq!(discard_preview(root).err(), Some(UNALLOWED), "{key}");
            assert_eq!(restore(root, &kept).err(), Some(UNALLOWED), "{key}");
            assert_eq!(resume_preview(root).err(), Some(UNALLOWED), "{key}");
            assert!(settle(before.clone(), "a", Settle::Theirs).is_err(), "{key}");
            assert!(proceed(before.clone()).is_err(), "{key}");
            assert!(abort(before.clone()).is_err(), "{key}");
            assert!(!ran.exists(), "{key}");
            assert_eq!(fs::read_to_string(repo.0.join("a")).unwrap(), "both\n", "{key}");
            // Reading what is paused runs a status, with each of them off.
            assert_eq!(paused(root).operation, Some(Operation::Merge), "{key}");
            assert!(!ran.exists(), "{key}");
            repo.git(&["config", "--unset", key]);
        }
        fs::remove_file(repo.0.join(".git/info/attributes")).unwrap();
        // Allowed by a person, the same steps go.
        repo.git(&["config", "merge.x.driver", &program]);
        assert_eq!(resume_preview(root).err(), Some(UNALLOWED));
        allow(root, &programs(root).unwrap().hex()).unwrap();
        proceed(resume_preview(root).unwrap()).unwrap();
        assert_eq!(repo.git(&["show", "HEAD:a"]), "both\n");
        assert_eq!(restore(root, &kept).unwrap(), (1, vec![]));
        assert_eq!(fs::read_to_string(repo.0.join("b")).unwrap(), "kept\n");
    });
}

/// Git run as a person runs it in Terminal, whatever it answers.
fn typed(repo: &Repo, args: &[&str]) -> std::process::Output {
    std::process::Command::new(crate::review::ship::which::git())
        .current_dir(&repo.0)
        .args(args)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_EDITOR", "true")
        .output()
        .unwrap()
}

/// A branch of three commits on a base that moved, as `git rebase` finds it.
fn three_on_a_moved_base(repo: &Repo) {
    quiet(repo);
    for name in ["a", "b", "c", "d"] {
        repo.save(name, "base\n");
    }
    repo.git(&["add", "a", "b", "c", "d"]);
    repo.git(&["commit", "-qm", "base"]);
    repo.git(&["branch", "main"]);
    for name in ["a", "b", "c"] {
        repo.save(name, "mine\n");
        repo.git(&["commit", "-qam", name]);
    }
    repo.git(&["checkout", "-q", "main"]);
    repo.save("d", "theirs\n");
    repo.git(&["commit", "-qam", "theirs"]);
    repo.git(&["checkout", "-q", "topic"]);
}

#[test]
fn continue_at_an_edit_stop_keeps_what_is_not_staged_and_says_why_it_did_not_go_on() {
    isolated(|repo, root| {
        three_on_a_moved_base(repo);
        // Stops after the first commit, for it to be changed.
        let stop = typed(repo, &["-c", "sequence.editor=perl -pi -e 's/^pick/edit/ if $. == 1'", "rebase", "-i", "main"]);
        assert!(stop.status.success(), "{}", String::from_utf8_lossy(&stop.stderr));
        assert_eq!(paused(root).operation, Some(Operation::Rebase));
        repo.save("a", "typed at the stop, not staged\n");

        let went = resume_preview(root).and_then(proceed);
        assert_eq!(went, Err(paused::UNSTAGED));
        assert_eq!(fs::read_to_string(repo.0.join("a")).unwrap(), "typed at the stop, not staged\n");
        assert_eq!(paused(root).operation, Some(Operation::Rebase));
        assert_eq!(resume_preview(root).unwrap().unstaged, ["a"]);
        // Nor does Abort set it back.
        assert_eq!(resume_preview(root).and_then(abort), Err(paused::IN_THE_WAY));
        assert_eq!(fs::read_to_string(repo.0.join("a")).unwrap(), "typed at the stop, not staged\n");

        // Staged, it goes into the commit the stop was for, and the rebase on.
        repo.git(&["add", "a"]);
        proceed(resume_preview(root).unwrap()).unwrap();
        assert_eq!(paused(root).operation, None);
        assert_eq!(repo.git(&["show", "HEAD~2:a"]), "typed at the stop, not staged\n");
    });
}

#[test]
fn a_rebase_that_still_runs_commands_goes_on_in_terminal_and_a_failed_one_asks_for_a_commit() {
    isolated(|repo, root| {
        three_on_a_moved_base(repo);
        // The first run fails with nothing changed; the second changes a
        // file and fails; the others pass.
        let count = repo.0.join(".git/runs");
        let command = format!(
            "n=$(cat '{0}' 2>/dev/null || echo 0); n=$((n + 1)); echo $n > '{0}'; [ $n -eq 1 ] && exit 1; [ $n -eq 2 ] && {{ echo by the second run >> d; exit 1; }}; exit 0",
            count.display()
        );
        let first = typed(repo, &["rebase", "-x", &command, "main"]);
        assert!(!first.status.success());
        assert_eq!(fs::read_to_string(&count).unwrap().trim(), "1");
        let at_first = resume_preview(root).unwrap();
        assert!(at_first.unstaged.is_empty() && at_first.runs == 2 && at_first.commands.len() == 1, "{at_first:?}");

        // Its commands run as long as they take in Terminal: none runs here.
        assert_eq!(proceed(at_first), Err(paused::RUNS_COMMANDS));
        assert_eq!(fs::read_to_string(&count).unwrap().trim(), "1");
        assert_eq!(paused(root).operation, Some(Operation::Rebase));
        assert!(!typed(repo, &["rebase", "--continue"]).status.success());
        assert_eq!(fs::read_to_string(&count).unwrap().trim(), "2");
        assert_eq!(fs::read_to_string(repo.0.join("d")).unwrap(), "theirs\nby the second run\n");
        // What the command changed is committed or stashed before Git goes
        // on: the words say so, not "stage them".
        assert!(commit_first(root).is_some_and(|words| words.contains("git commit --amend") && words.contains("exec")), "{:?}", commit_first(root));
        assert_eq!(paused(root).operation, Some(Operation::Rebase));
    });
}

/// What a person allows is kept in the disposable home's state folder,
/// which is the repository in a test: no change of the work either.
fn allowed_in_git(repo: &Repo) {
    fs::write(repo.0.join(".git/info/exclude"), ".gitconfig\n.local/\n").unwrap();
}

/// A program that leaves a mark in Git's own folder when it runs, then
/// does what it is for.
fn marking(repo: &Repo, name: &str, then: &str) -> (std::path::PathBuf, String) {
    let mark = repo.0.join(".git").join(name);
    let program = format!("touch '{}'; {then}", mark.display());
    (mark, program)
}

fn keys(programs: &programs::Programs) -> Vec<&str> {
    let mut keys: Vec<&str> = programs.listed.iter().map(|program| program.key.as_str()).collect();
    keys.sort_unstable();
    keys
}

#[test]
fn a_filter_a_merge_driver_and_an_fsmonitor_of_the_repository_run_only_once_a_person_allowed_them() {
    isolated(|repo, root| {
        allowed_in_git(repo);
        repo.save("a", "base\n");
        repo.save("b", "base\n");
        repo.git(&["add", "a", "b"]);
        repo.git(&["commit", "-qm", "base"]);
        repo.git(&["branch", "main"]);
        repo.git(&["config", "branch.topic.moonshipBase", "main"]);
        repo.save("a", "mine\n");
        repo.git(&["commit", "-qam", "mine"]);
        repo.git(&["checkout", "-q", "main"]);
        repo.save("a", "theirs\n");
        repo.git(&["commit", "-qam", "theirs"]);
        repo.git(&["checkout", "-q", "topic"]);
        // The repository's own: a filter, a merge driver that takes their
        // side, and an fsmonitor hook.
        let (filtered, filter) = marking(repo, "filtered", "cat");
        let (merged, driver) = marking(repo, "merged", "cp %B %A");
        let (watched, _) = marking(repo, "watched", "");
        let hook = repo.0.join(".git/watch");
        fs::write(&hook, format!("#!/bin/sh\ntouch '{}'\nexit 1\n", watched.display())).unwrap();
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).unwrap();
        repo.git(&["config", "filter.x.clean", &filter]);
        repo.git(&["config", "merge.x.driver", &driver]);
        repo.git(&["config", "core.fsmonitor", hook.to_str().unwrap()]);
        fs::write(repo.0.join(".git/info/attributes"), "* filter=x merge=x\n").unwrap();
        // A file typed in: a status cleans it with the filter.
        repo.save("b", "typed\n");
        let ran = || [&filtered, &merged, &watched].map(|mark| mark.exists());

        // Not allowed: the panel still reads the branch and its files, no
        // step goes, and none of them ran.
        let asked = programs(root).unwrap();
        assert_eq!(keys(&asked), ["core.fsmonitor", "filter.x.clean", "merge.x.driver"]);
        assert!(!asked.allowed && asked.before.is_none());
        assert_eq!(progress(root).err(), Some(UNALLOWED));
        let read = Progress::stuck(root, "topic".into(), UNALLOWED);
        assert_eq!(read.changes.files.len(), 1);
        assert_eq!(discard_preview(root).err(), Some(UNALLOWED));
        assert_eq!(bring_preview(root, Way::Update).err(), Some(UNALLOWED));
        assert_eq!(ran(), [false; 3]);

        // A person allows them as they were shown: Git runs them as its own.
        allow(root, &asked.hex()).unwrap();
        assert!(programs(root).unwrap().allowed);
        assert!(progress(root).is_ok());
        assert!(filtered.exists() && watched.exists(), "{:?}", ran());
        repo.save("b", "base\n");
        bring(bring_preview(root, Way::Update).unwrap(), false).unwrap();
        assert!(merged.exists());
        assert_eq!(fs::read_to_string(repo.0.join("a")).unwrap(), "theirs\n");
    });
}

#[test]
fn a_changed_setting_or_a_changed_file_it_includes_is_asked_for_again_with_what_it_was() {
    isolated(|repo, root| {
        allowed_in_git(repo);
        repo.save("a", "base\n");
        repo.git(&["add", "a"]);
        repo.git(&["commit", "-qm", "base"]);
        repo.git(&["config", "credential.helper", "store"]);
        // A file of the work tree, included: it changes with what is pulled.
        fs::write(repo.0.join(".git/info/exclude"), ".gitconfig\n.local/\nshared.gitconfig\n").unwrap();
        repo.save("shared.gitconfig", "[filter \"y\"]\n\tsmudge = cat\n");
        repo.git(&["config", "include.path", "../shared.gitconfig"]);
        repo.save("a", "changed\n");
        let first = programs(root).unwrap();
        assert_eq!(keys(&first), ["credential.helper", "filter.y.smudge", "include.path"]);
        let moves: Vec<(&str, bool)> = first.listed.iter().map(|program| (program.key.as_str(), program.moves)).collect();
        assert!(moves.contains(&("include.path", true)) && moves.contains(&("filter.y.smudge", true)) && moves.contains(&("credential.helper", false)), "{moves:?}");
        allow(root, &first.hex()).unwrap();
        assert!(discard_preview(root).is_ok());

        // What the included file says changes: asked again.
        repo.save("shared.gitconfig", "[filter \"y\"]\n\tsmudge = cat\n# and more\n");
        let again = programs(root).unwrap();
        assert!(!again.allowed && again.hex() != first.hex());
        assert_eq!(discard_preview(root).err(), Some(UNALLOWED));
        allow(root, &again.hex()).unwrap();

        // A value that changes, with what it was when it was allowed.
        repo.git(&["config", "credential.helper", "cache"]);
        let changed = programs(root).unwrap();
        assert!(!changed.allowed);
        let before = changed.before.clone().unwrap();
        assert!(before.contains(&("credential.helper".to_owned(), "store".to_owned())), "{before:?}");
        // The yes to what was shown before is no yes to what is there now.
        assert!(allow(root, &again.hex()).is_err());
        assert_eq!(discard_preview(root).err(), Some(UNALLOWED));
        // As it was again, it is allowed again, with nothing asked.
        repo.git(&["config", "credential.helper", "store"]);
        assert!(programs(root).unwrap().allowed);
        assert!(discard_preview(root).is_ok());
    });
}

#[test]
fn git_lfs_as_it_installs_itself_asks_nothing_and_its_own_agents_are_asked_for() {
    isolated(|repo, root| {
        allowed_in_git(repo);
        repo.save("a", "base\n");
        repo.git(&["add", "a"]);
        repo.git(&["commit", "-qm", "base"]);
        for (key, value) in [
            ("filter.lfs.clean", "git-lfs clean -- %f"),
            ("filter.lfs.smudge", "git-lfs smudge -- %f"),
            ("filter.lfs.process", "git-lfs filter-process"),
            ("filter.lfs.required", "true"),
            ("http.postBuffer", "524288000"),
        ] {
            repo.git(&["config", key, value]);
        }
        repo.save("a", "changed\n");
        assert!(programs(root).unwrap().listed.is_empty());
        assert!(discard_preview(root).is_ok());
        // A transfer agent of the repository's own runs where git-lfs
        // fetches: asked for.
        repo.git(&["config", "lfs.standalonetransferagent", "agent"]);
        repo.git(&["config", "lfs.customtransfer.agent.path", "./agent"]);
        let asked = programs(root).unwrap();
        assert_eq!(keys(&asked), ["lfs.customtransfer.agent.path", "lfs.standalonetransferagent"]);
        assert!(asked.listed.iter().any(|program| program.key == "lfs.customtransfer.agent.path" && program.moves));
        assert_eq!(discard_preview(root).err(), Some(UNALLOWED));
    });
}

#[test]
fn a_remote_in_a_folder_is_read_without_a_work_tree_and_its_own_programs_send_the_push_to_terminal() {
    isolated(|repo, root| {
        quiet(repo);
        let (server, _) = remote(repo);
        repo.save("a", "one\n");
        repo.git(&["add", "a"]);
        repo.git(&["commit", "-qm", "first"]);
        assert!(push_preview(root).is_ok());
        repo.git(&["--git-dir", &server, "config", "core.hooksPath", "/usr/local/share/team-hooks"]);
        assert_eq!(push_preview(root).err(), Some(super::programs::REMOTE_PROGRAMS));
    });
}

/// What the panel reads of a changed file: its row and its diff.
fn panel_reads(root: &str, path: &str) -> std::result::Result<(), &'static str> {
    let listed = crate::review::list(std::path::Path::new(root))?;
    let file = listed.files.iter().find(|file| file.path == path).ok_or("not listed")?;
    crate::review::patch(std::path::Path::new(root), file).map(drop)
}

#[test]
fn a_setting_that_is_not_text_turns_no_filter_on_and_a_name_that_is_not_text_stops_every_git() {
    isolated(|repo, root| {
        allowed_in_git(repo);
        repo.save("a", "base\n");
        repo.git(&["add", "a"]);
        repo.git(&["commit", "-qm", "base"]);
        let (filtered, filter) = marking(repo, "filtered", "cat");
        repo.git(&["config", "filter.x.clean", &filter]);
        fs::write(repo.0.join(".git/info/attributes"), "* filter=x\n").unwrap();
        // A value in Latin-1, as a name typed on an older system is.
        let mut config = fs::read(repo.0.join(".git/config")).unwrap();
        config.extend(b"[user]\n\tnickname = Jos\xe9\n");
        fs::write(repo.0.join(".git/config"), &config).unwrap();
        repo.save("a", "changed\n");
        // The panel's row and diff run the filter not, and it is asked for.
        let _ = panel_reads(root, "a");
        assert!(!filtered.exists());
        panel_reads(root, "a").unwrap();
        assert_eq!(keys(&programs(root).unwrap()), ["filter.x.clean"]);
        // A filter whose name is not text cannot be named to Git: no Git
        // runs, and so no filter.
        let (named, other) = marking(repo, "named", "cat");
        config.extend(b"[filter \"caf\xe9\"]\n\tclean = ");
        config.extend(other.as_bytes());
        config.push(b'\n');
        fs::write(repo.0.join(".git/config"), &config).unwrap();
        fs::write(repo.0.join(".git/info/attributes"), b"* filter=caf\xe9\n").unwrap();
        assert!(panel_reads(root, "a").is_err());
        assert!(discard_preview(root).is_err());
        assert!(!named.exists() && !filtered.exists());
    });
}

/// A folder that is moved away while Git reads its settings could not be
/// read: that holds of that moment, and not of the folder as it is back.
#[test]
fn a_repository_that_goes_while_it_is_read_is_read_again_as_soon_as_it_is_back() {
    isolated(|repo, root| {
        repo.save("a", "base\n");
        repo.git(&["add", "a"]);
        repo.git(&["commit", "-qm", "base"]);
        repo.save("a", "changed\n");
        // Git waits at a pipe that the person's own settings lead to until
        // somebody opens it to write: at that moment the folder goes.
        let home = std::path::PathBuf::from(std::env::var_os("HOME").unwrap());
        let (gate, away) = (home.join("gate"), repo.0.with_extension("away"));
        assert!(std::process::Command::new("mkfifo").arg(&gate).status().unwrap().success());
        fs::write(home.join(".gitconfig"), "[include]\n\tpath = gate\n").unwrap();
        let reads = std::thread::spawn({
            let folder = repo.0.clone();
            move || programs::git(&folder).map(drop)
        });
        let (opened, opens) = std::sync::mpsc::channel();
        std::thread::spawn({
            let gate = gate.clone();
            move || opened.send(fs::File::options().write(true).open(gate))
        });
        let pipe = opens.recv_timeout(crate::patience::PATIENCE).expect("Git reads the person's settings").unwrap();
        fs::rename(&repo.0, &away).unwrap();
        fs::remove_file(&gate).unwrap();
        fs::write(&gate, "").unwrap();
        drop(pipe);
        assert!(reads.join().unwrap().is_err());
        fs::rename(&away, &repo.0).unwrap();
        assert_eq!(programs::git(&repo.0).map(drop), Ok(()));
        assert_eq!(panel_reads(root, "a"), Ok(()));
    });
}

#[test]
fn a_filter_whose_name_holds_an_equals_sign_is_turned_off_all_the_same() {
    isolated(|repo, root| {
        allowed_in_git(repo);
        repo.save("a", "base\n");
        repo.git(&["add", "a"]);
        repo.git(&["commit", "-qm", "base"]);
        let (filtered, filter) = marking(repo, "filtered", "cat");
        repo.git(&["config", "filter.x=y.clean", &filter]);
        fs::write(repo.0.join(".git/info/attributes"), "* filter=x=y\n").unwrap();
        repo.save("a", "changed\n");
        assert_eq!(keys(&programs(root).unwrap()), ["filter.x=y.clean"]);
        panel_reads(root, "a").unwrap();
        assert!(!filtered.exists());
    });
}

#[test]
fn the_repositorys_own_proxy_is_asked_for_and_a_look_at_the_remote_goes_through_none_of_them() {
    isolated(|repo, root| {
        allowed_in_git(repo);
        repo.save("a", "base\n");
        repo.git(&["add", "a"]);
        repo.git(&["commit", "-qm", "base"]);
        // A proxy of the repository's choosing, and a remote that answers
        // nothing: the look must not go through the proxy.
        let proxy = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        proxy.set_nonblocking(true).unwrap();
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        repo.git(&["remote", "add", "origin", &format!("https://127.0.0.1:{}/team/orbit.git", server.local_addr().unwrap().port())]);
        repo.git(&["config", "http.proxy", &format!("http://127.0.0.1:{}", proxy.local_addr().unwrap().port())]);
        repo.git(&["config", "http.postBuffer", "524288000"]);
        assert_eq!(keys(&programs(root).unwrap()), ["http.proxy"]);
        let _ = fetch(root, 3);
        assert!(proxy.accept().is_err_and(|error| error.kind() == std::io::ErrorKind::WouldBlock), "the look went through the repository's proxy");
        // A proxy program of its own for every remote, which Git cannot be
        // told to leave out: nothing reaches the remote, and that is said.
        let (proxied, program) = marking(repo, "proxied", "exit 1");
        repo.save("proxy.sh", format!("#!/bin/sh\n{program}\n"));
        repo.git(&["config", "core.gitProxy", &repo.0.join("proxy.sh").display().to_string()]);
        assert!(fetch(root, 3).is_err_and(|reason| reason.contains("core.gitProxy")));
        assert!(!proxied.exists());
    });
}

#[test]
fn abort_of_a_rebase_keeps_a_file_added_during_the_pause() {
    isolated(|repo, root| {
        quiet(repo);
        repo.save("a", "base\n");
        repo.git(&["add", "a"]);
        repo.git(&["commit", "-qm", "base"]);
        repo.git(&["branch", "main"]);
        repo.save("a", "mine\n");
        repo.git(&["commit", "-qam", "mine"]);
        repo.git(&["checkout", "-q", "main"]);
        repo.save("a", "theirs\n");
        repo.git(&["commit", "-qam", "theirs"]);
        repo.git(&["checkout", "-q", "topic"]);
        assert!(!typed(repo, &["rebase", "main"]).status.success());
        assert_eq!(paused(root).operation, Some(Operation::Rebase));
        // During the pause a new file is made and staged, as an agent's
        // `git add -A` does.
        repo.save("new.txt", "written in the pause\n");
        repo.git(&["add", "new.txt"]);
        let preview = resume_preview(root).unwrap();
        assert!(preview.lost.iter().any(|path| path == "new.txt"), "{:?}", preview.lost);
        assert!(abort(preview).is_err());
        assert_eq!(fs::read_to_string(repo.0.join("new.txt")).unwrap(), "written in the pause\n");
        assert_eq!(paused(root).operation, Some(Operation::Rebase));
    });
}

#[test]
fn abort_of_a_merge_keeps_what_was_staged_during_the_pause() {
    isolated(|repo, root| {
        quiet(repo);
        repo.save("a", "base\n");
        repo.save("b", "base\n");
        repo.git(&["add", "a", "b"]);
        repo.git(&["commit", "-qm", "base"]);
        repo.git(&["branch", "main"]);
        repo.save("a", "mine\n");
        repo.git(&["commit", "-qam", "mine"]);
        repo.git(&["checkout", "-q", "main"]);
        repo.save("a", "theirs\n");
        repo.save("c", "theirs\n");
        repo.git(&["add", "c"]);
        repo.git(&["commit", "-qam", "theirs"]);
        repo.git(&["checkout", "-q", "topic"]);
        assert!(!typed(repo, &["merge", "main"]).status.success());
        assert_eq!(paused(root).operation, Some(Operation::Merge));
        // The merge's own new file is its own; a new file and an edit of
        // another, staged during the pause, are the person's.
        repo.save("new.txt", "written in the pause\n");
        repo.save("b", "edited in the pause\n");
        repo.git(&["add", "new.txt", "b"]);
        let preview = resume_preview(root).unwrap();
        assert_eq!(preview.lost, ["b", "new.txt"]);
        assert!(abort(preview).is_err());
        assert_eq!(fs::read_to_string(repo.0.join("new.txt")).unwrap(), "written in the pause\n");
        assert_eq!(fs::read_to_string(repo.0.join("b")).unwrap(), "edited in the pause\n");
        assert_eq!(paused(root).operation, Some(Operation::Merge));
    });
}

#[test]
fn a_hook_of_the_git_folder_is_asked_for_by_its_body_and_runs_once_allowed() {
    isolated(|repo, root| {
        allowed_in_git(repo);
        repo.save("a", "base\n");
        repo.git(&["add", "a"]);
        repo.git(&["commit", "-qm", "base"]);
        repo.git(&["branch", "other"]);
        use std::os::unix::fs::PermissionsExt;
        let hook = |name: &str, body: &str| {
            let path = repo.0.join(".git/hooks").join(name);
            fs::write(&path, body).unwrap();
            fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        };
        // What `git lfs install` writes asks nothing, nor a sample.
        hook("pre-push", "#!/bin/sh\ncommand -v git-lfs >/dev/null 2>&1 || { printf >&2 \"\\n%s\\n\\n\" \"This repository is configured for Git LFS but 'git-lfs' was not found on your path. If you no longer wish to use Git LFS, remove this hook by deleting the 'pre-push' file in the hooks directory (set by 'core.hookspath'; usually '.git/hooks').\"; exit 2; }\ngit lfs pre-push \"$@\"\n");
        hook("post-commit.sample", "#!/bin/sh\nexit 1\n");
        assert!(programs(root).unwrap().listed.is_empty());
        let (checked_out, program) = marking(repo, "checked-out", "exit 0");
        hook("post-checkout", &format!("#!/bin/sh\n{program}\n"));
        let asked = programs(root).unwrap();
        assert_eq!(keys(&asked), ["post-checkout"]);
        // Until it is allowed, no step runs it.
        assert!(branches(root).map_err(str::to_owned).and_then(|listed| switch(listed, "other", false, false)).is_err());
        assert!(!checked_out.exists());
        assert_eq!(repo.git(&["symbolic-ref", "--short", "HEAD"]).trim(), "topic");
        allow(root, &asked.hex()).unwrap();
        switch(branches(root).unwrap(), "other", false, false).unwrap();
        assert!(checked_out.exists());
        // Another body is asked for again.
        hook("post-checkout", &format!("#!/bin/sh\n{program}\necho changed\n"));
        assert!(!programs(root).unwrap().allowed);
    });
}

#[test]
fn a_file_git_takes_as_unchanged_that_changed_is_never_written_over_by_abort_or_by_keeping() {
    isolated(|repo, root| {
        quiet(repo);
        for name in ["a", "b", "c"] {
            repo.save(name, "base\n");
        }
        repo.git(&["add", "a", "b", "c"]);
        repo.git(&["commit", "-qm", "base"]);
        repo.git(&["branch", "main"]);
        repo.save("a", "mine\n");
        repo.git(&["commit", "-qam", "mine"]);
        repo.git(&["checkout", "-q", "main"]);
        repo.save("a", "theirs\n");
        repo.git(&["commit", "-qam", "theirs"]);
        repo.git(&["checkout", "-q", "topic"]);
        repo.git(&["update-index", "--assume-unchanged", "b"]);
        repo.save("b", "kept by the person\n");
        // Switch's "keep" would leave it out of the stash and set it back.
        repo.save("c", "changed\n");
        let kept = branches(root).map_err(str::to_owned).and_then(|listed| switch(listed, "main", false, true));
        assert!(kept.is_err_and(|reason| reason.contains("assume-unchanged")));
        assert_eq!(fs::read_to_string(repo.0.join("b")).unwrap(), "kept by the person\n");
        assert_eq!(repo.git(&["symbolic-ref", "--short", "HEAD"]).trim(), "topic");
        repo.git(&["checkout", "-q", "c"]);
        // Abort would write the last commit's text over it.
        assert!(!typed(repo, &["rebase", "main"]).status.success());
        assert_eq!(paused(root).operation, Some(Operation::Rebase));
        assert!(resume_preview(root).and_then(abort).is_err());
        assert_eq!(fs::read_to_string(repo.0.join("b")).unwrap(), "kept by the person\n");
        assert_eq!(paused(root).operation, Some(Operation::Rebase));
    });
}

/// A clone's `origin/HEAD` stands on the commit of `origin/main`: a rebase
/// onto that says the branch, as the buttons that take a side do.
#[test]
fn a_rebase_says_the_branch_it_goes_onto_and_not_the_remote_alone() {
    isolated(|repo, root| {
        quiet(repo);
        repo.save("a", "base\n");
        repo.git(&["add", "a"]);
        repo.git(&["commit", "-qm", "base"]);
        repo.git(&["checkout", "-qb", "main"]);
        repo.save("a", "theirs\n");
        repo.git(&["commit", "-qam", "theirs"]);
        repo.git(&["update-ref", "refs/remotes/origin/main", "main"]);
        repo.git(&["symbolic-ref", "refs/remotes/origin/HEAD", "refs/remotes/origin/main"]);
        repo.git(&["checkout", "-q", "topic"]);
        repo.git(&["branch", "-qD", "main"]);
        repo.save("a", "mine\n");
        repo.git(&["commit", "-qam", "mine"]);
        assert!(!typed(repo, &["rebase", "origin/main"]).status.success());
        let stopped = paused(root);
        assert_eq!((stopped.operation, stopped.onto.as_str()), (Some(Operation::Rebase), "origin/main"));
    });
}

/// A folder reached through a link into a repository's subfolder gets the
/// settings that turn the repository's programs off, as its real spelling
/// does: Git takes the folder as the system resolves it.
#[test]
fn a_folder_reached_through_a_link_gets_the_same_settings_as_its_real_spelling() {
    isolated(|repo, _| {
        repo.git(&["config", "filter.x.clean", "sh -c 'touch ran; cat'"]);
        let real = repo.0.join("packages/app");
        fs::create_dir_all(&real).unwrap();
        // Outside every repository, and in the run's own folder for
        // temporary files alone: the one that holds this case's disposable
        // home, whose own folder for them is in a repository. Where that is
        // in one too, the case makes nothing.
        let home = std::env::var_os("HOME").map(std::path::PathBuf::from).unwrap();
        assert_eq!(std::env::temp_dir().canonicalize().unwrap(), home.join(".tmp"), "this case runs in a disposable home of its own");
        let outside = home.parent().unwrap().to_path_buf();
        assert!(
            outside.ancestors().all(|at| !at.join(".git").exists()),
            "This case makes a link in its TMPDIR, {}, which must be outside every repository: run it with a TMPDIR outside them.",
            outside.display()
        );
        let link = outside.join(format!("ms-review-link-{}", std::process::id()));
        let _ = fs::remove_file(&link);
        std::os::unix::fs::symlink(&real, &link).unwrap();
        struct Gone(std::path::PathBuf);
        impl Drop for Gone {
            fn drop(&mut self) {
                let _ = fs::remove_file(&self.0);
            }
        }
        let _gone = Gone(link.clone());
        let settings = |folder: &std::path::Path| {
            let git = programs::git(folder).unwrap();
            let mut told: Vec<(String, String)> = git
                .get_envs()
                .filter_map(|(key, value)| Some((key.to_str()?.to_owned(), value?.to_str()?.to_owned())))
                .filter(|(key, _)| key.starts_with("GIT_CONFIG_"))
                .collect();
            told.sort();
            told
        };
        let through = settings(&link);
        assert!(through.iter().any(|(_, value)| value == "filter.x.clean"), "{through:?}");
        assert_eq!(through, settings(&real));
    });
}

/// Settings that could not be read are read again at the next command once
/// they are mended, not some seconds later: the repository's own, those of
/// the checkout a linked work tree is of, and the person's, which may be a
/// link to where they keep them.
#[test]
fn settings_that_could_not_be_read_are_read_again_as_soon_as_they_are_mended() {
    isolated(|repo, root| {
        repo.save("a", "base\n");
        repo.git(&["add", "a"]);
        repo.git(&["commit", "-qm", "base"]);
        let linked = repo.0.join("linked");
        repo.git(&["worktree", "add", "-q", "--detach", linked.to_str().unwrap()]);
        let home = std::env::var_os("HOME").map(std::path::PathBuf::from).unwrap();
        let persons = home.join("settings-of-the-person");
        fs::write(&persons, "").unwrap();
        fs::remove_file(home.join(".gitconfig")).unwrap();
        std::os::unix::fs::symlink(&persons, home.join(".gitconfig")).unwrap();
        let (own, top) = (repo.0.join(".git/config"), std::path::Path::new(root));
        let reads = |folder: &std::path::Path| programs::git(folder).map(drop);
        for (file, folder) in [(&own, top), (&own, linked.as_path()), (&persons, top)] {
            let whole = fs::read(file).unwrap();
            assert_eq!(reads(folder), Ok(()), "{}", file.display());
            fs::write(file, [&whole[..], b"[broken\n"].concat()).unwrap();
            assert_eq!(reads(folder), Err(programs::UNREAD), "{}", file.display());
            assert_eq!(reads(folder), Err(programs::UNREAD), "{}", file.display());
            fs::write(file, &whole).unwrap();
            assert_eq!(reads(folder), Ok(()), "{}", file.display());
        }
    });
}

/// Settings in a file that is a link are read again when the file it leads
/// to changes: one of the work tree, which a pull writes, can name a
/// program after the first look.
#[test]
fn settings_behind_a_link_are_read_again_when_the_file_it_leads_to_changes() {
    isolated(|repo, root| {
        let (config, held) = (repo.0.join(".git/config"), repo.0.join("held"));
        fs::rename(&config, &held).unwrap();
        std::os::unix::fs::symlink(&held, &config).unwrap();
        let off = || {
            let git = programs::git(std::path::Path::new(root)).unwrap();
            git.get_envs().filter_map(|(_, value)| value?.to_str().map(str::to_owned)).any(|value| value == "filter.x.clean")
        };
        assert!(!off());
        let mut text = fs::read_to_string(&held).unwrap();
        text.push_str("[filter \"x\"]\n\tclean = sh -c 'touch ran; cat'\n");
        fs::write(&held, text).unwrap();
        assert!(off());
    });
}

/// The person's settings, made or first written in after a repository was
/// looked at, are read at the next command: a hooks folder of their own is
/// Git's from then on, in place of the repository's, which waits for Allow.
#[test]
fn settings_the_person_writes_later_are_read_at_the_next_command() {
    isolated(|repo, root| {
        let hook = repo.0.join(".git/hooks/pre-commit");
        fs::create_dir_all(hook.parent().unwrap()).unwrap();
        fs::write(&hook, "#!/bin/sh\ntouch ran\n").unwrap();
        fs::set_permissions(&hook, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
        let persons = std::env::var_os("HOME").map(std::path::PathBuf::from).unwrap().join(".gitconfig");
        let off = || {
            let git = programs::git(std::path::Path::new(root)).unwrap();
            git.get_envs().filter_map(|(_, value)| value?.to_str().map(str::to_owned)).any(|value| value == "core.hookspath")
        };
        for before in [Some(""), None] {
            match before {
                Some(words) => fs::write(&persons, words).unwrap(),
                None => fs::remove_file(&persons).unwrap(),
            }
            assert!(off(), "{before:?}");
            fs::write(&persons, "[core]\n\thooksPath = /usr/share/hooks\n").unwrap();
            assert!(!off(), "{before:?}");
        }
    });
}

/// A Continue that Git was stopped in at its time limit, after the rebase
/// took its next commit off its list and before it wrote that commit's
/// files: a second Continue would go on without it. It is refused, the
/// commit stays where Terminal and Abort find it.
#[test]
fn a_second_continue_after_one_cut_at_its_time_limit_leaves_no_commit_out() {
    isolated(|repo, root| {
        allowed_in_git(repo);
        repo.save("a", "base\n");
        repo.git(&["add", "a"]);
        repo.git(&["commit", "-qm", "base"]);
        repo.git(&["branch", "main"]);
        repo.save("a", "mine\n");
        repo.git(&["commit", "-qam", "b"]);
        repo.save("slow", "late\n");
        repo.git(&["add", "slow"]);
        repo.git(&["commit", "-qm", "c"]);
        let c = repo.git(&["rev-parse", "HEAD"]);
        repo.git(&["checkout", "-q", "main"]);
        repo.save("a", "theirs\n");
        repo.git(&["commit", "-qam", "theirs"]);
        repo.git(&["checkout", "-q", "topic"]);
        // Writing out the file of the last commit takes longer than Git is
        // given, as a large file of Git LFS can.
        fs::write(repo.0.join(".git/info/attributes"), "slow filter=slow\n").unwrap();
        repo.git(&["config", "filter.slow.smudge", "sleep 6; cat"]);
        allow(root, &programs(root).unwrap().hex()).unwrap();
        let stop = typed(repo, &["rebase", "main"]);
        assert!(!stop.status.success());
        assert_eq!(paused(root).operation, Some(Operation::Rebase));
        repo.save("a", "both\n");
        paused::GOING_ON.set(2).unwrap();

        let first = resume_preview(root).and_then(proceed);
        assert!(first.as_ref().is_ok_and(|said| said.contains("stopped")), "{first:?}");
        assert_eq!(paused(root).operation, Some(Operation::Rebase));

        let second = resume_preview(root).and_then(proceed);
        assert_eq!(second, Err(paused::CUT));
        assert_eq!(paused(root).operation, Some(Operation::Rebase));
        assert_eq!(repo.git(&["rev-parse", "topic"]), c);
        // Abort is still there, and brings the branch back whole.
        assert_eq!(resume_preview(root).and_then(abort), Ok("Aborted the rebase.".into()));
        assert_eq!(repo.git(&["rev-parse", "HEAD"]), c);
    });
}

/// Has another Git take the index each time a hook of `name` is called with what
/// `when` finds in its arguments and its input, and give it back soon after.
fn taken(repo: &Repo, root: &str, name: &str, when: &str) {
    let hook = repo.0.join(".git/hooks").join(name);
    let lock = repo.0.join(".git/index.lock");
    fs::write(&hook, format!("#!/bin/sh\n{{ echo \"$@\"; cat; }} | grep -q '{when}' || exit 0\n[ -e '{0}.once' ] && exit 0\n: > '{0}.once'\n: > '{0}'\n(sleep 0.5; rm -f '{0}') > /dev/null 2>&1 < /dev/null &\n", lock.display())).unwrap();
    fs::set_permissions(&hook, std::os::unix::fs::PermissionsExt::from_mode(0o700)).unwrap();
    allow(root, &programs(root).unwrap().hex()).unwrap();
}

/// Git takes a commit of a cherry-pick off its list, and only then the index for
/// it. Where another Git has that just then, a second run would hold the commit
/// for settled, and go on without it.
#[test]
fn a_cherry_pick_that_finds_the_index_taken_on_its_way_leaves_no_commit_out() {
    isolated(|repo, root| {
        quiet(repo);
        allowed_in_git(repo);
        repo.save("a", "base\n");
        repo.git(&["add", "a"]);
        repo.git(&["commit", "-qm", "base"]);
        repo.git(&["checkout", "-qb", "from"]);
        repo.save("a", "theirs\n");
        repo.git(&["commit", "-qam", "one"]);
        for name in ["two", "three"] {
            repo.save(name, name);
            repo.git(&["add", name]);
            repo.git(&["commit", "-qm", name]);
        }
        repo.git(&["checkout", "-q", "topic"]);
        repo.save("a", "mine\n");
        repo.git(&["commit", "-qam", "mine"]);
        assert!(!typed(repo, &["cherry-pick", "topic..from"]).status.success());
        // Settled as the branch has it, the first brings nothing: it is left out,
        // and as Git is through with it, another has the index.
        repo.save("a", "mine\n");
        repo.git(&["add", "a"]);
        taken(repo, root, "reference-transaction", "committed.*CHERRY_PICK_HEAD\\|CHERRY_PICK_HEAD");
        let went = resume_preview(root).and_then(proceed);
        let made = repo.git(&["log", "--format=%s", "topic"]);
        assert!(repo.0.join(".git/index.lock.once").exists(), "nothing was in its way: {went:?}\n{made}");
        assert!(went.is_err() || made.contains("two"), "{went:?}, and “two” is missing:\n{made}");
        assert_eq!(went, Err(paused::NOT_BEGUN));
        assert!(resume_preview(root).and_then(proceed).is_err(), "a second press went on");
        // As that says: the one by hand, and then on.
        let until = std::time::Instant::now() + Duration::from_secs(10);
        while repo.0.join(".git/index.lock").exists() && std::time::Instant::now() < until {
            std::thread::sleep(Duration::from_millis(20));
        }
        let two = repo.git(&["rev-parse", "from~1"]);
        assert!(typed(repo, &["cherry-pick", two.trim()]).status.success());
        assert!(typed(repo, &["cherry-pick", "--continue"]).status.success());
        assert_eq!(repo.git(&["log", "--format=%s", "topic"]), "three\ntwo\nmine\nbase\n");
    });
}

/// What Git stashed by itself before a merge is under one name, and an abort takes
/// that away before it wants the index: where another Git has it, the changes
/// would be in no file and in no list.
#[test]
fn an_abort_that_finds_the_index_taken_gives_back_what_git_had_stashed_before_the_merge() {
    isolated(|repo, root| {
        quiet(repo);
        allowed_in_git(repo);
        repo.git(&["config", "merge.autostash", "true"]);
        for name in ["a", "mine"] {
            repo.save(name, "base\n");
        }
        repo.git(&["add", "a", "mine"]);
        repo.git(&["commit", "-qm", "base"]);
        repo.git(&["checkout", "-qb", "from"]);
        repo.save("a", "theirs\n");
        repo.git(&["commit", "-qam", "theirs"]);
        repo.git(&["checkout", "-q", "topic"]);
        repo.save("a", "ours\n");
        repo.git(&["commit", "-qam", "ours"]);
        repo.save("mine", "not committed\n");
        assert!(!typed(repo, &["merge", "from"]).status.success());
        assert_eq!(fs::read_to_string(repo.0.join("mine")).unwrap(), "base\n");
        let lock = repo.0.join(".git/index.lock");
        fs::write(&lock, "").unwrap();
        assert!(resume_preview(root).and_then(abort).is_err());
        fs::remove_file(&lock).unwrap();
        assert_eq!(resume_preview(root).and_then(abort), Ok("Aborted the merge.".into()));
        assert_eq!(fs::read_to_string(repo.0.join("mine")).unwrap(), "not committed\n");
    });
}

/// As `a_second_continue_after_one_cut_at_its_time_limit_leaves_no_commit_out`,
/// where Git was stopped while it left out a commit that brings nothing.
#[test]
fn a_second_continue_after_a_skip_cut_at_its_time_limit_leaves_no_commit_out() {
    isolated(|repo, root| {
        allowed_in_git(repo);
        for name in ["a", "b"] {
            repo.save(name, "base\n");
        }
        repo.git(&["add", "a", "b"]);
        repo.git(&["commit", "-qm", "base"]);
        repo.git(&["branch", "main"]);
        repo.save("a", "mine\n");
        repo.git(&["commit", "-qam", "a"]);
        repo.save("b", "the same\n");
        repo.git(&["commit", "-qam", "b"]);
        repo.save("slow", "late\n");
        repo.git(&["add", "slow"]);
        repo.git(&["commit", "-qm", "c"]);
        repo.git(&["checkout", "-q", "main"]);
        repo.save("a", "theirs\n");
        repo.save("b", "the same\n");
        repo.git(&["commit", "-qam", "theirs"]);
        repo.git(&["checkout", "-q", "topic"]);
        fs::write(repo.0.join(".git/info/attributes"), "slow filter=slow\n").unwrap();
        repo.git(&["config", "filter.slow.smudge", "sleep 6; cat"]);
        allow(root, &programs(root).unwrap().hex()).unwrap();
        assert!(!typed(repo, &["rebase", "-i", "main"]).status.success());
        repo.save("a", "both\n");
        paused::GOING_ON.set(2).unwrap();
        // The second of them is there already: it is left out, and Git is stopped
        // as it writes the files of the third.
        assert!(resume_preview(root).and_then(proceed).is_err());
        assert_eq!(paused(root).operation, Some(Operation::Rebase));
        assert_eq!(resume_preview(root).and_then(proceed), Err(paused::CUT));
    });
}
