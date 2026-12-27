//! What an agent made in a conversation without a project (0.50): the folders
//! that could be its project, and the files it left where files of all kinds
//! are. The steps of its turns name them, and the disk says when they came;
//! what the agent says of them itself is no proof. Of a folder only the
//! topmost that was made counts, which is one right in the home folder or
//! where projects are.
use super::turning::Places;
use crate::chat::js::J;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

/// How far the clock of a disk may be from that of a turn (ms).
const CLOCKS: f64 = 1500.0;
/// The most a conversation tells of.
const MOST: usize = 50;

/// What of a command says that it makes a folder, where the disk keeps no
/// time of birth.
const MAKES: [&str; 15] = ["mkdir", "clone", "init", "new", "create", "degit", "startproject", "generate", "cp", "mv", "rsync", "ditto", "tar", "unzip", "worktree"];

/// What was made, as it is there now.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Found {
    /// The folders, the one worked in last first.
    pub folders: Vec<String>,
    /// The files right in the folder it works in, where that has files of all
    /// kinds, in the order they were made.
    pub loose: Vec<String>,
}

/// A step that may have made something, and the time in which it did.
struct Step<'a> {
    what: String,
    run: bool,
    done: bool,
    /// From when to when its turn went on, or itself where that was longer
    /// (ms); none where the conversation tells no times.
    time: Option<(f64, f64)>,
    turn: &'a str,
}

impl Step<'_> {
    /// Whether it names what is called `name`: as a word or a part of a path,
    /// however that is written.
    fn names(&self, name: &str) -> bool {
        let of_it = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | '.'));
        self.what.match_indices(name).any(|(at, _)| !of_it(self.what[..at].chars().next_back()) && !of_it(self.what[at + name.len()..].chars().next()))
    }

    /// Whether it makes folders, as its words say.
    fn makes(&self) -> bool {
        self.run && self.done && self.what.split(|c: char| !c.is_alphanumeric()).any(|word| MAKES.contains(&word))
    }

    /// Whether it made what is called `name` and was `born` then, or by its
    /// words where nobody knows when that was.
    fn made(&self, name: &str, born: Option<f64>) -> bool {
        self.names(name)
            && match (born, self.time) {
                (Some(born), Some((from, to))) => (from - CLOCKS..=to + CLOCKS).contains(&born),
                _ => self.makes(),
            }
    }
}

/// The steps among `items` that may have made something, in their order.
fn steps(items: &[J]) -> Vec<Step<'_>> {
    let now = crate::chat::js::now_ms();
    let time = |item: &J| {
        let began = item.num("began")?;
        Some((began, item.num("ms").map_or(now, |ms| began + ms)))
    };
    let turns: std::collections::HashMap<&str, (f64, f64)> = items.iter().filter(|item| item.str("kind") == Some("turn")).filter_map(|item| Some((item.str("id")?, time(item)?))).collect();
    let steps = items.iter().filter(|item| item.str("kind") == Some("step") && matches!(item.str("verb"), Some("run" | "edit" | "tool" | "agent")) && item.str("state") != Some("refused"));
    steps
        .filter_map(|item| {
            let turn = item.str("turn").unwrap_or_default();
            let time = match (turns.get(turn).copied(), time(item)) {
                (Some((from, to)), Some((began, ended))) => Some((from.min(began), to.max(ended))),
                (turn, own) => turn.or(own),
            };
            // A shell's words may have a space behind a backslash.
            let what = item.str("what")?.replace("\\ ", " ");
            Some(Step { what, run: item.str("verb") == Some("run"), done: item.str("state") == Some("done"), time, turn })
        })
        .collect()
}

/// When what `meta` is of was made (ms), where the disk keeps that.
fn born(meta: &std::fs::Metadata) -> Option<f64> {
    Some(meta.created().ok()?.duration_since(UNIX_EPOCH).ok()?.as_secs_f64() * 1000.0)
}

/// What is right in `folder` and not hidden, with what the disk says of it: no
/// link, which is of somewhere else.
fn within(folder: &Path) -> impl Iterator<Item = (PathBuf, String, std::fs::Metadata)> {
    std::fs::read_dir(folder).into_iter().flatten().flatten().filter_map(|entry| {
        let name = entry.file_name().into_string().ok().filter(|name| !name.starts_with('.'))?;
        Some((entry.path(), name, entry.metadata().ok()?))
    })
}

/// What `items`, which are of a conversation whose agent works in `folder`,
/// made: in all its turns, or in `turn` alone.
pub(super) fn look(items: &[J], folder: &str, turn: Option<&str>, places: &Places) -> Found {
    let steps = steps(items);
    // The last step that names it, where one of them made it.
    let last = |name: &str, meta: &std::fs::Metadata| {
        let born = born(meta);
        let of = |step: &&Step<'_>| turn.is_none_or(|turn| step.turn == turn) && step.made(name, born);
        steps.iter().any(|step| of(&step)).then(|| steps.iter().rposition(|step| step.names(name))).flatten()
    };
    let mut folders: Vec<(usize, String)> = Vec::new();
    for parent in places.parents() {
        for (path, name, meta) in within(&parent) {
            if meta.is_dir() && !places.general(&path)
                && let Some(at) = last(&name, &meta)
                && let Some(path) = path.to_str()
            {
                folders.push((at, path.to_owned()));
            }
        }
    }
    folders.sort_by_key(|(at, _)| std::cmp::Reverse(*at));
    let mut loose: Vec<(f64, String)> = Vec::new();
    if places.general(Path::new(folder)) {
        loose.extend(within(Path::new(folder)).filter(|(_, name, meta)| meta.is_file() && last(name, meta).is_some()).map(|(_, name, meta)| (born(&meta).unwrap_or_default(), name)));
    }
    loose.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    Found { folders: folders.into_iter().map(|(_, path)| path).take(MOST).collect(), loose: loose.into_iter().map(|(_, name)| name).take(MOST).collect() }
}

