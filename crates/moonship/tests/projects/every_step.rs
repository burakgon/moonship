//! Each change of the projects with an end at every step of it: the Core ends,
//! or the command that asked for it, or the disk takes no more. Then the list is
//! as it was or as it was to be, for the next Core too, with all that a person
//! set of it. What was told as done is done, and what was not is done by asking
//! again (`fall.rs`, ADR-0091).
use super::repositories::{add, repository, rows};
use super::together::join_in;
use super::*;
use std::sync::Mutex;

/// What a person does.
struct Change {
    /// What is there before, and the words that it takes.
    begins: fn(&Host) -> Vec<String>,
    does: fn(&Host, &[String]) -> Output,
    /// After what the same words do it then: a Terminal's number says nothing
    /// to the next Core.
    again: &'static [&'static str],
}

/// An end of the program, and a disk that refuses.
const BOTH: &[&str] = &["end", "refuse"];

/// The projects as a person has them: each row by its name, folder and project,
/// and what was set. `at_once` that is with what has no project, and without the
/// work in a project's own folder that has nothing open, which no window shows:
/// an end between a row and its Terminal leaves one. Of the next Core it is all
/// that is kept of a project, which it looks at a second after it started.
fn stands(host: &Host, at_once: bool) -> Option<String> {
    let asks = |args: &[&str]| Some(host.run(args)).filter(|out| out.status.success()).map(|out| String::from_utf8(out.stdout).unwrap());
    let list = asks(&["projects", "list"])?;
    let (_, temps) = list.split_once(r#""temps":["#)?;
    let mut told = Vec::new();
    for (of, text) in rows(&list).iter().map(|row| ("", row.clone())).chain(temps.split(r#"{"id""#).skip(1).map(|row| ("no project: ", row.to_owned()))) {
        let (root, folder) = (field(&text, "root"), field(&text, "folder"));
        let unseen = root == folder && text.contains(r#""terminals":[]"#) && text.contains(r#""deletable":true"#);
        let counts = if at_once { !unseen } else { of.is_empty() };
        if counts {
            let of_several = text.split_once(r#""repositories":["#).map_or("", |(_, rest)| rest.split_once(']').unwrap().0);
            let folders: Vec<&str> = of_several.split("},{").filter(|one| !one.is_empty()).map(|one| field(one, "folder")).collect();
            told.push(format!("{of}{} in {folder} of {root} with {folders:?}", field(&text, "name")));
        }
    }
    told.sort();
    let roots: std::collections::BTreeSet<String> = rows(&list).iter().map(|row| field(row, "root").to_owned()).collect();
    for root in &roots {
        told.push(format!("settings {}", asks(&["projects", "settings", root])?));
        // What the next Core brings to a project that moved. Of a folder that
        // is not there nobody can tell it.
        for [of, what] in [["projects", "setup"], ["projects", "actions"], ["profiles", "always"]].into_iter().filter(|_| !at_once) {
            told.push(format!("{what} {}", asks(&[of, what, root]).unwrap_or_else(|| "cannot be told".into())));
        }
    }
    Some(same(host, &told.join("\n")))
}

/// These words as any other host would say them: the folder of a project's
/// worktrees has a number by the place that the project is in.
fn same(host: &Host, words: &str) -> String {
    let words = words.replace(host.0.to_str().unwrap(), "~");
    let mut parts = words.split("~/trees/orbit-");
    let first = parts.next().unwrap_or_default().to_owned();
    parts.fold(first, |all, rest| all + "~/trees/orbit" + rest.trim_start_matches(|c: char| c.is_ascii_hexdigit()))
}

impl Change {
    fn begun(&self) -> (Host, Vec<String>) {
        let host = Host::new();
        let words = (self.begins)(&host);
        (host, words)
    }

    /// What stands before or after it, at once and for the next Core.
    fn stands(&self, done: bool) -> [String; 2] {
        let (host, words) = self.begun();
        if done {
            let out = (self.does)(&host, &words);
            assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        }
        let now = stands(&host, true).unwrap();
        host.ok(&["shutdown"]);
        [now, stands(&host, false).unwrap()]
    }

    /// The steps of the Core, or of the command, in which a file changes.
    fn steps(&self, role: &str) -> Vec<String> {
        let (host, words) = self.begun();
        let fall = host.0.join("fall");
        std::fs::write(&fall, format!("{role} count")).unwrap();
        assert!((self.does)(&host, &words).status.success());
        std::fs::remove_file(fall).unwrap();
        let steps = std::fs::read_to_string(host.0.join("fall.steps")).unwrap_or_default();
        steps.lines().map(|step| same(&host, step)).collect()
    }

    /// What is not as it should be once it fell so.
    fn falls(&self, how: &str, [before, after]: &[[String; 2]; 2]) -> Result<(), String> {
        let (host, words) = self.begun();
        let fall = host.0.join("fall");
        std::fs::write(&fall, how).unwrap();
        let out = (self.does)(&host, &words);
        let _ = std::fs::remove_file(&fall);
        let done = out.status.success();
        let said = || same(&host, &format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)));
        for (at, when) in ["at once", "after a start"].into_iter().enumerate() {
            let mut now = String::new();
            let so = comes(|| {
                now = stands(&host, at == 0).unwrap_or_else(|| std::mem::take(&mut now));
                now == after[at] || !done && now == before[at]
            });
            if !so {
                return Err(format!("{when}, told as {}: {}\n{now}", if done { "done" } else { "not done" }, said()));
            }
            host.run(&["shutdown"]);
        }
        if stands(&host, false).is_some_and(|now| now == after[1]) || !self.again.iter().any(|after| how.ends_with(after)) {
            return Ok(());
        }
        let again = (self.does)(&host, &words);
        let now = stands(&host, false).unwrap_or_default();
        if again.status.success() && now == after[1] { Ok(()) } else { Err(format!("asked again: {}{}\n{now}", String::from_utf8_lossy(&again.stdout), String::from_utf8_lossy(&again.stderr))) }
    }

    #[track_caller]
    fn at_every_step(&self) {
        let (before, after) = (self.stands(false), self.stands(true));
        assert!(before[0] != after[0], "{before:?}");
        let all: Vec<(String, String)> = ["core", "cli"].into_iter().flat_map(|role| {
            let steps = self.steps(role);
            let of = steps.len();
            steps.into_iter().enumerate().flat_map(move |(n, step)| ["end", "refuse"].map(|how| (format!("{role} {} {how}", n + 1), format!("of {of}, {step}"))))
        }).collect();
        assert!(!all.is_empty(), "it changes no file");
        let (all, both, wrong) = (Mutex::new(all.into_iter()), [before, after], Mutex::new(Vec::new()));
        // Nobody else waits while one is tried.
        let next = || all.lock().unwrap().next();
        std::thread::scope(|scope| {
            for _ in 0..6 {
                scope.spawn(|| {
                    while let Some((how, step)) = next() {
                        if let Err(why) = self.falls(&how, &both) {
                            wrong.lock().unwrap().push(format!("== {how} {step}, {why}"));
                        }
                    }
                });
            }
        });
        let wrong = wrong.into_inner().unwrap();
        assert!(wrong.is_empty(), "before:\n{}\n\nafter:\n{}\n\n{}", both[0][0], both[1][0], wrong.join("\n\n"));
    }
}

fn run(host: &Host, args: &[&str], words: &[String]) -> Output {
    host.run(&args.iter().copied().chain(words.iter().map(String::as_str)).collect::<Vec<_>>())
}

/// What `args` say, with the key that a look at it gives: `look` after them
/// asks for that. The Core may end, or the disk refuse, at the look already.
fn looked(host: &Host, args: &[&str], look: &[&str]) -> Output {
    let look = host.run(&[args, look].concat());
    if !look.status.success() {
        return look;
    }
    let look = String::from_utf8(look.stdout).unwrap();
    host.run(&[args, &[field(&look, "key")]].concat())
}

/// A project that has a name, a colour, a variable, a setup, an action, an
/// agent that it starts with, closed work in its folder and work in a worktree.
fn project(host: &Host) -> (PathBuf, String) {
    let orbit = repository(host, "code/Orbit", "main");
    std::fs::write(orbit.join("package-lock.json"), "{}").unwrap();
    let id = add(host, &orbit);
    let root = orbit.to_str().unwrap();
    for setting in [["name", "Rocket"], ["color", "green"], ["variable", "API_URL=https://x.test"], ["workspaces", host.0.join("trees").to_str().unwrap()]] {
        host.ok(&["projects", "settings", root, setting[0], setting[1]]);
    }
    host.ok(&["projects", "setup", root, "--on"]);
    host.ok(&["projects", "actions", root, "add", "Dev", "npm run dev"]);
    host.ok(&["profiles", "always", root, "place", "branch"]);
    host.ok(&["close", &integer(&host.ok(&["projects", "share", &id, "Notes"]), "terminal").to_string()]);
    (orbit, id)
}

#[test]
fn a_project_is_added_or_it_is_not() {
    let change = Change {
        begins: |host| {
            project(host);
            vec![repository(host, "code/Atlas", "main").to_str().unwrap().to_owned()]
        },
        does: |host, words| run(host, &["projects", "add"], words),
        again: BOTH,
    };
    change.at_every_step();
}

#[test]
fn work_begins_in_the_projects_folder_or_it_does_not() {
    let change = Change { begins: |host| vec![project(host).1, "Plans".into()], does: |host, words| run(host, &["projects", "share"], words), again: BOTH };
    change.at_every_step();
}

#[test]
fn work_begins_in_a_folder_of_its_own_or_it_does_not() {
    let change = Change {
        begins: |host| vec![project(host).1, "Feature".into()],
        does: |host, words| run(host, &["projects", "create"], words),
        // What a disk refused is taken back. Where the Core ended the folder and
        // the branch stay, as nobody knows whether anything is in them by then:
        // the answer says that it is uncertain, and another name does it.
        again: &["refuse"],
    };
    change.at_every_step();
}

#[test]
fn work_has_its_new_name_or_the_one_before() {
    let change = Change {
        begins: |host| {
            let (_, id) = project(host);
            host.ok(&["projects", "share", &id, "Plans"]);
            let list = host.ok(&["projects", "list"]);
            let plans = rows(&list).into_iter().find(|row| row.contains(r#""name":"Plans""#)).unwrap();
            vec![field(&plans, "id").to_owned(), "Launch".into()]
        },
        does: |host, words| run(host, &["projects", "rename"], words),
        again: BOTH,
    };
    change.at_every_step();
}

#[test]
fn a_project_leaves_the_list_with_all_of_its_rows_or_with_none() {
    let change = Change {
        begins: |host| {
            let (orbit, id) = project(host);
            add(host, &repository(host, "code/Atlas", "main"));
            host.ok(&["projects", "create", &id, "Feature"]);
            vec![orbit.to_str().unwrap().to_owned()]
        },
        does: |host, words| looked(host, &["projects", "remove", &words[0]], &["--look"]),
        again: BOTH,
    };
    change.at_every_step();
}

#[test]
fn work_is_deleted_with_its_folder_or_can_be_deleted_then() {
    let change = Change {
        begins: |host| {
            let (_, id) = project(host);
            host.ok(&["projects", "create", &id, "Feature"]);
            let list = host.ok(&["projects", "list"]);
            let feature = rows(&list).into_iter().find(|row| row.contains(r#""name":"Feature""#)).unwrap();
            vec![field(&feature, "id").to_owned()]
        },
        does: |host, words| looked(host, &["projects", "delete", &words[0]], &[]),
        again: BOTH,
    };
    change.at_every_step();
}

#[test]
fn a_project_whose_folder_moved_is_there_with_all_that_is_of_it_or_waits_for_it() {
    let change = Change {
        begins: |host| {
            let (orbit, id) = project(host);
            add(host, &repository(host, "code/Atlas", "main"));
            host.ok(&["projects", "create", &id, "Feature"]);
            host.ok(&["projects", "about", orbit.to_str().unwrap()]);
            let to = host.0.join("disk/Orbit");
            std::fs::create_dir(host.0.join("disk")).unwrap();
            std::fs::rename(&orbit, &to).unwrap();
            [orbit, to].map(|folder| folder.to_str().unwrap().to_owned()).to_vec()
        },
        does: |host, words| run(host, &["projects", "relocate"], words),
        again: BOTH,
    };
    change.at_every_step();
}

/// A shell that stands in a folder of its own, whose folder becomes a project.
#[test]
fn what_began_without_a_project_is_in_one_or_still_without() {
    let change = Change {
        begins: |host| {
            project(host);
            let folder = host.0.join("sketch");
            std::fs::create_dir(&folder).unwrap();
            let made = host.command(&["projects", "temp"]).current_dir(&folder).output().unwrap();
            let shell = integer(&String::from_utf8(made.stdout).unwrap(), "terminal").to_string();
            let now = format!(r#""now":"{}""#, folder.display());
            until(|| host.ok(&["projects", "turn-look", &shell]).contains(&now));
            vec![shell, "press".into(), format!(r#"{{"to":"own","folder":"{}"}}"#, folder.display())]
        },
        does: |host, words| run(host, &["projects", "turn"], words),
        again: &[],
    };
    change.at_every_step();
}

/// Closing a Terminal changes no list: its work stays in it, closed.
#[test]
fn work_that_is_closed_stays_what_it_was() {
    let change = Change {
        begins: |host| vec![integer(&host.ok(&["projects", "share", &project(host).1, "Plans"]), "terminal").to_string()],
        does: |host, words| {
            let out = run(host, &["close"], words);
            // The Core writes what is open a moment later.
            std::thread::sleep(std::time::Duration::from_millis(1500));
            out
        },
        again: &[],
    };
    change.at_every_step();
}

/// The same project with a second repository beside its own, and work that has
/// both, or its own alone.
fn of_two(host: &Host, both: bool) -> [String; 4] {
    let (orbit, id) = project(host);
    let other = join_in(host, &orbit, &repository(host, "code/Server", "main"));
    let which = if both { vec![] } else { vec!["--repositories", id.as_str()] };
    host.ok(&[&["projects", "create", &id, "Feature"], &which[..]].concat());
    let list = host.ok(&["projects", "list"]);
    let feature = rows(&list).into_iter().find(|row| row.contains(r#""name":"Feature""#)).unwrap();
    [orbit.to_str().unwrap().to_owned(), id, other, field(&feature, "id").to_owned()]
}

#[test]
fn work_begins_in_each_of_its_repositories_or_it_does_not() {
    let change = Change {
        begins: |host| vec![of_two(host, true)[1].clone(), "Second".into()],
        does: |host, words| run(host, &["projects", "create"], words),
        // As with one.
        again: &["refuse"],
    };
    change.at_every_step();
}

#[test]
fn a_repository_joins_a_work_or_can_join_it_then() {
    let change = Change {
        begins: |host| {
            let [_, _, other, feature] = of_two(host, false);
            vec![feature, other]
        },
        does: |host, words| run(host, &["projects", "join"], words),
        again: BOTH,
    };
    change.at_every_step();
}

#[test]
fn work_in_several_is_deleted_with_all_of_its_folders_or_can_be_deleted_then() {
    let change = Change { begins: |host| vec![of_two(host, true)[3].clone()], does: |host, words| looked(host, &["projects", "delete", &words[0]], &[]), again: BOTH };
    change.at_every_step();
}

#[test]
fn a_project_has_one_more_repository_or_it_has_not() {
    let change = Change {
        begins: |host| {
            let [root, ..] = of_two(host, true);
            vec![root, "add".into(), repository(host, "code/Docs", "main").to_str().unwrap().to_owned()]
        },
        does: |host, words| run(host, &["projects", "repositories"], words),
        again: BOTH,
    };
    change.at_every_step();
}

#[test]
fn a_project_of_several_whose_folder_moved_has_all_of_them_or_waits_for_it() {
    let change = Change {
        begins: |host| {
            let [root, ..] = of_two(host, true);
            host.ok(&["projects", "about", &root]);
            let to = host.0.join("disk/Orbit");
            std::fs::create_dir(host.0.join("disk")).unwrap();
            std::fs::rename(&root, &to).unwrap();
            vec![root, to.to_str().unwrap().to_owned()]
        },
        does: |host, words| run(host, &["projects", "relocate"], words),
        again: BOTH,
    };
    change.at_every_step();
}

#[test]
fn a_project_of_several_leaves_the_list_whole_or_not_at_all() {
    let change = Change {
        begins: |host| {
            let [root, ..] = of_two(host, true);
            add(host, &repository(host, "code/Atlas", "main"));
            vec![root]
        },
        does: |host, words| looked(host, &["projects", "remove", &words[0]], &["--look"]),
        again: BOTH,
    };
    change.at_every_step();
}
