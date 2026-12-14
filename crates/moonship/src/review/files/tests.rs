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
        old.save(&repo.0, dir.project, doc.revision, "gamma"),
        Err(Issue::Conflict)
    );
    assert_eq!(save.perform(&repo.0), Err(Issue::Conflict));
    repo.save(p, "someone else");
    assert_eq!(save.perform(&repo.0), Err(Issue::Conflict));
    assert_eq!(fs::read_to_string(repo.0.join(p)).unwrap(), "someone else");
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
    };
    let resp = protocol::encode(Ok(Answer::File(d)));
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
            let mut resp = Reply::Sidebar(Sidebar {
                rows: vec![Node::Terminal(2)],
                ..Sidebar::default()
            })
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
