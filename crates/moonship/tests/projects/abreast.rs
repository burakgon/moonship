//! Several workspaces for one task, through the real CLI, Core and Git: who
//! else was given it, what each changed, where all of them begin, and what
//! comes of the others once a person kept one.
use super::cleanup::item;
use super::deletion::says;
use super::repositories::{add, id_of};
use super::start::remote;
use super::together::Two;
use super::who::{gone_from_its_terminal, moonship};
use super::worktrees::{filled, head, place, why_not};
use super::*;
use std::fs;

/// What a window calls one task by.
const KEY: &str = "k3yOfOneTask";
const THREE: [&str; 3] = ["Login fix · Claude", "Login fix · Codex", "Login fix · Pi"];
const MARK: &str = r#","abreast":"k3yOfOneTask""#;

/// A project with three workspaces for one task, and one for another.
struct Three {
    host: Host,
    repo: PathBuf,
    main: String,
}

impl Three {
    fn new() -> Self {
        let host = Host::new();
        let repo = filled(&host, "Orbit", "main");
        let main = add(&host, &repo);
        for name in THREE {
            host.ok(&["projects", "create", &main, name, "--with", KEY]);
        }
        host.ok(&["projects", "create", &main, "Search"]);
        Self { host, repo, main }
    }

    /// The row of `name` as the list has it.
    fn row(&self, name: &str) -> String {
        item(&self.host.ok(&["projects", "list"]), name).to_owned()
    }

    fn id(&self, name: &str) -> String {
        field(&self.row(name), "id").to_owned()
    }

    fn folder(&self, name: &str) -> PathBuf {
        PathBuf::from(field(&self.row(name), "folder"))
    }

    fn abreast(&self, name: &str, choice: &[&str]) -> String {
        self.host.ok(&[&["projects", "abreast", &self.id(name)], choice].concat())
    }

    /// Those of the three the list marks as such.
    fn marked(&self) -> Vec<&'static str> {
        THREE.into_iter().filter(|name| self.row(name).contains(MARK)).collect()
    }

    /// Why Clean Up proposes each of the four, in their order.
    fn proposed(&self) -> [String; 4] {
        let said = self.host.ok(&["projects", "cleanup", self.repo.to_str().unwrap()]);
        [THREE[0], THREE[1], THREE[2], "Search"].map(|name| field(item(&said, name), "why").to_owned())
    }
}

