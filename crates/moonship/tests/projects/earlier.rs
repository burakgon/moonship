//! Versions before this one on what this one keeps, and the other way round: a
//! person goes back from a version that troubles them, and a `moonship` that
//! was there before may be the first in PATH. Their own programs are asked, as
//! nothing else says what they read.
use super::repositories::{add, repository, row, rows};
use super::*;
use std::path::Path;

/// A command of an earlier version, with the same files and at whichever Core
/// runs.
struct Earlier<'a>(&'a Host, PathBuf);

impl Earlier<'_> {
    #[track_caller]
    fn ok(&self, args: &[&str]) -> String {
        let same = self.0.command(args);
        let mut command = Command::new(&self.1);
        command.args(args).current_dir(&self.0.0).env_clear().envs(same.get_envs().filter_map(|(name, value)| Some((name, value?))));
        let out = command.output().unwrap();
        assert!(out.status.success(), "{} {args:?}: {}", self.1.display(), String::from_utf8_lossy(&out.stderr));
        String::from_utf8(out.stdout).unwrap()
    }
}

/// Runs `test` beside each of them, which are in MOONSHIP_OLDER, each in a
/// folder by its version.
fn beside_each(test: impl Fn(&Host, &Earlier<'_>)) {
    let all = std::env::var_os("MOONSHIP_OLDER").expect("MOONSHIP_OLDER has a folder of each earlier version, with its program in it");
    let mut all: Vec<_> = std::fs::read_dir(all).unwrap().map(|version| version.unwrap().path().join("moonship")).collect();
    all.sort();
    assert!(!all.is_empty());
    for program in all {
        eprintln!("beside {}", program.display());
        let host = Host::new();
        test(&host, &Earlier(&host, program));
    }
}

/// What a person sees of each row, by its id.
fn seen(list: &str) -> Vec<[String; 4]> {
    rows(list).iter().map(|row| ["id", "project", "name", "folder"].map(|key| field(row, key).to_owned())).collect()
}

fn begin(host: &Host, id: &str, name: &str) -> String {
    integer(&host.ok(&["projects", "share", id, name]), "terminal").to_string()
}

const LIST: [&str; 2] = ["projects", "list"];

#[test]
#[ignore = "runs earlier versions: MOONSHIP_OLDER=FOLDER cargo test --test projects -- --ignored earlier"]
fn an_earlier_version_has_what_this_one_wrote_and_this_one_what_that_changed() {
    beside_each(|host, earlier| {
        // A project with a name of its own that moved, with work in a folder of
        // its own and in the project's, open and closed; and one without Git.
        let (repo, id) = host.saved_repo();
        host.ok(&["projects", "settings", repo.to_str().unwrap(), "name", "Planet"]);
        // Its page says what it is a repository of, which is noted then.
        host.ok(&["projects", "about", repo.to_str().unwrap()]);
        host.ok(&["projects", "create", &id, "Feature"]);
        host.ok(&["close", &begin(host, &id, "Done")]);
        let (moved, notes) = (host.0.join("Moved"), host.0.join("Notes"));
        std::fs::rename(&repo, &moved).unwrap();
        let said = host.ok(&["projects", "relocate", repo.to_str().unwrap(), moved.to_str().unwrap()]);
        assert!(!said.contains("differs"), "{said}");
        begin(host, &id, "Review");
        repository(host, "Notes/server", "main");
        add(host, &notes);
        let before = seen(&host.ok(&LIST));
        assert_eq!((before.len(), before.iter().filter(|row| row[1] == "Planet").count(), before.iter().filter(|row| row[3] == moved.to_str().unwrap()).count()), (5, 4, 3), "{before:?}");
        host.ok(&["shutdown"]);
        assert_eq!(seen(&earlier.ok(&LIST)), before);
        // A command of this version has the same from that one's Core, which
        // cannot be told a move at once.
        assert_eq!(seen(&host.ok(&LIST)), before);
        let papers = host.0.join("Papers");
        std::fs::rename(&notes, &papers).unwrap();
        let goes = ["projects", "relocate", notes.to_str().unwrap(), papers.to_str().unwrap()];
        assert!(host.fails(&goes).contains("update Moonship on this computer"));
        assert_eq!(seen(&host.ok(&LIST)), before);
        // And what that one changes is there for this one.
        let atlas = host.0.join("Atlas");
        std::fs::create_dir(&atlas).unwrap();
        earlier.ok(&["projects", "add", atlas.to_str().unwrap()]);
        let feature = before.iter().find(|row| row[2] == "Feature").unwrap_or_else(|| panic!("{before:?}"));
        earlier.ok(&["projects", "rename", &feature[0], "Search tests"]);
        let then = seen(&earlier.ok(&LIST));
        assert_eq!((then.len(), then.iter().filter(|row| row[2] == "Search tests").count()), (6, 1), "{then:?}");
        earlier.ok(&["shutdown"]);
        assert_eq!(seen(&host.ok(&LIST)), then);
        host.ok(&goes);
        row(&host.ok(&LIST), &papers);
    });
}

/// It refuses a longer one whole.
#[test]
#[ignore = "runs earlier versions: MOONSHIP_OLDER=FOLDER cargo test --test projects -- --ignored earlier"]
fn an_earlier_version_has_a_list_as_long_as_this_one_writes() {
    beside_each(|host, earlier| {
        let (repo, id) = host.saved_repo();
        host.ok(&["shutdown"]);
        restart::fill(host, &repo, (&"f".repeat(32), "Work 0"));
        begin(host, &id, "Today");
        let before = seen(&host.ok(&LIST));
        assert!(before.len() == 1024 && before.iter().any(|row| row[2] == "Today"));
        host.ok(&["shutdown"]);
        assert!(seen(&earlier.ok(&LIST)) == before);
        earlier.ok(&["shutdown"]);
    });
}

/// It tells this Core of each row by itself, and goes by a list that says more
/// than it knows.
#[test]
#[ignore = "runs earlier versions: MOONSHIP_OLDER=FOLDER cargo test --test projects -- --ignored earlier"]
fn a_command_of_an_earlier_version_moves_what_this_ones_core_has() {
    beside_each(|host, earlier| {
        // A project with a repository beside it, inside the folder of another,
        // and work in a folder of its own.
        let (repo, id) = host.saved_repo();
        host.ok(&["projects", "create", &id, "Feature"]);
        let (acme, company) = (host.0.join("acme"), host.0.join("company"));
        let (web, server) = (repository(host, "acme/web", "main"), repository(host, "server", "main"));
        repository(host, "acme/api", "main");
        add(host, &acme);
        add(host, &web);
        host.ok(&["projects", "repositories", web.to_str().unwrap(), "add", server.to_str().unwrap()]);
        assert_eq!(seen(&earlier.ok(&LIST)), seen(&host.ok(&LIST)));
        let (inside, moved) = (company.join("web"), host.0.join("Moved"));
        std::fs::rename(&acme, &company).unwrap();
        std::fs::rename(&repo, &moved).unwrap();
        for (from, to) in [(&acme, &company), (&web, &inside), (&repo, &moved)] {
            earlier.ok(&["projects", "relocate", from.to_str().unwrap(), to.to_str().unwrap(), "--anyway"]);
        }
        for _ in 0..2 {
            let list = host.ok(&LIST);
            let of = |folder: &Path, name: &str| row(&list, folder).contains(&format!(r#""name":"{name}""#));
            assert!(of(&inside, "web") && of(&inside, "server") && of(&company, "api"), "{list}");
            assert_eq!(rows(&list).iter().filter(|row| field(row, "root") == moved.to_str().unwrap()).count(), 2, "{list}");
            assert_eq!(rows(&list).len(), 4, "{list}");
            host.ok(&["shutdown"]);
        }
    });
}
