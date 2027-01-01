//! Which agents were given one task, where their folders or the file cannot
//! be reached for a moment.
use super::super::reads_back::{Dice, ODD, apart, unread_for_a_moment};
use super::*;

/// Two agents on one task, in workspaces on a disk that is not connected as
/// another task is given to two more.
#[test]
fn those_on_a_disk_that_is_not_there_are_still_known_when_it_is() {
    apart(module_path!(), "those_on_a_disk_that_is_not_there_are_still_known_when_it_is", |lab| {
        let (disk, away) = (lab.join("disk"), lab.join("away"));
        for name in ["claude", "codex"] {
            std::fs::create_dir_all(disk.join(name)).unwrap();
            note("k0123456", disk.join(name).to_str().unwrap()).unwrap();
        }
        let of = disk.join("claude").to_str().unwrap().to_owned();
        assert_eq!(load().of(&of).map(|set| set.folders.len()), Some(2));
        std::fs::rename(&disk, &away).unwrap();
        let other = lab.join("home/other");
        std::fs::create_dir_all(&other).unwrap();
        note("other0123", other.to_str().unwrap()).unwrap();
        std::fs::rename(&away, &disk).unwrap();
        assert_eq!(load().of(&of).map(|set| set.folders.len()), Some(2));
    });
}

#[test]
fn those_of_one_task_outlive_a_moment_in_which_their_file_could_not_be_read() {
    apart(module_path!(), "those_of_one_task_outlive_a_moment_in_which_their_file_could_not_be_read", |lab| {
        let folder = |name: &str| {
            let at = lab.join("home").join(name);
            std::fs::create_dir_all(&at).unwrap();
            at.to_str().unwrap().to_owned()
        };
        let (claude, codex, other) = (folder("claude"), folder("codex"), folder("other"));
        note("k0123456", &claude).unwrap();
        note("k0123456", &codex).unwrap();
        unread_for_a_moment(&lab.join("state/restore.projects.abreast"), || drop(note("other0123", &other)));
        assert_eq!(load().of(&claude).map(|set| set.folders.len()), Some(2));
    });
}

/// Work for a dozen tasks, in folders with odd names, of which some are gone
/// again, with what a person chose among them.
#[test]
fn whatever_becomes_of_those_of_one_task_reads_back() {
    apart(module_path!(), "whatever_becomes_of_those_of_one_task_reads_back", |lab| {
        crate::restore::steps::leave_unflushed();
        let mut dice = Dice(0x5eed_ab3e_a571_0042);
        let keys: Vec<String> = (0..12).map(|n| format!("task{n:04}{}", "y".repeat(n * 5))).collect();
        let (mut model, mut most) = (Abreast::default(), 0);
        for step in 0..900 {
            let key = keys[dice.roll(keys.len())].as_str();
            let folder = lab.join("home").join(format!("{} {}", dice.of(&ODD).replace('/', "-"), dice.roll(4)));
            let at = folder.to_str().unwrap();
            // What a person does, once to what is kept and once to what is
            // told of it here.
            let does: Box<dyn Fn(&mut Abreast)> = match dice.roll(7) {
                0..=2 => {
                    std::fs::create_dir_all(&folder).unwrap();
                    Box::new(|all| all.add(key, at))
                }
                3 => {
                    let _ = std::fs::remove_dir(&folder);
                    Box::new(|_| ())
                }
                4 => {
                    let start = Start { of: format!("{at}/.git {}", dice.of(&ODD)), head: format!("{:040x}", dice.0), status: dice.of(&["local", "fetched", "cached"]) };
                    let when = now() - dice.of(&[0, 60, 9_000]);
                    Box::new(move |all| all.begin(key, start.clone(), when))
                }
                _ => {
                    let (kept, name) = (dice.roll(3), dice.of(&ODD));
                    Box::new(move |all| {
                        if let Some(set) = all.0.iter_mut().find(|set| set.key == key) {
                            (set.kept, set.apart) = ((kept == 0).then(|| (at.to_owned(), name.to_owned())), kept == 1);
                        }
                    })
                }
            };
            change(|all| {
                does(all);
                Ok(())
            })
            .unwrap();
            does(&mut model);
            model.without_gone(|folder| Path::new(folder).is_dir(), now());
            let kept = load();
            assert_eq!(kept, model, "step {step}");
            let said = format!("{{\"folder\":1{}}}", kept.row(at));
            assert!(J::parse(&said).is_some(), "{said}");
            most = most.max(kept.0.iter().map(|set| set.folders.len()).sum());
        }
        assert!(most > 30, "{most}");
    });
}
