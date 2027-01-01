use super::super::tests::Repo;
use super::*;
use crate::wire::{self, Request};
use std::os::unix::{
    fs::{PermissionsExt, symlink},
    net::UnixStream,
};

fn open(repo: &Repo, path: &str) -> (Call, Document) {
    let c = catalog(&repo.0).unwrap();
    let call = Call::list(1, repo.0.to_str().unwrap()).open(c.project, path);
    let Answer::File(doc) = call.perform(&repo.0).unwrap() else {
        panic!()
    };
    (call, doc)
}
#[test]
fn tracks_real_sources_including_untracked_but_omits_ignored_and_private_files() {
    let repo = Repo::new();
    repo.save(".gitignore", "secret\n");
    repo.save("secret", "ignored");
    repo.save(".env", "secrets");
    repo.save("tracked", "ok");
    repo.git(&["add", "tracked"]);
    fs::create_dir(repo.0.join("src")).unwrap();
    repo.save("src/türkçe 😄", "ü!");
    let c = catalog(&repo.0.join("src")).unwrap();
    assert!(c.git);
    assert_eq!(c.root, repo.0.to_str().unwrap());
    assert_eq!(c.paths, [".gitignore", "src/türkçe 😄", "tracked"]);
    for path in [
        ".env",
        "secret",
        "..",
        "src/../secret",
        "/etc/passwd",
        ".git/config",
        "src/.GiT/config",
        "src//x",
        "unknown",
        "src/evil\n",
        "..\\file",
    ] {
        assert!(c.open(path).is_err(), "{path}");
    }
    repo.save(".gitignore", "secret\nsrc\n");
    let call = Call::list(1, &c.root).open(c.project, "src/türkçe 😄");
    assert_eq!(call.perform(&repo.0), Err(Issue::Changed));
}
/// A home where `git init` was typed is listed as one that is no repository,
/// with what Git follows in it; one that ignores a person's folders, as any
/// other repository.
#[test]
fn a_home_that_is_a_repository_is_not_read_whole() {
    super::super::ship::tests::isolated_home(|repo, _| {
        for folder in ["Documents", "bin"] {
            fs::create_dir(repo.0.join(folder)).unwrap();
        }
        for file in ["Documents/letter.txt", "bin/run", "bin/own", "notes.txt"] {
            repo.save(file, "mine");
        }
        repo.git(&["add", "bin/run"]);
        let c = catalog(&repo.0).unwrap();
        assert!(c.git);
        assert_eq!(c.paths, ["bin/run", "notes.txt"]);
        let tree = || manage::whole(c.root.clone(), c.project, true, false).unwrap();
        let folders = |c: &Catalog| c.lazy.iter().map(|lazy| (lazy.path.clone(), lazy.ignored)).collect::<Vec<_>>();
        assert_eq!((tree().paths, folders(&tree())), (vec!["notes.txt".to_owned()], vec![("Documents".to_owned(), false), ("bin".to_owned(), false)]));
        repo.save(".gitignore", "/Documents/\n");
        assert!(catalog(&repo.0).unwrap().paths.contains(&"bin/own".to_owned()));
        assert!(tree().paths.contains(&"bin/own".to_owned()) && folders(&tree()).contains(&("Documents".to_owned(), true)));
    });
}
#[test]
fn ordinary_folder_does_not_traverse_children() {
    let repo = Repo::new();
    fs::remove_dir_all(repo.0.join(".git")).unwrap();
    repo.save("sample.txt", "a");
    repo.save(".private", "a");
    fs::create_dir(repo.0.join("nested")).unwrap();
    repo.save("nested/a", "y");
    let c = catalog(&repo.0).unwrap();
    assert!(!c.git);
    assert_eq!(c.paths, ["sample.txt"]);
    assert!(c.open("nested/a").is_err())
}
#[test]
fn atomic_save_preserves_mode_bom_newlines_and_does_not_leave_a_temporary_file() {
    let repo = Repo::new();
    let p = "app.sh";
    repo.save(p, "\u{feff}one\r\ntwo\r\n");
    fs::set_permissions(repo.0.join(p), fs::Permissions::from_mode(0o755)).unwrap();
    let (call, doc) = open(&repo, p);
    assert!(doc.crlf && doc.editable);
    assert_eq!(doc.text, "one\ntwo\n");
    let size = fs::metadata(repo.0.join(p)).unwrap().len();
    assert!(doc.may_be(size) && !doc.may_be(size - 1) && !doc.may_be(size + 1));
    let save = call.clone().save(doc.revision, "one\nüç\n".into());
    let saved = save.perform(&repo.0).unwrap();
    assert_eq!(saved, call.perform(&repo.0).unwrap());
    assert_eq!(
        fs::read_to_string(repo.0.join(p)).unwrap(),
        "\u{feff}one\r\nüç\r\n"
    );
    assert_eq!(fs::metadata(repo.0.join(p)).unwrap().mode() & 0o777, 0o755);
    assert_eq!(save.perform(&repo.0), Err(Issue::Conflict));
    assert_eq!(fs::read_dir(&repo.0).unwrap().count(), 2);
}
#[test]
fn cannot_write_over_an_external_edit_another_checkout_or_an_identical_replacement() {
    let repo = Repo::new();
    let p = "script";
    repo.save(p, "alpha");
    repo.git(&["add", p]);
    repo.git(&["commit", "-qm", "a"]);
    let (call, doc) = open(&repo, p);
    let save = call.clone().save(doc.revision, "beta".into());
    repo.git(&["switch", "-qc", "next"]);
    assert_eq!(save.perform(&repo.0), Err(Issue::Changed));
    repo.git(&["switch", "-q", "topic"]);
    let dir = catalog(&repo.0).unwrap();
    let old = dir.open(p).unwrap();
    repo.save("replaced", "alpha");
    fs::rename(repo.0.join("replaced"), repo.0.join(p)).unwrap();
    assert_eq!(
        old.save(&repo.0, dir.project, doc.revision, "gamma", false),
        Err(Issue::Conflict)
    );
    assert_eq!(save.perform(&repo.0), Err(Issue::Conflict));
    repo.save(p, "someone else");
    assert_eq!(save.perform(&repo.0), Err(Issue::Conflict));
    assert_eq!(fs::read_to_string(repo.0.join(p)).unwrap(), "someone else");
}