#[test]
fn those_made_for_one_task_are_told_as_such_and_no_others() {
    let three = Three::new();
    let list = three.host.ok(&["projects", "list"]);
    assert!(list.contains(r#","abreast":1"#), "a window asks for no more than its computer can: {list}");
    assert_eq!(three.marked(), THREE);
    assert_eq!(list.matches(MARK).count(), 3, "{list}");
    // Each on a branch of its own, by its name.
    assert_eq!(THREE.map(|name| field(&three.row(name), "branch").to_owned()), ["ms/login-fix-claude", "ms/login-fix-codex", "ms/login-fix-pi"]);
    three.host.ok(&["shutdown"]);
    assert_eq!(three.marked(), THREE, "also once Moonship starts again");
    // What names no task makes nothing.
    for key in ["short", "with blanks", "slash/slash"] {
        assert!(why_not(&three.host, &["projects", "create", &three.main, "Fourth", "--with", key]).starts_with("Use projects create "), "{key}");
    }
    assert!(!place(&three.host, &three.main, "fourth").exists());
}

#[test]
fn what_each_changed_is_counted_since_its_branch_began() {
    let three = Three::new();
    let (claude, pi) = (three.folder(THREE[0]), three.folder(THREE[2]));
    // One line became two in a commit; a new file is in none yet, and what
    // Git ignores is nothing anyone changed.
    fs::write(claude.join("notes"), "second\nthird\n").unwrap();
    git(&claude, &["commit", "--quiet", "-am", "Notes"]);
    fs::write(claude.join("plan"), "one\n").unwrap();
    fs::write(claude.join("mine.db"), "one\ntwo\n").unwrap();
    // On a branch somebody made there by hand nobody knows where it began.
    git(&pi, &["switch", "--quiet", "-c", "by-hand"]);
    let said = three.abreast(THREE[1], &[]);
    let of = |name: &str| item(&said, name).to_owned();
    assert!(of(THREE[0]).contains(r#""added":3,"removed":1,"files":2"#), "{said}");
    assert!(of(THREE[1]).contains(r#""added":0,"removed":0,"files":0"#), "{said}");
    assert!(!of(THREE[2]).contains("added") && of(THREE[2]).contains(r#""branch":"by-hand""#), "{said}");
    assert!(!said.contains("Search") && !said.contains(r#""kept""#), "{said}");
    // One alone has nobody beside it, and says so.
    assert_eq!(why_not(&three.host, &["projects", "abreast", &three.id("Search")]), "No other agent was started on this.");
    assert_eq!(why_not(&three.host, &["projects", "abreast", &three.main]), "No other agent was started on this.");
}

#[test]
fn once_one_is_kept_the_others_are_proposed_to_go_and_nothing_goes_by_itself() {
    let three = Three::new();
    assert_eq!(three.proposed(), ["", "", "", ""]);
    let ids = THREE.map(|name| three.id(name));
    let said = three.abreast(THREE[1], &["keep"]);
    assert_eq!(said, format!(r#"{{"version":1,"others":["{}","{}"]}}"#, ids[0], ids[2]));
    // Nobody is asked again, and each of the others says why it may go.
    assert_eq!(three.marked(), [""; 0]);
    let why = format!("“{}” was kept", THREE[1]);
    assert_eq!(three.proposed(), [why.as_str(), "", why.as_str(), ""]);
    assert!(three.abreast(THREE[0], &[]).contains(&format!(r#""kept":"{}""#, ids[1])));
    three.host.ok(&["projects", "settings", three.repo.to_str().unwrap(), "cleanup-auto", "on"]);
    assert!(three.host.ok(&["projects", "cleanup-auto"]).contains(r#""deleted":[]"#));
    assert!(THREE.iter().all(|name| three.folder(name).is_dir()));

    // Taken back it is as it was; and so is that all of them stay.
    three.abreast(THREE[1], &["again"]);
    assert_eq!((three.marked(), three.proposed()), (THREE.to_vec(), [""; 4].map(str::to_owned)));
    three.abreast(THREE[2], &["apart"]);
    assert_eq!((three.marked(), three.proposed()), (vec![], [""; 4].map(str::to_owned)));
    three.abreast(THREE[0], &["again"]);
    assert_eq!(three.marked(), THREE);

    // The one that was kept is merged one day, and goes: the others were not
    // kept all the same.
    three.abreast(THREE[1], &["keep"]);
    let seen = three.host.ok(&["projects", "delete", &ids[1]]);
    three.host.ok(&["projects", "delete", &ids[1], field(&seen, "key")]);
    for name in [THREE[0], THREE[2]] {
        assert!(!three.row(name).contains(MARK), "{}", three.row(name));
        let said = three.host.ok(&["projects", "cleanup", three.repo.to_str().unwrap()]);
        assert_eq!(field(item(&said, name), "why"), why);
    }
}

#[test]
fn a_program_reads_what_each_changed_and_does_not_choose_among_them() {
    let three = Three::new();
    let (host, id) = (&three.host, three.id(THREE[0]));
    let script = format!("{ms} projects abreast {id} 2>&1; echo \"exit $?\"; {ms} projects abreast {id} keep 2>&1; echo \"exit $?\"", ms = moonship(host));
    let said = gone_from_its_terminal(host, &script);
    let (read, chosen) = said.split_once("exit 0\n").unwrap_or_else(|| panic!("{said}"));
    assert!(read.contains(r#""added":0"#), "{said}");
    assert!(chosen.contains("so nothing there can choose which agent's work is kept.") && chosen.contains("exit 1"), "{said}");
    assert_eq!(three.marked(), THREE);
}

/// The server has a newer commit than was fetched last, and one newer still
/// once they have begun: all of them have the same before them, though they
/// are asked for at once, and the last much later.
#[test]
fn all_of_one_task_begin_at_the_same_commit() {
    let host = Host::new();
    let (repo, id) = remote(&host);
    let other = host.0.join("Other");
    git(&repo, &["clone", "-q", "../remote.git", other.to_str().unwrap()]);
    let push = |file: &str| {
        fs::write(other.join(file), "more\n").unwrap();
        git(&other, &["add", file]);
        git(&other, &["commit", "-qm", file]);
        git(&other, &["push", "-q", "origin", "main"]);
        head(&other)
    };
    let begins = |name: &str, more: &[&str]| {
        let made = host.ok(&[&["projects", "create", &id, name], more].concat());
        (field(&made, "head").to_owned(), field(&made, "baseStatus").to_owned())
    };
    let first = push("one");
    std::thread::scope(|scope| {
        let asked: Vec<_> = THREE.iter().map(|name| scope.spawn(move || begins(name, &["--with", KEY]))).collect();
        for one in asked {
            assert_eq!(one.join().unwrap(), (first.clone(), "fetched".into()));
        }
    });
    let second = push("two");
    assert_eq!(begins("Login fix · Codex again", &["--with", KEY]), (first, "fetched".into()));
    assert_eq!(begins("Search", &[]).0, second);
    assert_eq!(begins("Login again · Codex", &["--with", "an0therTask"]).0, second);
    // A commit one says is that one.
    let mine = head(&repo);
    assert_eq!(begins("Login fix · Fourth", &["--commit", &mine, "--with", KEY]).0, mine);
}

#[test]
fn work_in_several_repositories_is_one_of_several_as_well() {
    let two = Two::new();
    let host = &two.host;
    for name in ["Login · Claude", "Login · Codex"] {
        two.create(name, &["--with", KEY]);
    }
    let list = host.ok(&["projects", "list"]);
    assert_eq!(list.matches(MARK).count(), 2, "{list}");
    let (claude, codex) = (two.place("login-claude"), two.place("login-codex"));
    for (part, words) in [("web", "a\nb\n"), ("server", "c\n")] {
        fs::write(claude.join(part).join("made"), words).unwrap();
    }
    let codexs = id_of(&list, &codex.join("web"));
    let said = host.ok(&["projects", "abreast", &codexs]);
    // Both of its repositories together.
    let of = |folder: &std::path::Path| said.split(r#"{"id":""#).find(|one| one.contains(&format!(r#""folder":"{}""#, folder.display()))).unwrap_or_else(|| panic!("{said}")).to_owned();
    assert!(of(&claude.join("web")).contains(r#""added":3,"removed":0,"files":2"#), "{said}");
    assert!(of(&codex.join("web")).contains(r#""added":0,"removed":0,"files":0"#), "{said}");
    assert_eq!(says(&claude.join("server"), &["rev-parse", "HEAD"]), says(&codex.join("server"), &["rev-parse", "HEAD"]));
}
