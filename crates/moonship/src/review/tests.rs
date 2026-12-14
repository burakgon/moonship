use super::*;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

struct Repo(PathBuf);
impl Repo {
    fn new() -> Self {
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
    fn git(&self, args: &[&str]) -> String {
        let out = Command::new("/usr/bin/git")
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
    fn save(&self, name: &str, text: impl AsRef<[u8]>) {
        fs::write(self.0.join(name), text).unwrap()
    }
    fn open(&self) -> List {
        list(&self.0).unwrap()
    }
    fn patch(&self, path: &str, staged: bool) -> Patch {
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
        let folder = repo.0.to_str().unwrap().to_owned();
        let (left, mut right) = UnixStream::pair().unwrap();
        let exchange = std::thread::spawn(move || {
            let frame = wire::receive(&mut right, 128).unwrap();
            assert!(!String::from_utf8_lossy(&frame).contains("private review"));
            assert_eq!(Request::decode(&frame), Some(Request::Review(call)));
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
            let mut reply = Reply::Sidebar(side).encode();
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
        let answer = run(left, true, call);
        exchange.join().unwrap();
        answer
    };
    let main = Call::list(5, repo.0.to_str().unwrap());
    assert!(run_on_host(Call::list(3, repo.0.to_str().unwrap())).is_err());
    let Answer::Files(list) = run_on_host(main).unwrap() else {
        panic!()
    };
    let file = main.select(&list, &list.files[0]);
    let Answer::Preview(p) = run_on_host(file).unwrap() else {
        panic!()
    };
    assert!(p.text.contains("+one"));
    assert_eq!(repo.git(&["diff", "--cached"]), "");
    assert_eq!(run_on_host(file.confirm(p.digest)), Ok(Answer::Updated));
    assert_eq!(repo.git(&["show", ":private review.txt"]), "one\n");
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