/// A rebase has no branch out and goes from commit to commit: all through
/// it, the files opened before it and at each of its stops are those of the
/// branch it moves. With no branch out and no rebase, each commit is
/// another checkout.
#[test]
fn a_rebase_stands_for_the_branch_it_moves_at_each_of_its_stops() {
    let repo = Repo::new();
    let commit = |text: &str| {
        repo.save("a", text);
        repo.git(&["add", "a"]);
        repo.git(&["commit", "-qm", text.trim()]);
    };
    // Each stop is a conflict: Git ends with a failure.
    let rebase = |args: &[&str]| {
        let run = std::process::Command::new(crate::review::ship::which::git()).current_dir(&repo.0).args(args).env("GIT_CONFIG_GLOBAL", "/dev/null").env("GIT_EDITOR", "true").output().unwrap();
        assert!(!run.status.success(), "{args:?}");
    };
    commit("base\n");
    repo.git(&["branch", "main"]);
    commit("first\n");
    commit("second\n");
    repo.git(&["switch", "-q", "main"]);
    commit("main\n");
    repo.git(&["switch", "-q", "topic"]);
    let (before, _) = open(&repo, "a");
    let topic = catalog(&repo.0).unwrap().project;
    rebase(&["rebase", "-q", "main"]);
    let head = repo.git(&["rev-parse", "HEAD"]);
    assert_eq!(catalog(&repo.0).unwrap().project, topic);
    let Ok(Answer::File(stopped)) = before.perform(&repo.0) else { panic!() };
    assert!(stopped.text.contains("main\n") && stopped.text.contains("first\n"), "{}", stopped.text);
    let Ok(Answer::File(_)) = before.clone().save(stopped.revision, "both\n".into()).perform(&repo.0) else { panic!() };
    repo.git(&["add", "a"]);
    rebase(&["rebase", "--continue"]);
    assert_ne!(repo.git(&["rev-parse", "HEAD"]), head);
    assert_eq!(catalog(&repo.0).unwrap().project, topic);
    let Ok(Answer::File(again)) = before.perform(&repo.0) else { panic!() };
    assert!(again.text.contains("both\n") && again.text.contains("second\n"), "{}", again.text);
    // What was written at the first stop goes over no other text.
    assert_eq!(before.clone().save(stopped.revision, "late\n".into()).perform(&repo.0), Err(Issue::Conflict));
    repo.git(&["rebase", "--abort"]);
    assert_eq!(catalog(&repo.0).unwrap().project, topic);
    repo.git(&["checkout", "-q", "--detach", "topic"]);
    let here = catalog(&repo.0).unwrap().project;
    repo.git(&["checkout", "-q", "--detach", "main"]);
    let there = catalog(&repo.0).unwrap().project;
    assert!(here != there && here != topic && there != topic);
}
#[test]
fn locked_files_and_non_text_inputs_are_untouched() {
    let repo = Repo::new();
    repo.save("readable", "x");
    let lock = File::open(repo.0.join("readable")).unwrap();
    assert!(sys::try_lock(&lock).unwrap());
    let (call, doc) = open(&repo, "readable");
    assert_eq!(
        call.save(doc.revision, "y".into()).perform(&repo.0),
        Err(Issue::Busy)
    );
    drop(lock);
    fs::set_permissions(repo.0.join("readable"), fs::Permissions::from_mode(0o444)).unwrap();
    let (call, doc) = open(&repo, "readable");
    assert!(!doc.editable);
    assert_eq!(
        call.save(doc.revision, "y".into()).perform(&repo.0),
        Err(Issue::Protected)
    );
    repo.save("large", vec![b'a'; MAX + 1]);
    repo.save("binary", "hi\0there");
    repo.save("mixed", "a\r\nb\n");
    fs::hard_link(repo.0.join("binary"), repo.0.join("hard")).unwrap();
    repo.save("png", [0xff]);
    repo.save("utf8-ctrl", "hi\u{1b}");
    symlink("readable", repo.0.join("link")).unwrap();
    let c = catalog(&repo.0).unwrap();
    for (p, e) in [
        ("large", Issue::Large),
        ("mixed", Issue::Mixed),
        ("binary", Issue::Unsupported),
        ("link", Issue::Unsupported),
        ("png", Issue::Unsupported),
        ("utf8-ctrl", Issue::Unsupported),
        ("hard", Issue::Unsupported),
    ] {
        assert!(matches!(c.open(p),Err(err) if e==err), "{p}")
    }
}
#[test]
fn rejects_link_swaps_of_a_tracked_parent() {
    let repo = Repo::new();
    let other = Repo::new();
    fs::create_dir(repo.0.join("dir")).unwrap();
    repo.save("dir/file", "A");
    repo.git(&["add", "dir/file"]);
    other.save("file", "B");
    let (call, doc) = open(&repo, "dir/file");
    fs::remove_dir_all(repo.0.join("dir")).unwrap();
    symlink(&other.0, repo.0.join("dir")).unwrap();
    assert!(call.clone().perform(&repo.0).is_err());
    assert!(
        call.save(doc.revision, "C".into())
            .perform(&repo.0)
            .is_err()
    );
    assert_eq!(fs::read_to_string(other.0.join("file")).unwrap(), "B")
}
#[test]
fn file_protocol_rejects_ambiguous_operations_and_mismatched_content() {
    let list = Call::list(1, "/never-sent");
    let open = list.clone().open([9; 32], "file");
    let save = open.clone().save([4; 32], "next".into());
    for call in [&list, &open, &save] {
        let wire = Request::Document(Box::new(call.clone())).encode();
        assert!(!String::from_utf8_lossy(&wire).contains("/never-sent"));
        assert_eq!(
            Request::decode(&wire[4..]),
            Some(Request::Document(Box::new(call.clone())))
        );
        for end in 4..wire.len() {
            assert!(Request::decode(&wire[4..end]).is_none())
        }
        let mut extra = wire;
        extra.push(0);
        assert!(Request::decode(&extra[4..]).is_none())
    }
    for bad in [
        list.clone().open([0; 32], "../unexpected"),
        open.clone().save([0; 32], "\0".into()),
    ] {
        assert!(Request::decode(&Request::Document(Box::new(bad)).encode()[4..]).is_none())
    }
    let d = Document {
        path: "file".into(),
        text: "other".into(),
        revision: [0; 32],
        crlf: false,
        editable: true,
        created: 0,
    };
    let resp = protocol::encode(Ok(Answer::File(d)), &open);
    assert!(protocol::decode(&resp[4..], &save).is_none());
    assert!(protocol::decode(&resp[4..], &list).is_none());
    assert!(protocol::decode(&resp[4..], &open).is_some());
    let (client, mut host) = UnixStream::pair().unwrap();
    let receiver = std::thread::spawn(move || {
        // Lose the reply after the complete save reached the other side.
        assert!(matches!(
            Request::decode(&wire::receive(&mut host, REQUEST_LIMIT).unwrap()),
            Some(Request::Document(_))
        ));
    });
    assert_eq!(run(client, true, save), Err(Issue::Unknown));
    receiver.join().unwrap();
}
#[test]
fn a_saved_workspace_is_asked_for_its_files_by_its_id_and_an_id_of_an_older_host_is_not() {
    let by = Call::workspace("0123456789abcdef0123456789abcdef").unwrap();
    let open = by.clone().open([9; 32], "a b/ç");
    let act = by.clone().act([1; 32], Act::Folder { path: "src".into(), hidden: false });
    for call in [&by, &open, &open.clone().save([4; 32], "next".into()), &act] {
        let wire = Request::Document(Box::new(call.clone())).encode();
        assert_eq!(Request::decode(&wire[4..]), Some(Request::Document(Box::new(call.clone()))));
        for end in 4..wire.len() {
            assert!(Request::decode(&wire[4..end]).is_none())
        }
    }
    assert!(Call::workspace("orbit").is_none());
    // Terminal 0 with the key of a folder is no call: a host reads there
    // only what it knows by its id.
    assert!(Request::decode(&Request::Document(Box::new(Call::list(0, "/orbit"))).encode()[4..]).is_none());
}
#[test]
fn bridge_round_trip_uses_live_terminal_and_one_stream_per_request() {
    use crate::{
        layout::{Node, Sidebar},
        wire::{Facts, Reply},
    };
    let repo = Repo::new();
    repo.save("sample", "before");
    let exchange = |call| {
        let (left, mut right) = UnixStream::pair().unwrap();
        let folder = repo.0.to_str().unwrap().to_owned();
        let h = std::thread::spawn(move || {
            let bytes = wire::receive(&mut right, REQUEST_LIMIT).unwrap();
            let Some(Request::Document(call)) = Request::decode(&bytes) else {
                panic!()
            };
            let (core, mut host) = UnixStream::pair().unwrap();
            serve(core, right, *call);
            assert_eq!(
                Request::decode(&wire::receive(&mut host, 16).unwrap()),
                Some(Request::Sidebar)
            );
            let mut resp = Reply::Sidebar(Box::new(Sidebar {
                rows: vec![Node::Terminal(2)],
                ..Sidebar::default()
            }))
            .encode();
            resp.extend(
                Reply::Facts(Facts {
                    id: 2,
                    folder,
                    ..Facts::default()
                })
                .encode(),
            );
            wire::send(&mut host, &resp).unwrap();
        });
        let result = run(left, true, call);
        h.join().unwrap();
        result
    };
    let call = Call::list(2, repo.0.to_str().unwrap());
    assert_eq!(exchange(Call::list(2, "/unrelated")), Err(Issue::Changed));
    let Answer::List(c) = exchange(call.clone()).unwrap() else {
        panic!()
    };
    let open = call.open(c.project, "sample");
    let Answer::File(d) = exchange(open.clone()).unwrap() else {
        panic!()
    };
    let save = open.clone().save(d.revision, "x".repeat(MAX));
    let saved = exchange(save).unwrap();
    assert_eq!(exchange(open).unwrap(), saved);
}