/// Whether anything in those folders was made since `since` (seconds), so that
/// a conversation is worth to be read: also where the disk does not say it.
pub(super) fn since(since: u64, places: &Places) -> bool {
    let from = since as f64 * 1000.0 - CLOCKS;
    places.parents().iter().any(|parent| within(parent).any(|(path, _, meta)| meta.is_dir() && !places.general(&path) && born(&meta).is_none_or(|born| born >= from)))
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Home(PathBuf);

    impl Home {
        fn new(name: &str) -> Self {
            let home = std::env::temp_dir().join(format!("moonship-made-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&home);
            for folder in ["Developer", "Documents", "old"] {
                std::fs::create_dir_all(home.join(folder)).unwrap();
            }
            Self(home.canonicalize().unwrap())
        }

        fn places(&self) -> Places {
            Places::of_test(&self.0, &self.0.join("Developer"))
        }

        fn folder(&self, name: &str) -> String {
            let path = self.0.join(name);
            std::fs::create_dir_all(&path).unwrap();
            path.to_str().unwrap().to_owned()
        }

        fn look(&self, items: &[J], turn: Option<&str>) -> Found {
            look(items, self.0.to_str().unwrap(), turn, &self.places())
        }
    }

    impl Drop for Home {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn now() -> f64 {
        crate::chat::js::now_ms()
    }

    fn turn(id: &str, began: f64, ms: Option<f64>) -> J {
        let turn = J::obj().with("id", id).with("kind", "turn").with("began", began);
        if let Some(ms) = ms { turn.with("ms", ms).with("end", "done") } else { turn }
    }

    fn step(turn: &str, verb: &str, what: &str) -> J {
        J::obj().with("id", what).with("kind", "step").with("turn", turn).with("verb", verb).with("what", what).with("state", "done")
    }

    #[test]
    fn a_folder_counts_that_was_made_in_a_turn_and_is_named_by_it_the_one_worked_in_last_first() {
        let home = Home::new("turn");
        let began = now();
        let (photos, notes) = (home.folder("foto-adlari"), home.folder("Developer/hava durumu"));
        home.folder("somebody-elses");
        home.folder("Documents/letters");
        home.folder(".hidden");
        std::fs::write(home.0.join("rename_photos.py"), "a").unwrap();
        std::fs::write(home.0.join("not-named.txt"), "a").unwrap();
        let items = [
            turn("t1", began, Some(10_000.0)),
            step("t1", "run", "mkdir -p foto-adlari && cd foto-adlari && git init"),
            step("t1", "run", r"mkdir ~/Developer/hava\ durumu Documents/letters .hidden"),
            step("t1", "edit", "rename_photos.py"),
            step("t1", "read", "somebody-elses/a.txt"),
            step("t1", "edit", "foto-adlari/app.py"),
        ];
        let found = home.look(&items, None);
        assert_eq!((found.folders, found.loose), (vec![photos.clone(), notes.clone()], vec!["rename_photos.py".to_owned()]));
        // Worked in again, it is the first.
        let later = [&items[..], &[turn("t2", began + 20_000.0, None), step("t2", "edit", "~/Developer/hava durumu/a.py")]].concat();
        assert_eq!(home.look(&later, None).folders, [notes, photos]);
        // The later turn made none.
        assert_eq!(home.look(&later, Some("t2")), Found::default());
        assert_eq!(home.look(&later, Some("t1")).folders.len(), 2);
    }

    #[test]
    fn a_folder_that_was_there_before_or_came_between_two_turns_is_none_of_its() {
        let home = Home::new("before");
        let there = home.folder("orbit");
        let after = now() + 60_000.0;
        let items = [turn("t1", after, None), step("t1", "run", "cd orbit && git clone x orbit"), step("t1", "edit", "orbit/a.py")];
        assert_eq!(home.look(&items, None), Found::default());
        assert!(Path::new(&there).is_dir());
        // Made while a command went on in the background after its turn.
        let before = [turn("t1", now() - 60_000.0, Some(1000.0)), step("t1", "run", "npx create-app orbit").with("began", now() - 60_000.0).with("ms", 90_000.0)];
        assert_eq!(home.look(&before, None).folders, [there]);
    }

    /// Where nobody can say when, only a step that makes it does.
    #[test]
    fn without_times_a_folder_is_made_by_the_command_that_says_so() {
        let made = |verb: &str, what: &str, state: &str| {
            let items = [step("", verb, what).with("state", state)];
            steps(&items)[0].made("orbit", None)
        };
        assert!(made("run", "mkdir orbit", "done") && made("run", "git clone https://example.com/a/orbit", "done") && made("run", "cargo new orbit", "done"));
        assert!(!made("run", "mkdir orbit", "failed") && !made("run", "ls orbit", "done") && !made("edit", "orbit/new.py", "done"));
        // Its name alone is meant, not one that has it in it.
        for other in ["mkdir orbit-2", "mkdir my.orbit", "mkdir orbits", "mkdir orbit.old"] {
            assert!(!made("run", other, "done"), "{other}");
        }
        assert!(made("run", r#"python3 -c "import os; os.makedirs('orbit')"; mkdir -p x"#, "done"));
    }

    #[test]
    fn a_conversation_is_read_only_where_a_folder_came_since() {
        let home = Home::new("since");
        let seconds = (now() / 1000.0) as u64;
        assert!(since(seconds.saturating_sub(60), &home.places()));
        assert!(!since(seconds + 60, &home.places()) || std::fs::metadata(&home.0).unwrap().created().is_err());
    }
}
