use super::*;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

pub(crate) struct Repo(pub(crate) PathBuf);
impl Repo {
    pub(crate) fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!(
            "ms-review-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        let repo = Self(path.canonicalize().unwrap());
        repo.git(&["init", "-q", "--initial-branch=topic"]);
        repo.git(&["config", "user.name", "Test"]);
        repo.git(&["config", "user.email", "test@example.invalid"]);
        repo.git(&["config", "commit.gpgsign", "false"]);
        repo
    }
    pub(crate) fn git(&self, args: &[&str]) -> String {
        let out = Command::new(crate::review::ship::which::git())
            .current_dir(&self.0)
            .args(args)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{args:?} {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).unwrap()
    }
    pub(crate) fn save(&self, name: &str, text: impl AsRef<[u8]>) {
        fs::write(self.0.join(name), text).unwrap()
    }
    fn open(&self) -> List {
        list(&self.0).unwrap()
    }
    pub(super) fn patch(&self, path: &str, staged: bool) -> Patch {
        let file = self
            .open()
            .files
            .into_iter()
            .find(|f| f.path == path && f.staged == staged)
            .unwrap();
        patch(&self.0, &file).unwrap()
    }
}
impl Drop for Repo {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn a_command_that_takes_too_long_cleans_up_and_one_that_will_not_stop_is_ended() {
    let repo = Repo::new();
    let run = |script: &str| {
        let mut cmd = Command::new("/bin/sh");
        cmd.current_dir(&repo.0).args(["-c", script]);
        let started = Instant::now();
        assert_eq!(capture(&mut cmd, None, Duration::from_millis(300), 100, false, FAILED), Err(BUSY));
        // It writes nothing and never ends: it is waited for to its limit,
        // and no longer than the time its end takes.
        assert!(started.elapsed() >= Duration::from_millis(300) && started.elapsed() < Duration::from_secs(30));
    };
    run("trap 'rm lock; exit 1' TERM; echo > lock; while :; do sleep 0.05; done");
    assert!(!repo.0.join("lock").exists());
    run("trap '' TERM; echo $$ > stubborn; while :; do sleep 0.05; done");
    let pid = fs::read_to_string(repo.0.join("stubborn")).unwrap().trim().parse().unwrap();
    // What it had started is ended with it, and collected by the system.
    let until = crate::patience::patience();
    while sys::signal_group(pid, 0).is_ok() {
        assert!(Instant::now() < until, "something of the group still runs");
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn output_larger_than_its_cap_is_refused_and_what_writes_it_is_ended() {
    let repo = Repo::new();
    let mut cmd = Command::new("/bin/sh");
    cmd.current_dir(&repo.0).args(["-c", "echo $$ > writer; while :; do printf '%01000d' 0; done"]);
    let started = Instant::now();
    assert_eq!(capture(&mut cmd, None, crate::patience::PATIENCE, 100_000, false, FAILED), Err(LARGE));
    assert!(started.elapsed() < Duration::from_secs(30));
    let pid = fs::read_to_string(repo.0.join("writer")).unwrap().trim().parse().unwrap();
    let until = crate::patience::patience();
    while sys::signal_group(pid, 0).is_ok() {
        assert!(Instant::now() < until, "the writer still runs");
        std::thread::sleep(Duration::from_millis(10));
    }
    // Exactly as much as the cap is whole.
    let mut cmd = Command::new("/bin/sh");
    cmd.current_dir(&repo.0).args(["-c", "head -c 100000 /dev/zero"]);
    assert_eq!(capture(&mut cmd, None, Duration::from_secs(20), 100_000, false, FAILED).map(|out| out.len()), Ok(100_000));
}

/// Not a test: times Git's own output against the same through `capture`,
/// in a repository of 100,000 files. Run it by name with `--ignored`.
#[test]
#[ignore]
fn measure_capture_on_a_large_repository() {
    let repo = Repo::new();
    let names: Vec<String> = (0..100_000).map(|n| format!("src/part-{:03}/a-component-of-the-product-{n:06}.rs", n / 1000)).collect();
    for part in 0..100 {
        fs::create_dir_all(repo.0.join(format!("src/part-{part:03}"))).unwrap();
    }
    let write = |words: &str| {
        for (n, name) in names.iter().enumerate() {
            fs::write(repo.0.join(name), format!("{n}\n{words}")).unwrap();
        }
    };
    write("");
    repo.git(&["add", "-A"]);
    repo.git(&["commit", "-qm", "base"]);
    repo.git(&["branch", "base"]);
    write("changed\n");
    repo.git(&["commit", "-qam", "changed"]);
    write("changed again\n");
    let runs: [(&str, &[&str]); 3] = [
        ("status", STATUS),
        ("diff against the base", &["diff", "--numstat", "-z", "--no-ext-diff", "--no-textconv", "--find-renames", "--ignore-submodules=all", "base", "--"]),
        ("listing", &["ls-files", "-z", "--cached", "--others", "--exclude-standard", "--deduplicate"]),
    ];
    for (name, args) in runs {
        let _ = git_command(&repo.0).unwrap().args(args).output();
        let (mut alone, mut ours, mut size) = (Vec::new(), Vec::new(), 0);
        for _ in 0..5 {
            let started = Instant::now();
            let direct = git_command(&repo.0).unwrap().args(args).output().unwrap();
            alone.push(started.elapsed());
            let started = Instant::now();
            let got = capture(git_command(&repo.0).unwrap().args(args), None, Duration::from_secs(120), 256 << 20, false, FAILED).unwrap();
            ours.push(started.elapsed());
            assert!(got == direct.stdout);
            size = got.len();
        }
        alone.sort();
        ours.sort();
        println!("MEASURE {name}: {size} bytes; Git alone {:?}, through capture {:?} (medians of 5)", alone[2], ours[2]);
    }
}

#[test]
fn review_distinguishes_index_from_unstaged_and_checks_the_actual_content_again() {
    let repo = Repo::new();
    repo.save("one", "original\n");
    repo.git(&["add", "one"]);
    repo.git(&["commit", "-qm", "start"]);
    repo.save("one", "prepared\n");
    repo.git(&["add", "one"]);
    repo.save("one", "later\n");
    let list = repo.open();
    assert_eq!(list.files.len(), 2);
    assert_eq!(list.branch, "topic");
    let index = repo.patch("one", true);
    let work = repo.patch("one", false);
    assert!(index.text.contains("+prepared") && !index.text.contains("+later"));
    assert!(work.text.contains("-prepared\n+later"));
    repo.save("one", "edited while reviewing\n");
    assert_eq!(apply(&repo.0, &work.file, work.digest), Err(STALE));
    assert_eq!(repo.git(&["show", ":one"]), "prepared\n");
    apply(&repo.0, &index.file, index.digest).unwrap();
    assert_eq!(repo.git(&["show", ":one"]), "original\n");
    assert_eq!(repo.git(&["diff", "--cached"]), "");
    let current = repo.patch("one", false);
    apply(&repo.0, &current.file, current.digest).unwrap();
    assert_eq!(repo.git(&["show", ":one"]), "edited while reviewing\n");
    assert!(apply(&repo.0, &current.file, current.digest).is_err());
}

#[test]
fn review_unborn_branch_and_literal_paths_touch_just_one_file() {
    let repo = Repo::new();
    repo.save("other", "other");
    for name in ["-A", ":(glob)*", "ü file.txt", "a\nb", "[other]"] {
        repo.save(name, "dün\n\nbugün");
        let p = repo.patch(name, false);
        assert!(p.text.contains("+dün\n+\n+bugün"));
        apply(&repo.0, &p.file, p.digest).unwrap();
        assert_eq!(
            repo.git(&["diff", "--cached", "--name-only", "-z"]),
            format!("{name}\0")
        );
        let p = repo.patch(name, true);
        apply(&repo.0, &p.file, p.digest).unwrap();
        assert!(repo.git(&["diff", "--cached"]).is_empty());
    }
}

#[test]
fn review_rename_undo_keeps_the_file_and_separate_edits_intact() {
    let repo = Repo::new();
    repo.save("a", "contents\n");
    repo.git(&["add", "a"]);
    repo.git(&["commit", "-qm", "start"]);
    repo.git(&["mv", "a", "b"]);
    repo.save("b", "newer\n");
    let moved = repo.patch("b", true);
    assert_eq!(moved.file.from.as_deref(), Some("a"));
    let edited = repo.patch("b", false);
    assert_eq!(edited.file.from, None);
    assert!(!edited.text.contains("rename from "));
    apply(&repo.0, &moved.file, moved.digest).unwrap();
    assert_eq!(repo.git(&["show", ":a"]), "contents\n");
    assert_eq!(fs::read_to_string(repo.0.join("b")).unwrap(), "newer\n");
    assert!(!repo.0.join("a").exists());
}

#[test]
fn review_does_not_read_through_links_or_apply_a_binary_as_text() {
    let repo = Repo::new();
    repo.save("bin", [2, 0, 1, 3]);
    std::os::unix::fs::symlink("../elsewhere", repo.0.join("link")).unwrap();
    let l = repo.open();
    let link = l.files.iter().find(|f| f.path == "link").unwrap();
    assert!(patch(&repo.0, link).is_err());
    assert!(patch(&repo.0, l.files.iter().find(|f| f.path == "bin").unwrap()).is_err());
    for name in ["/tmp", "../parent", "a/../b", ".", "", "a//b", "a/\0b"] {
        assert!(!valid_path(name), "{name:?}");
    }
}

#[test]
fn review_a_different_checkout_with_the_same_text_is_not_the_one_reviewed() {
    let first = Repo::new();
    let second = Repo::new();
    first.save("same", "identical");
    second.save("same", "identical");
    let p = first.patch("same", false);
    assert_eq!(apply(&second.0, &p.file, p.digest), Err(STALE));
    assert_eq!(second.git(&["diff", "--cached"]), "");
}

#[test]
fn review_over_a_bridge_resolves_the_terminal_and_quits_after_one_request() {
    use crate::{
        layout::{Node, Sidebar},
        wire::{self, Facts, Reply, Request},
    };
    use std::os::unix::net::UnixStream;
    let repo = Repo::new();
    repo.save("private review.txt", "one\n");
    let run_on_host = |call: Call| {
        let mine = call.clone();
        let folder = repo.0.to_str().unwrap().to_owned();
        let (left, mut right) = UnixStream::pair().unwrap();
        let exchange = std::thread::spawn(move || {
            let frame = wire::receive(&mut right, 128).unwrap();
            assert!(!String::from_utf8_lossy(&frame).contains("private review"));
            assert_eq!(Request::decode(&frame), Some(Request::Review(call.clone())));
            let (core, mut host) = UnixStream::pair().unwrap();
            serve(core, right, call);
            assert_eq!(
                Request::decode(&wire::receive(&mut host, 32).unwrap()),
                Some(Request::Sidebar)
            );
            let side = Sidebar {
                rows: vec![Node::Terminal(3), Node::Terminal(5)],
                ..Sidebar::default()
            };
            let mut reply = Reply::Sidebar(Box::new(side)).encode();
            reply.extend(
                Reply::Facts(Facts {
                    id: 3,
                    folder: "/other".to_owned(),
                    ..Facts::default()
                })
                .encode(),
            );
            reply.extend(
                Reply::Facts(Facts {
                    id: 5,
                    folder,
                    ..Facts::default()
                })
                .encode(),
            );
            wire::send(&mut host, &reply).unwrap();
        });
        let answer = run(left, true, mine);
        exchange.join().unwrap();
        answer
    };
    let main = Call::list(5, repo.0.to_str().unwrap());
    assert!(run_on_host(Call::list(3, repo.0.to_str().unwrap())).is_err());
    let Answer::Files(list) = run_on_host(main.clone()).unwrap() else {
        panic!()
    };
    let file = main.clone().select(&list, &list.files[0]);
    let Answer::Preview(p) = run_on_host(file.clone()).unwrap() else {
        panic!()
    };
    assert!(p.text.contains("+one"));
    assert_eq!(repo.git(&["diff", "--cached"]), "");
    assert_eq!(run_on_host(file.clone().confirm(p.digest)), Ok(Answer::Updated));
    assert_eq!(repo.git(&["show", ":private review.txt"]), "one\n");
    repo.git(&["commit", "-qm", "Review the contract"]);
    repo.git(&["branch", "main"]);
    repo.save("private review.txt", "two\n");
    repo.git(&["commit", "-qam", "New feature"]);
    let Answer::Catalog(menu) = run_on_host(main.clone().catalog()).unwrap() else {
        panic!()
    };
    assert_eq!(menu.commits.len(), 2);
    assert_eq!(menu.branches.len(), 1);
    assert_eq!(menu.branches[0].name, "main");
    for (rev, expected) in [
        (&menu.commits[0], "+two"),
        (&menu.commits[1], "+one"),
        (&menu.branches[0], "+two"),
    ] {
        let compare = main.clone().compare(rev.key);
        let Answer::Files(list) = run_on_host(compare.clone()).unwrap() else {
            panic!()
        };
        let request = compare.select(&list, &list.files[0]);
        let Answer::Preview(p) = run_on_host(request.clone()).unwrap() else {
            panic!()
        };
        assert!(p.text.contains(expected));
        let invalid = Request::Review(request.confirm(p.digest)).encode();
        assert!(Request::decode(&invalid[4..]).is_none());
    }
    assert!(repo.git(&["status", "--porcelain"]).is_empty());
}

#[test]
fn a_workspace_is_reviewed_as_one_change_for_each_path_whatever_is_staged() {
    let repo = Repo::new();
    let root = repo.0.to_str().unwrap();
    repo.save("part", "1\n2\n3\n4\n");
    repo.save("gone", "5\n6\n7\n8\n");
    repo.save("moved", "9\n10\n11\n12\n");
    repo.git(&["add", "."]);
    repo.git(&["commit", "-qm", "start"]);
    repo.save("part", "staged\n2\n3\n4\n");
    repo.git(&["add", "part"]);
    repo.save("part", "staged\n2\n3\nloose\n");
    repo.git(&["mv", "moved", "to"]);
    fs::remove_file(repo.0.join("gone")).unwrap();
    repo.save("new", "new\n");
    repo.save("picture", [1, 0, 2]);
    let here = Call::workspace("00112233445566778899aabbccddeeff").unwrap();
    let perform = |call: Call| transport::perform(&repo.0, call);
    let Ok(Answer::Files(list)) = perform(here.clone()) else { panic!() };
    let names: Vec<_> = list.files.iter().map(|f| (f.path.as_str(), f.status)).collect();
    assert_eq!(names, [("gone", 'D'), ("new", '?'), ("part", 'M'), ("picture", '?'), ("to", 'R')]);
    let patch = |name: &str| perform(here.clone().select(&list, list.files.iter().find(|f| f.path == name).unwrap()));
    let text = |name: &str| match patch(name) { Ok(Answer::Preview(patch)) => patch.text, other => panic!("{other:?}") };
    assert!(text("part").contains("+staged\n") && text("part").contains("+loose\n"));
    assert!(text("gone").contains("-8\n") && text("new").contains("+new\n"));
    assert!(text("to").contains("rename from moved"));
    assert_eq!(patch("picture"), Err(changed::BINARY));
    // It never stages. Since 0.31 it is asked for what it can be
    // compared with.
    let file = here.clone().select(&list, &list.files[0]).confirm([0; 32]);
    let sent = |call: Call| crate::wire::Request::decode(&crate::wire::Request::Review(call).encode()[4..]);
    assert_eq!(sent(file), None);
    assert_eq!(sent(here.clone().bases()), Some(crate::wire::Request::Review(here.clone().bases())));
    assert_eq!(sent(here.clone()), Some(crate::wire::Request::Review(here.clone())));
    assert_eq!(repo.git(&["diff", "--cached", "--name-only"]), "part\nto\n");
    // A commit of its branch, and the whole of it.
    repo.git(&["branch", "main"]);
    repo.git(&["commit", "-qam", "Mine"]);
    let own = history::own(root, repo.git(&["rev-parse", "HEAD"]).trim(), "main").unwrap().unwrap();
    assert_eq!((own.commits.len(), own.more, own.added, own.removed), (1, false, 2, 6));
    for key in [own.commits[0].key, own.key] {
        let Ok(Answer::Files(list)) = perform(here.clone().compare(key)) else { panic!() };
        assert_eq!(list.files.iter().map(|f| f.path.as_str()).collect::<Vec<_>>(), ["gone", "part", "to"]);
    }
}

#[test]
fn history_resolves_a_merge_base_and_never_mixes_in_worktree_or_index_edits() {
    let repo = Repo::new();
    let root = repo.0.to_str().unwrap();
    assert_eq!(history::catalog(root), Err(history::NO_HISTORY));
    repo.save("one", "base\n");
    repo.git(&["add", "."]);
    repo.git(&["commit", "-qm", "start"]);
    repo.git(&["checkout", "-qb", "main"]);
    repo.save("independent", "only on main");
    repo.git(&["add", "."]);
    repo.git(&["commit", "-qm", "progress"]);
    repo.git(&["checkout", "-q", "topic"]);
    repo.git(&["mv", "one", "İş alanı"]);
    repo.git(&["commit", "-qm", "Rename"]);
    repo.save("İş alanı", "staged");
    repo.git(&["add", "."]);
    repo.save("İş alanı", "edited");
    let catalog = history::catalog(root).unwrap();
    let key = catalog.branches[0].key;
    let branch = history::Comparison::resolve(root, key).unwrap();
    assert_eq!(branch.list.files.len(), 1);
    let path = &branch.list.files[0];
    assert_eq!(path.from.as_deref(), Some("one"));
    assert_eq!(path.path, "İş alanı");
    let p = branch.preview(path, 0).unwrap();
    assert!(p.text.contains("rename from one"));
    assert!(!p.text.contains("edited") && !p.text.contains("staged"));
    assert_eq!(repo.git(&["show", ":İş alanı"]), "staged");
    repo.git(&["branch", "-f", "main", "HEAD"]);
    assert!(matches!(
        history::Comparison::resolve(root, key),
        Err(history::MISSING)
    ));
    assert!(history::Comparison::resolve(root, [0; 32]).is_err());
    assert_eq!(
        fs::read_to_string(repo.0.join("İş alanı")).unwrap(),
        "edited"
    );
}

#[test]
fn review_an_unknown_bridge_never_receives_a_second_request_on_lost_acknowledgement() {
    use std::os::unix::net::UnixStream;
    let (left, mut right) = UnixStream::pair().unwrap();
    let repo = Repo::new();
    repo.save("one", "one");
    let list = repo.open();
    let call = Call::list(7, "/private")
        .select(&list, &list.files[0])
        .confirm([3; 32]);
    let reader = std::thread::spawn(move || {
        let r = crate::wire::receive(&mut right, 128).unwrap();
        assert_eq!(r.first(), Some(&45));
        right.shutdown(std::net::Shutdown::Write).unwrap();
        assert_eq!(right.read(&mut [0; 1]).unwrap(), 0);
    });
    assert!(run(left, true, call).unwrap_err().contains("not confirmed"));
    reader.join().unwrap();
}

#[test]
fn a_turns_own_changes_come_between_its_two_trees_and_the_call_travels_whole() {
    let repo = Repo::new();
    repo.save("kept", "1\n");
    repo.save("edited", "a\n");
    repo.git(&["add", "."]);
    repo.git(&["commit", "-qm", "start"]);
    let before = repo.git(&["write-tree"]).trim().to_owned();
    repo.save("edited", "b\n");
    repo.save("new", "n\n");
    repo.git(&["add", "."]);
    let after = repo.git(&["write-tree"]).trim().to_owned();
    repo.git(&["reset", "-q"]);
    let trees = Trees::of(&before, &after).unwrap();
    for call in [Call::workspace("00112233445566778899aabbccddeeff").unwrap().turn(trees), Call::list(4, "/w").turn(trees)] {
        let Ok(Answer::Files(list)) = transport::perform(&repo.0, call.clone()) else { panic!() };
        let names: Vec<_> = list.files.iter().map(|f| (f.path.as_str(), f.status)).collect();
        assert_eq!(names, [("edited", 'M'), ("new", 'A')]);
        let Ok(Answer::Preview(patch)) = transport::perform(&repo.0, call.clone().select(&list, &list.files[0])) else { panic!() };
        assert!(patch.text.contains("+b\n"));
        // It goes over the wire as it is; with a confirmation it is refused.
        let sent = |call: Call| crate::wire::Request::decode(&crate::wire::Request::Review(call).encode()[4..]);
        assert_eq!(sent(call.clone()), Some(crate::wire::Request::Review(call.clone())));
        assert_eq!(sent(call.clone().select(&list, &list.files[0])), Some(crate::wire::Request::Review(call.clone().select(&list, &list.files[0]))));
        assert_eq!(sent(call.clone().select(&list, &list.files[0]).confirm([0; 32])), None);
        // Shaped as the window shapes a diff (git's, after the id), it
        // keeps both the shape and the turn.
        let shaped = call.shaped(crate::review::HIDE_SPACE | crate::review::WHOLE).select(&list, &list.files[0]);
        assert_eq!(sent(shaped.clone()), Some(crate::wire::Request::Review(shaped.clone())));
        assert!(matches!(transport::perform(&repo.0, shaped), Ok(Answer::Preview(patch)) if patch.text.contains("+b")));
    }
    // A tree that is gone is said to be.
    let gone = Trees::of(&"1".repeat(40), &after).unwrap();
    assert_eq!(transport::perform(&repo.0, Call::list(4, "/w").turn(gone)).err(), Some(history::MISSING));
}

/// A saved workspace's file is asked for its picture: that goes over the
/// wire as it was made, and its answer is read back as sent. So is a Terminal's
/// (0.54), which has no conflict to settle block by block.
#[test]
fn the_asks_of_a_chosen_file_go_over_the_wire_whole() {
    use crate::review::transport::Ask;
    let repo = Repo::new();
    repo.save("a", "one\n");
    let here = Call::workspace("00112233445566778899aabbccddeeff").unwrap();
    let Ok(Answer::Files(list)) = transport::perform(&repo.0, here.clone()) else { panic!() };
    let chosen = here.select(&list, &list.files[0]);
    let sent = |call: Call| crate::wire::Request::decode(&crate::wire::Request::Review(call).encode()[4..]);
    for ask in [Ask::Picture { after: false }, Ask::Picture { after: true }, Ask::Blocks] {
        let call = chosen.clone().asking(ask);
        assert_eq!(sent(call.clone()), Some(crate::wire::Request::Review(call)));
    }
    // A commit's file has no conflict.
    let commit = Call::workspace("00112233445566778899aabbccddeeff").unwrap().compare([1; 32]).select(&list, &list.files[0]);
    assert_eq!(sent(commit.asking(Ask::Blocks)), None);
    let terminal = || Call::list(4, "/w").select(&list, &list.files[0]);
    assert_eq!(sent(terminal().asking(Ask::Blocks)), None);
    let picture = terminal().asking(Ask::Picture { after: true });
    assert_eq!(sent(picture.clone()), Some(crate::wire::Request::Review(picture)));
    assert_eq!(sent(terminal().confirm([7; 32])), Some(crate::wire::Request::Review(terminal().confirm([7; 32]))));
    // Its answer comes back as it was sent.
    let picture = || Answer::Picture(vec![0x89, b'P', b'N', b'G']);
    assert_eq!(transport::decode(&transport::encode(Ok(picture()))[4..], &chosen.clone().asking(Ask::Picture { after: true })), Some(Ok(picture())));
    // A patch is no picture.
    assert_eq!(transport::decode(&transport::encode(Ok(Answer::Picture(vec![1])))[4..], &chosen), None);
}

/// A picture that was changed or deleted is told as it was and as it is, in a Terminal's
/// folder as in a saved workspace's (0.54), and nothing where that side has none.
#[test]
fn a_changed_picture_is_told_on_both_sides_also_in_a_terminals_folder() {
    use crate::review::transport::Ask;
    let repo = Repo::new();
    for (name, bytes) in [("changed.png", "one"), ("gone.webp", "two")] {
        repo.save(name, bytes);
    }
    repo.git(&["add", "."]);
    repo.git(&["commit", "-qm", "start"]);
    repo.save("changed.png", "three");
    repo.save("new.png", "four");
    std::fs::remove_file(repo.0.join("gone.webp")).unwrap();
    for call in [Call::list(4, "/w"), Call::workspace("00112233445566778899aabbccddeeff").unwrap()] {
        let Ok(Answer::Files(list)) = transport::perform(&repo.0, call.clone()) else { panic!() };
        let side = |name: &str, after: bool| {
            let file = list.files.iter().find(|file| file.path == name).unwrap();
            match transport::perform(&repo.0, call.clone().select(&list, file).asking(Ask::Picture { after })) {
                Ok(Answer::Picture(bytes)) => String::from_utf8(bytes).unwrap(),
                other => panic!("{name}, {after}: {other:?}"),
            }
        };
        assert_eq!([side("changed.png", false), side("changed.png", true)], ["one", "three"]);
        assert_eq!([side("gone.webp", false), side("gone.webp", true)], ["two", ""]);
        assert_eq!([side("new.png", false), side("new.png", true)], ["", "four"]);
    }
}

/// A window that settles a conflict block by block asks a file in conflict
/// for its text, and writes it. A computer that does not is asked in vain:
/// it says so with a sentence that window has, which then offers each side
/// whole, and the file stays as it is.
#[test]
fn a_window_that_settles_by_blocks_is_refused_in_words_it_has_and_nothing_is_written() {
    use crate::wire::{Request, Writer};
    let repo = Repo::new();
    repo.save("a", "one\n");
    repo.git(&["add", "."]);
    repo.git(&["commit", "-qm", "start"]);
    repo.git(&["checkout", "-qb", "other"]);
    repo.save("a", "other\n");
    repo.git(&["commit", "-qam", "other"]);
    repo.git(&["checkout", "-q", "topic"]);
    repo.save("a", "topic\n");
    repo.git(&["commit", "-qam", "topic"]);
    let merge = Command::new(crate::review::ship::which::git()).current_dir(&repo.0).args(["merge", "-q", "other"]).env("GIT_CONFIG_GLOBAL", "/dev/null").output().unwrap();
    assert!(!merge.status.success());
    let torn = std::fs::read_to_string(repo.0.join("a")).unwrap();
    let here = Call::workspace("00112233445566778899aabbccddeeff").unwrap();
    let Ok(Answer::Files(list)) = transport::perform(&repo.0, here.clone()) else { panic!() };
    assert_eq!(list.files[0].status, 'U');
    // What that window sends, byte for byte, after the chosen file.
    let asked = |after: &dyn Fn(&mut Writer)| {
        let mut w = Writer::default();
        here.clone().select(&list, &list.files[0]).write(w.tag(Request::REVIEW_TAG));
        after(&mut w);
        Request::decode(&w.finish()[4..])
    };
    let reads: &dyn Fn(&mut Writer) = &|w| {
        w.bytes(b"T");
    };
    let writes: &dyn Fn(&mut Writer) = &|w| {
        w.bytes(b"W").bytes(&[7; 32]).str("one side\n");
    };
    for after in [reads, writes] {
        let Some(Request::Review(call)) = asked(after) else { panic!("not understood") };
        let said = transport::perform(&repo.0, call.clone());
        assert_eq!(said.as_ref().map(|_| ()).map_err(|reason| in_words(reason)), Err("This file has a merge conflict."));
        assert!(matches!(transport::decode(&transport::encode(said)[4..], &call), Some(Err(_))));
        assert_eq!(std::fs::read_to_string(repo.0.join("a")).unwrap(), torn);
    }
}

/// A file the other side of a merge deleted is in the folder as the last
/// commit has it: its diff is empty, and it is said to be in conflict, not
/// to change faster than it can be read.
#[test]
fn a_file_in_conflict_with_nothing_to_show_says_that_it_is_in_conflict() {
    let repo = Repo::new();
    repo.save("a", "one\n");
    repo.git(&["add", "."]);
    repo.git(&["commit", "-qm", "start"]);
    repo.git(&["checkout", "-qb", "other"]);
    repo.git(&["rm", "-q", "a"]);
    repo.git(&["commit", "-qm", "other"]);
    repo.git(&["checkout", "-q", "topic"]);
    repo.save("a", "topic\n");
    repo.git(&["commit", "-qam", "topic"]);
    let merge = Command::new(crate::review::ship::which::git()).current_dir(&repo.0).args(["merge", "-q", "other"]).env("GIT_CONFIG_GLOBAL", "/dev/null").output().unwrap();
    assert!(!merge.status.success());
    let here = Call::workspace("00112233445566778899aabbccddeeff").unwrap();
    for shape in [0, HIDE_SPACE] {
        let Ok(Answer::Files(list)) = transport::perform(&repo.0, here.clone().shaped(shape)) else { panic!() };
        assert_eq!((list.files[0].path.as_str(), list.files[0].status), ("a", 'U'));
        let said = transport::perform(&repo.0, here.clone().shaped(shape).select(&list, &list.files[0]));
        assert_eq!(said.map(|_| ()).map_err(in_words), Err("This file has a merge conflict."));
    }
}