fn act(repo: &Repo, act: Act) -> Result<Answer> {
    let c = catalog(&repo.0).unwrap();
    Call::list(1, repo.0.to_str().unwrap()).act(c.project, act).perform(&repo.0)
}
fn text(repo: &Repo, path: &str) -> String {
    fs::read_to_string(repo.0.join(path)).unwrap()
}
fn made(path: &str) -> Result<Answer> {
    Ok(Answer::Made(path.into()))
}
#[test]
fn renaming_moving_and_making_never_replace_what_is_there() {
    let repo = Repo::new();
    repo.save("a.txt", "A");
    repo.save("b.txt", "B");
    fs::create_dir(repo.0.join("src")).unwrap();
    repo.save("src/x.rs", "X");
    let mv = |from: &str, to: &str| act(&repo, Act::Move { from: from.into(), to: to.into() });
    // Onto a name that is there: both stay as they were.
    assert_eq!(mv("a.txt", "b.txt"), Err(Issue::Exists));
    assert_eq!(mv("a.txt", "src/x.rs"), Err(Issue::Exists));
    assert_eq!((text(&repo, "a.txt"), text(&repo, "b.txt"), text(&repo, "src/x.rs")), ("A".into(), "B".into(), "X".into()));
    // Into folders that are made on the way.
    assert_eq!(mv("a.txt", "docs/new/a.txt"), made("docs/new/a.txt"));
    assert_eq!(text(&repo, "docs/new/a.txt"), "A");
    // Another case is the same file's name on a Mac and another name on
    // Linux: on neither is anything lost.
    assert_eq!(mv("b.txt", "B.txt"), made("B.txt"));
    assert_eq!(text(&repo, "B.txt"), "B");
    assert_eq!(mv("src", "src/inner/src"), Err(Issue::Inside));
    assert_eq!(mv("gone.txt", "here.txt"), Err(Issue::Gone));
    let mk = |path: &str, folder| act(&repo, Act::Make { path: path.into(), folder });
    assert_eq!(mk("src/x.rs", false), Err(Issue::Exists));
    assert_eq!(mk("src", true), Err(Issue::Exists));
    assert_eq!(text(&repo, "src/x.rs"), "X");
    assert_eq!(mk("lib/deep/mod.rs", false), made("lib/deep/mod.rs"));
    assert_eq!(text(&repo, "lib/deep/mod.rs"), "");
    // Nothing goes through a link, out of the project.
    let outside = Repo::new();
    symlink(&outside.0, repo.0.join("link")).unwrap();
    assert_eq!(mv("B.txt", "link/B.txt"), Err(Issue::Unsupported));
    assert_eq!(mk("link/new.txt", false), Err(Issue::Unsupported));
    assert!(fs::read_dir(&outside.0).unwrap().all(|e| e.unwrap().file_name() == ".git"));
    assert_eq!(text(&repo, "B.txt"), "B");
    // A key of another project, or of the same before a checkout: nothing.
    let other = Call::list(1, repo.0.to_str().unwrap()).act([3; 32], Act::Move { from: "B.txt".into(), to: "C.txt".into() });
    assert_eq!(other.perform(&repo.0), Err(Issue::Changed));
    assert_eq!(text(&repo, "B.txt"), "B");
}
#[test]
fn a_duplicate_is_a_new_copy_and_what_is_trashed_comes_back_only_to_a_free_place() {
    let repo = Repo::new();
    fs::create_dir(repo.0.join("src")).unwrap();
    repo.save("src/run.sh", "echo");
    fs::set_permissions(repo.0.join("src/run.sh"), fs::Permissions::from_mode(0o755)).unwrap();
    repo.save("a.txt", "A");
    let dup = |path: &str| act(&repo, Act::Duplicate { path: path.into() });
    assert_eq!(dup("src"), made("src copy"));
    assert_eq!(dup("src"), made("src copy 2"));
    assert_eq!(dup("a.txt"), made("a copy.txt"));
    assert_eq!(text(&repo, "src copy 2/run.sh"), "echo");
    assert_eq!(fs::metadata(repo.0.join("src copy/run.sh")).unwrap().mode() & 0o777, 0o755);
    assert_eq!((text(&repo, "src/run.sh"), text(&repo, "a.txt")), ("echo".into(), "A".into()));
    let bin = Repo::new();
    manage::trash::PLACE.with(|p| *p.borrow_mut() = Some(bin.0.clone()));
    let Ok(Answer::Trashed(place)) = act(&repo, Act::Trash { path: "a.txt".into() }) else { panic!() };
    assert!(!repo.0.join("a.txt").exists());
    assert_eq!(fs::read_to_string(&place).unwrap(), "A");
    // Something new has the name since: it stays, and so does the old one.
    repo.save("a.txt", "new A");
    let back = |from: &str| act(&repo, Act::Restore { from: from.into(), to: "a.txt".into() });
    assert_eq!(back(&place), Err(Issue::Exists));
    assert_eq!((text(&repo, "a.txt"), fs::read_to_string(&place).unwrap()), ("new A".into(), "A".into()));
    fs::remove_file(repo.0.join("a.txt")).unwrap();
    assert_eq!(back(&place), made("a.txt"));
    assert_eq!(text(&repo, "a.txt"), "A");
    // Only what a trash holds is brought back.
    assert_eq!(back(repo.0.join("src/run.sh").to_str().unwrap()), Err(Issue::Access));
    assert_eq!(text(&repo, "src/run.sh"), "echo");
    assert_eq!(act(&repo, Act::Trash { path: "never.txt".into() }), Err(Issue::Gone));
}
#[test]
fn the_calls_of_0_29_cross_the_wire_whole_and_list_what_the_tree_shows() {
    let repo = Repo::new();
    repo.save(".gitignore", "target/\n*.log\n");
    fs::create_dir_all(repo.0.join("target/debug")).unwrap();
    fs::create_dir(repo.0.join("src")).unwrap();
    repo.save("src/main.rs", "fn main() {}");
    repo.save("target/debug/app", "binary");
    repo.save("run.log", "log");
    repo.save(".env", "KEY=1");
    fs::create_dir_all(repo.0.join("empty/inner")).unwrap();
    let Ok(Answer::List(plain)) = act(&repo, Act::List { hidden: false, known: None }) else { panic!() };
    assert_eq!(plain.paths, [".gitignore", "src/main.rs"]);
    let lazy = |c: &Catalog| c.lazy.iter().map(|l| (l.path.clone(), l.folder, l.ignored)).collect::<Vec<_>>();
    assert_eq!(lazy(&plain), [("empty".into(), true, false), ("run.log".into(), false, true), ("target".into(), true, true)]);
    let Ok(Answer::List(all)) = act(&repo, Act::List { hidden: true, known: None }) else { panic!() };
    assert_eq!(all.paths, [".env", ".gitignore", "src/main.rs"]);
    // Asked again with its stamp: nothing more while the tree would show
    // the same; a file made below the top folder, where Git does not look,
    // is listed.
    assert_eq!(act(&repo, Act::List { hidden: false, known: Some(plain.stamp) }), Ok(Answer::Unchanged));
    assert_ne!(all.stamp, plain.stamp);
    repo.save("src/new.rs", "");
    let Ok(Answer::List(added)) = act(&repo, Act::List { hidden: false, known: Some(plain.stamp) }) else { panic!() };
    assert!(added.stamp != plain.stamp && added.paths.iter().any(|p| p == "src/new.rs"), "{:?}", added.paths);
    let Ok(Answer::Entries(inside)) = act(&repo, Act::Folder { path: "target".into(), hidden: false }) else { panic!() };
    assert_eq!(inside, [("debug".into(), Kind::Folder)]);
    let Ok(Answer::Piece(piece)) = act(&repo, Act::Read { path: "target/debug/app".into(), from: 2, most: 3 }) else { panic!() };
    assert_eq!((piece.data.as_slice(), piece.info.size, piece.info.kind), (&b"nar"[..], 6, Kind::File));
    let call = Call::list(1, "/never-sent");
    let calls = [
        Act::List { hidden: true, known: None },
        Act::List { hidden: false, known: Some([4; 32]) },
        Act::Folder { path: "a b/ç".into(), hidden: false },
        Act::Save { path: "x".into(), revision: [7; 32], text: "y".into() },
        Act::Read { path: "x".into(), from: 9, most: 10 },
        Act::Move { from: "a".into(), to: "b/c".into() },
        Act::Restore { from: "/home/u/.local/share/Trash/files/a".into(), to: "a".into() },
        Act::Blame { path: "x".into(), line: 3, text: Some("t".into()) },
    ];
    for a in calls {
        let call = call.clone().act([1; 32], a);
        let wire = Request::Document(Box::new(call.clone())).encode();
        assert_eq!(Request::decode(&wire[4..]), Some(Request::Document(Box::new(call.clone()))));
        for end in 4..wire.len() {
            assert!(Request::decode(&wire[4..end]).is_none())
        }
    }
    for bad in [Act::Open { path: ".git/config".into() }, Act::Move { from: "a".into(), to: "../b".into() }, Act::Trash { path: "x/.GIT/HEAD".into() }] {
        assert!(Request::decode(&Request::Document(Box::new(call.clone().act([1; 32], bad))).encode()[4..]).is_none());
    }
    // An answer of before to a call of now is no answer.
    let list = call.clone().act([0; 32], Act::List { hidden: false, known: None });
    let old = protocol::encode(Ok(Answer::List(plain.clone())), &Call::list(1, "/x"));
    assert!(protocol::decode(&old[4..], &list).is_none());
    let new = protocol::encode(Ok(Answer::List(plain.clone())), &list);
    assert_eq!(protocol::decode(&new[4..], &list), Some(Ok(Answer::List(plain))));
    let asked = call.clone().act([0; 32], Act::List { hidden: false, known: Some([4; 32]) });
    let same = protocol::encode(Ok(Answer::Unchanged), &asked);
    assert_eq!(protocol::decode(&same[4..], &asked), Some(Ok(Answer::Unchanged)));
    assert!(protocol::decode(&same[4..], &list).is_none());
    let gone = protocol::encode(Err(Issue::Gone), &list);
    assert_eq!(protocol::decode(&gone[4..], &list), Some(Err(Issue::Gone)));
    assert!(protocol::decode(&gone[4..], &Call::list(1, "/x")).is_none());
}

