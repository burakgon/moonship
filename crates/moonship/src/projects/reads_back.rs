//! What is kept beside the list of projects, where a file cannot be read for
//! a moment, was cut short, or is another version's.
use super::*;
use std::path::Path;

/// Runs `body` in a process of its own, whose state folder, home and runtime
/// folder are this test's alone: what finds its files by the environment is
/// then tried as it is.
pub(crate) fn apart(module: &str, name: &str, body: impl FnOnce(&Path)) {
    const LAB: &str = "MOONSHIP_TEST_LAB";
    if let Some(lab) = std::env::var_os(LAB) {
        return body(Path::new(&lab));
    }
    let lab = std::env::temp_dir().join(format!("moonship-kept-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&lab);
    for folder in ["state", "home", "run"] {
        use std::os::unix::fs::DirBuilderExt;
        std::fs::DirBuilder::new().recursive(true).mode(0o700).create(lab.join(folder)).unwrap();
    }
    let lab = lab.canonicalize().unwrap();
    let test = format!("{}::{name}", module.split_once("::").unwrap().1);
    let out = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", &test, "--nocapture", "--test-threads=1"])
        .env(LAB, &lab)
        .env("HOME", lab.join("home"))
        .env("MOONSHIP_RESTORE", lab.join("state/restore"))
        .env("MOONSHIP_RUNTIME_DIR", lab.join("run"))
        .env("MOONSHIP_SETTINGS", lab.join("state/settings"))
        .env_remove("XDG_STATE_HOME")
        .output()
        .unwrap();
    let said = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    let _ = std::fs::remove_dir_all(&lab);
    assert!(out.status.success() && said.contains("1 passed"), "{said}");
}

/// Has nobody read `file` while `body` runs, as where too many files are
/// open, or a disk is not awake yet.
pub(crate) fn unread_for_a_moment<A>(file: &Path, body: impl FnOnce() -> A) -> A {
    use std::os::unix::fs::PermissionsExt;
    let mode = |mode: u32| std::fs::set_permissions(file, std::fs::Permissions::from_mode(mode)).unwrap();
    mode(0o000);
    let said = body();
    mode(0o600);
    said
}

/// A small generator, so that a run that fell can be had again.
pub(crate) struct Dice(pub u64);

impl Dice {
    pub fn roll(&mut self, sides: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as usize % sides
    }

    pub fn of<T: Copy>(&mut self, all: &[T]) -> T {
        all[self.roll(all.len())]
    }
}

/// Names, folders and words as people and programs give them.
pub(crate) const ODD: [&str; 20] = ["Orbit", "orbit", "ORBIT", "çalışma", "İstanbul", "a\u{301}", "á", "🚀", "👩‍👩‍👧‍👦", "-rf", "\"quoted\"", "back\\slash", "a\tb", "two\nlines", "\u{202e}x", "\u{1}", "\u{2028}", "a 'b' $HOME `c`", "</script>", "ß=SS"];

/// A person said what a project always starts with. A start in another one is
/// noted at a moment in which the file cannot be read.
#[test]
fn what_a_project_always_starts_with_outlives_a_moment_in_which_its_file_could_not_be_read() {
    apart(module_path!(), "what_a_project_always_starts_with_outlives_a_moment_in_which_its_file_could_not_be_read", |lab| {
        started::always("/work/orbit", "profile", "claude@work").unwrap();
        started::always("/work/orbit", "place", started::BRANCH).unwrap();
        let file = lab.join("state/restore.started");
        unread_for_a_moment(&file, || drop(started::note("/work/notes", Some("codex"), Some(started::FOLDER))));
        let kept = started::load().projects.get("/work/orbit").cloned().unwrap_or_default();
        assert_eq!((kept.always.as_deref(), kept.always_place.as_deref()), (Some("claude@work"), Some(started::BRANCH)));
    });
}

/// What is asked for until it is done. Of two that change a file as fast as they
/// can one may wait in vain for its turn on a slow disk: it is told so, and
/// asks again, as a person would.
fn done<T>(mut asks: impl FnMut() -> Result<T, String>) {
    while let Err(why) = asks() {
        assert!(why.starts_with("Another program is changing "), "{why}");
    }
}

/// The Core notes a start while a command says what a project always starts
/// with: both are kept.
#[test]
fn two_that_say_what_projects_start_with_at_once_are_both_heard() {
    apart(module_path!(), "two_that_say_what_projects_start_with_at_once_are_both_heard", |_| {
        std::thread::scope(|scope| {
            for writer in 0..2 {
                scope.spawn(move || (0..100).for_each(|n| {
                    let root = format!("/work/{writer}/{n}");
                    done(|| if writer == 0 { started::always(&root, "profile", "claude") } else { started::note(&root, Some("codex"), None) });
                }));
            }
        });
        assert_eq!(started::load().projects.len(), 200);
    });
}

/// An earlier Moonship on the same computer, as a command found first in PATH
/// or one gone back to, changes one setting of a project: what a later one
/// keeps there stays, as it does among the scheduled tasks.
#[test]
fn a_setting_of_a_later_version_outlives_a_change_by_this_one() {
    apart(module_path!(), "a_setting_of_a_later_version_outlives_a_change_by_this_one", |lab| {
        let file = lab.join("state/restore.projects.settings");
        let later = r#"{"version":1,"all":{"projects":"","byOwner":false,"workspaces":"","cleanup":{},"user":"","last":[],"allLater":"kept"},"projects":{"/work/orbit":{"name":"Orbit","color":"","mark":"","workspaces":"","start":"","shared":[],"variables":[],"cleanup":{},"first":"","remote":"","device":0,"inode":0,"tips":"","formerly":[],"hidden":[],"shown":[],"pinned":false,"archived":false,"ports":true,"later":["said by a person"]}},"topLater":{"a":1}}"#;
        tools::write_whole(&file, later.as_bytes()).unwrap();
        settings::update(|store| settings::change(store, "/work/orbit", "color", &["green"])).unwrap();
        let text = std::fs::read_to_string(&file).unwrap();
        let gone: Vec<&str> = ["green", "allLater", "said by a person", "topLater"].into_iter().filter(|word| !text.contains(word)).collect();
        assert!(gone.is_empty(), "gone: {gone:?}\n{text}");
    });
}

/// Settings of a shape that only a later Moonship writes are not this one's to
/// write over, as it is with the scheduled tasks.
#[test]
fn settings_of_a_later_shape_are_not_written_over() {
    apart(module_path!(), "settings_of_a_later_shape_are_not_written_over", |lab| {
        let file = lab.join("state/restore.projects.settings");
        let later = r#"{"version":2,"projects":[{"root":"/work/orbit","name":"Orbit"}]}"#;
        tools::write_whole(&file, later.as_bytes()).unwrap();
        let said = settings::update(|store| settings::change(store, "/work/notes", "color", &["green"]));
        let now = std::fs::read_to_string(&file).unwrap();
        assert!(said.is_err() && now == later, "{said:?}\n{now}");
    });
}

/// Every setting as its own words change it, in any order: what is written is
/// what is read.
#[test]
fn whatever_a_person_sets_of_projects_reads_back() {
    let long = "x".repeat(16 << 10);
    let roots = ["/work/orbit", "/work/a \"b\"\\c", "/work/çalışma", "/work/new\nline", "/work/emoji 🚀"];
    let values = ["", "on", "off", "follow", "never", "3650", "3651", "~/Work", "/srv/w", "ms/{name}", "{user}/{name}", "ß", "🚀", "👩‍👩‍👧‍👦", "a\tb", "Orbit", "blue", "\u{1}", "\u{2028}", "hava-durumu = hava durumu", "A=1", "API_KEY=\"q\"\\\n", "PATH", "node_modules", "packages/web/.venv", "copy", "link", long.as_str()];
    let keys = ["name", "color", "mark", "workspaces", "branch", "start", "share", "variable", "hide", "pinned", "archived", "ports", "words", "rename-variable", "cleanup-merged", "cleanup-days", "cleanup-auto"];
    let mut seed: u64 = 0x2545_f491_4f6c_dd1d;
    let mut roll = |sides: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed >> 11) as usize % sides
    };
    let mut store = settings::Store::default();
    let mut taken = 0;
    for step in 0..4_000 {
        let (root, key) = (roots[roll(roots.len())], keys[roll(keys.len())]);
        let (one, two) = (values[roll(values.len())], values[roll(values.len())]);
        let mut next = store.clone();
        let args = if matches!(key, "share" | "hide" | "rename-variable") { vec![one, two] } else { vec![one] };
        let said = if roll(8) == 0 { settings::change_all(&mut next, ["projects", "by-owner", "workspaces", "branch", "cleanup-days"][roll(5)], one) } else { settings::change(&mut next, root, key, &args) };
        // As `update` keeps what was refused: not at all.
        if said.is_ok() {
            store = next;
            taken += 1;
        }
        let read = settings::Store::parse(&store.text());
        assert!(read == store, "step {step}: {key} {args:?} of {root:?}\n{:?}\n{:?}", store.projects.get(root), read.projects.get(root));
    }
    assert!(taken > 400, "{taken}");
}