#[test]
fn pieces_of_a_file_that_shrinks_or_goes_away_say_what_it_is_now() {
    let repo = Repo::new();
    repo.save("big.log", "a line of the log\n".repeat(1000));
    let read = |from: u64| act(&repo, Act::Read { path: "big.log".into(), from, most: 4096 });
    let Ok(Answer::Piece(first)) = read(0) else { panic!() };
    assert_eq!((first.data.len(), first.info.size), (4096, 18_000));
    let Ok(Answer::Lines(lines)) = act(&repo, Act::Lines { path: "big.log".into(), from: Mark { at: 0, line: 0, start: true } }) else { panic!() };
    assert_eq!((lines.count, lines.info.stamp), (1001, first.info.stamp));
    // Shorter now: a piece past its end is empty, and its stamp is new.
    repo.save("big.log", "short\n");
    let Ok(Answer::Piece(after)) = read(8192) else { panic!() };
    assert!(after.data.is_empty() && after.info.size == 6 && after.info.stamp != first.info.stamp);
    let Ok(Answer::Found(found)) = act(&repo, Act::Find { path: "big.log".into(), query: "SHORT".into(), from: 0, most: 10 }) else { panic!() };
    assert_eq!((found.hits, found.done), (vec![0], true));
    // Gone: every call says so, and nothing else.
    fs::remove_file(repo.0.join("big.log")).unwrap();
    assert_eq!(read(0), Err(Issue::Gone));
    assert_eq!(act(&repo, Act::Lines { path: "big.log".into(), from: Mark { at: 0, line: 0, start: true } }), Err(Issue::Gone));
    assert_eq!(act(&repo, Act::Find { path: "big.log".into(), query: "a".into(), from: 0, most: 10 }), Err(Issue::Gone));
}