/// The ten ports of every folder, as folders come and go and ask for others.
#[test]
fn whatever_ports_are_given_and_freed_read_back() {
    crate::restore::steps::leave_unflushed();
    let lab = std::env::temp_dir().join(format!("moonship-kept-ports-{}", std::process::id()));
    std::fs::create_dir_all(&lab).unwrap();
    let file = lab.join("ports");
    let mut kept = ports::Ports::load(Some(file.clone()));
    let mut seed: u64 = 0x9e37_79b9_7f4a_7c15;
    let mut roll = |sides: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed >> 11) as usize % sides
    };
    for step in 0..1500 {
        let folder = format!("/w/{}", roll(if step < 700 { 40 } else { 1400 }));
        let busy = roll(7) as u16;
        match roll(12) {
            0 => drop(kept.other(&folder, |first| first / 10 % 7 == busy)),
            1 => kept.sweep(|at| at.len() % 3 != usize::from(busy) % 3),
            _ => drop(kept.give(&folder, |first| first / 10 % 7 == busy)),
        }
        let next = ports::Ports::load(Some(file.clone()));
        assert!(next.tens() == kept.tens(), "step {step}");
    }
    std::fs::remove_dir_all(lab).unwrap();
}

/// The setup a person said for one project, where another one's is changed at
/// a moment in which the file cannot be read.
#[test]
fn a_setup_outlives_a_moment_in_which_its_file_could_not_be_read() {
    apart(module_path!(), "a_setup_outlives_a_moment_in_which_its_file_could_not_be_read", |lab| {
        setup::change("/work/orbit", &["--set", "pnpm install"]).unwrap();
        unread_for_a_moment(&lab.join("state/restore.setup"), || drop(setup::change("/work/notes", &["--set", "npm ci"])));
        assert_eq!(setup::load().get("/work/orbit").map(|saved| saved.command.as_str()), Some("pnpm install"));
    });
}

/// The same of the actions a person made, and of what they allowed.
#[test]
fn actions_outlive_a_moment_in_which_their_file_could_not_be_read() {
    apart(module_path!(), "actions_outlive_a_moment_in_which_their_file_could_not_be_read", |lab| {
        for (name, command) in [("Dev", "pnpm dev"), ("Test", "pnpm test"), ("Deploy", "./deploy")] {
            actions::change("/work/orbit", &["add", name, command], Ok(())).unwrap();
        }
        actions::allow_programs("/work/orbit", &"a".repeat(64), vec![("core.fsmonitor".into(), "watch".into())]).unwrap();
        // A press on an action of another project, as the Core notes it.
        unread_for_a_moment(&lab.join("state/restore.actions"), || actions::note_last("/work/notes", "own:Run"));
        let kept = actions::load().remove("/work/orbit").unwrap_or_default();
        assert_eq!((kept.actions.len(), kept.programs.len()), (3, 1));
    });
}

/// Two that change setups, or allow a repository's programs, at once.
#[test]
fn two_that_change_setups_or_allow_programs_at_once_are_both_heard() {
    apart(module_path!(), "two_that_change_setups_or_allow_programs_at_once_are_both_heard", |_| {
        std::thread::scope(|scope| {
            for writer in 0..2 {
                scope.spawn(move || (0..100).for_each(|n| {
                    let root = format!("/work/{writer}/{n}");
                    done(|| setup::change(&root, &["--set", "make"]));
                    done(|| actions::allow_programs(&root, &"a".repeat(64), vec![("core.fsmonitor".into(), "watch".into())]));
                }));
            }
        });
        assert_eq!((setup::load().len(), actions::load().len()), (200, 200));
    });
}