#[test]
fn a_file_that_may_not_be_read_is_told_apart_from_one_that_is_not_text() {
    let repo = Repo::new();
    repo.save("closed.txt", "a\n");
    symlink("closed.txt", repo.0.join("link.txt")).unwrap();
    let open = |path: &str| act(&repo, Act::Open { path: path.into() });
    assert_eq!(open("link.txt"), Err(Issue::Unsupported));
    let closed = repo.0.join("closed.txt");
    fs::set_permissions(&closed, fs::Permissions::from_mode(0o000)).unwrap();
    if File::open(&closed).is_err() {
        assert_eq!(open("closed.txt"), Err(Issue::Access));
    }
}

mod labs_trash {
    use super::super::manage::bin::{Bin, bin};
    use std::path::PathBuf;

    fn folder() -> (PathBuf, impl Drop) {
        struct Gone(PathBuf);
        impl Drop for Gone {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        let path = std::env::temp_dir().join(format!("ms-bin-{}-{:?}", std::process::id(), std::thread::current().id()));
        std::fs::create_dir_all(&path).unwrap();
        (path.clone(), Gone(path))
    }
    fn me() -> u32 {
        crate::sys::uid()
    }

    #[test]
    fn a_release_build_without_control_never_reads_the_labs_trash() {
        let (lab, _gone) = folder();
        let set = || Some(lab.clone().into_os_string());
        assert_eq!(bin(set(), false, false, me()), Bin::Real);
        assert_eq!(bin(set(), true, false, me()), Bin::Lab(lab.clone()));
        assert_eq!(bin(set(), false, true, me()), Bin::Lab(lab.clone()));
    }

    #[test]
    fn a_labs_trash_that_is_not_its_own_folder_is_no_trash_at_all() {
        let (lab, _gone) = folder();
        std::fs::write(lab.join("a file"), "").unwrap();
        std::os::unix::fs::symlink(&lab, lab.join("a link")).unwrap();
        let wrong = [PathBuf::from("trash"), lab.join("not made"), lab.join("a file"), lab.join("a link"), PathBuf::new()];
        for place in wrong {
            assert_eq!(bin(Some(place.clone().into_os_string()), true, true, me()), Bin::None, "{place:?}");
        }
        // Another user's folder.
        assert_eq!(bin(Some(lab.clone().into_os_string()), true, true, me() + 1), Bin::None);
    }

    #[test]
    fn a_development_build_or_one_under_control_without_a_labs_trash_has_no_trash_at_all() {
        assert_eq!(bin(None, true, false, me()), Bin::None);
        assert_eq!(bin(None, true, true, me()), Bin::None);
        assert_eq!(bin(None, false, true, me()), Bin::None);
        // A release build, as the person runs it: their own Trash.
        assert_eq!(bin(None, false, false, me()), Bin::Real);
    }
}