/// What projects start with, their setups and their actions, as a person
/// changes them in any order: what was said is there, and nothing else of any
/// other project is another.
#[test]
fn whatever_projects_start_with_run_and_set_up_reads_back() {
    apart(module_path!(), "whatever_projects_start_with_run_and_set_up_reads_back", |_| {
        crate::restore::steps::leave_unflushed();
        let mut dice = Dice(0x51ab_c0de_9e37_79b9);
        let roots: Vec<String> = ODD.iter().map(|name| format!("/work/{name}")).collect();
        let long = format!("make {}", "x".repeat(15 << 10));
        let commands = ["pnpm dev", "a && b\nc", "echo \"$HOME\" '\\'", "ls\t-la", "🚀 --go", " trimmed ", ""];
        let mut taken = 0;
        for step in 0..900 {
            let root = roots[dice.roll(roots.len())].as_str();
            let (name, command) = (dice.of(&ODD), if dice.roll(25) == 0 { long.as_str() } else { dice.of(&commands) });
            let before = (started::load().projects, setup::load(), actions::load());
            let why = || format!("step {step}: {name:?} {command:?} in {root:?}");
            let said = match dice.roll(8) {
                0 => started::always(root, "profile", dice.of(&["claude", "codex", "none"])),
                1 => started::always(root, "place", dice.of(&[started::BRANCH, started::FOLDER, "none"])),
                2 => started::note(root, Some("codex"), Some(started::FOLDER)),
                3 => {
                    let said = setup::change(root, &["--set", command]).map(drop);
                    if said.is_ok() {
                        let now = setup::load().get(root).map(|saved| saved.command.clone()).unwrap_or_default();
                        assert_eq!(now, command.trim(), "{}", why());
                    }
                    said
                }
                4 => setup::change(root, &[dice.of(&["--off", "--clear"])]).map(drop),
                5 | 6 => {
                    let (icon, key) = (dice.of(&actions::ICONS), dice.roll(10).to_string());
                    let said = actions::change(root, &["add", name, command, "--icon", icon, "--key", &key], Ok(())).map(drop);
                    if said.is_ok() {
                        let now = actions::load().remove(root).unwrap_or_default();
                        assert!(now.actions.iter().any(|one| one.name == name.trim() && one.command == command.trim() && one.icon == icon && one.key.to_string() == key), "{}", why());
                    }
                    said
                }
                _ => actions::change(root, &["remove", name], Ok(())).map(drop),
            };
            taken += usize::from(said.is_ok());
            let after = (started::load().projects, setup::load(), actions::load());
            for other in roots.iter().filter(|other| *other != root) {
                assert!(before.0.get(other) == after.0.get(other) && before.1.get(other) == after.1.get(other) && before.2.get(other) == after.2.get(other), "{}: {other:?} is another", why());
            }
            if said.is_err() {
                assert!(before == after, "{}: {said:?}", why());
            }
        }
        assert!(taken > 350, "{taken}");
    });
}
