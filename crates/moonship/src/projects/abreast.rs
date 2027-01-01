//! Several agents on one task (0.52): new work that was given to more than
//! one at once, each in a workspace of its own on a branch of its own. Which
//! of them belong together is kept beside the projects' own file, by their
//! folders: a worktree has its own for as long as it is there. A person
//! compares what came of them and keeps one, and the others are proposed by
//! Clean Up from then on, or keeps them all; nothing of them is deleted by
//! itself.
use super::cleanup::{self, Row};
use super::tools::{each, git};
use crate::chat::js::J;
use crate::review::workspaces::making::{self, Turn};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Said of a workspace that nobody else was given the task of.
const ALONE: &str = "No other agent was started on this.";
const UNKEPT: &str = "Moonship could not keep which agents work on one task.";
/// The most agents of one task: more are compared by nobody.
pub(crate) const MOST: usize = 4;
/// How long another that writes the file is waited for.
const PATIENCE: Duration = Duration::from_secs(5);
/// How long it is known where those of a task begin, before one of them has
/// a folder, in seconds: they are asked for within a moment.
const BEFORE: u64 = 3600;

/// Those that were given one task.
#[derive(Clone, Debug, Default, PartialEq)]
struct Set {
    /// What whoever started them calls it.
    key: String,
    /// The folders of their workspaces, in the order they were made.
    folders: Vec<String>,
    /// The one a person kept in place of the others, by its folder and what
    /// it was called: the others say so also once it is merged and gone.
    kept: Option<(String, String)>,
    /// They stay, each for itself.
    apart: bool,
    /// Where each of its branches begins.
    from: Vec<Start>,
    /// When the first of them was asked for, in seconds since 1970.
    at: u64,
}

/// Where the branches of one task begin in a repository.
#[derive(Clone, Debug, Default, PartialEq)]
struct Start {
    /// The folder Git keeps the repository in, and the branch by its name.
    of: String,
    head: String,
    /// How it was found, as a creation tells it.
    status: &'static str,
}

impl Set {
    /// Whether nobody chose among them yet.
    fn open(&self) -> bool {
        self.kept.is_none() && !self.apart
    }
}

/// All of this computer's.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Abreast(Vec<Set>);

/// Whether `key` can name those of one task: letters and digits, as a window
/// makes them.
pub(crate) fn key_ok(key: &str) -> bool {
    (8..=64).contains(&key.len()) && key.bytes().all(|c| c.is_ascii_alphanumeric())
}

/// Whether `head` is the whole name of a commit.
fn commit_ok(head: &str) -> bool {
    matches!(head.len(), 40 | 64) && head.bytes().all(|c| c.is_ascii_hexdigit())
}

fn path() -> Option<PathBuf> {
    let mut name = crate::restore::path()?.into_os_string();
    name.push(".projects.abreast");
    Some(name.into())
}

/// What is kept: nothing where the file is not there or does not read.
pub(super) fn load() -> Abreast {
    let bytes = path().and_then(|path| super::catalog::read_private(&path, 1 << 20).ok().flatten()).unwrap_or_default();
    std::str::from_utf8(&bytes).map(Abreast::read).unwrap_or_default()
}

/// Changes what is kept, as the only one that does so now.
fn change<T>(with: impl FnOnce(&mut Abreast) -> Result<T, String>) -> Result<T, String> {
    let path = path().ok_or(UNKEPT)?;
    let folder = path.parent().ok_or(UNKEPT)?;
    let _turn = Turn::at(folder, Instant::now() + PATIENCE).ok_or(UNKEPT)?;
    let mut all = load();
    let said = with(&mut all)?;
    all.without_gone(|folder| Path::new(folder).is_dir(), now());
    crate::restore::write(&path, all.text().as_bytes()).map_err(|_| UNKEPT.to_owned())?;
    Ok(said)
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| since.as_secs())
}

/// Where the branch of a workspace begins that is made in the repository of
/// the checkout at `dir` for the task of `key`: at the commit the first of
/// them began at there, so that all of them have the same before them.
/// Asked for at once, each would `ask` for the newest of its `base` by
/// itself, and one that asks while another does is told what was known
/// before. `head` is that commit then, and how it was found is answered.
pub(crate) fn begin(key: &str, dir: &Path, base: &str, head: &mut String, ask: impl FnOnce(&mut String) -> &'static str) -> &'static str {
    let Some(common) = making::common(dir) else { return ask(head) };
    // One at a time in a repository, as they are made.
    let _turn = Turn::at(&common, Instant::now() + making::PATIENCE);
    let of = format!("{} {base}", common.display());
    let there = |head: &str| git(dir, &["cat-file", "-e", &format!("{head}^{{commit}}")], Duration::from_secs(5)).is_some();
    if let Some(from) = load().begins(key, &of).filter(|from| there(&from.head)) {
        *head = from.head.clone();
        return from.status;
    }
    let status = ask(head);
    // Not kept, it begins there all the same: only the next may not.
    let _ = change(|all| {
        all.begin(key, Start { of, head: head.clone(), status }, now());
        Ok(())
    });
    status
}

/// Notes that the workspace in `folder` was made for the task of `key`.
pub(crate) fn note(key: &str, folder: &str) -> Result<(), String> {
    change(|all| {
        all.add(key, folder);
        Ok(())
    })
}

impl Abreast {
    fn read(text: &str) -> Self {
        let all = J::parse(text).unwrap_or_default();
        let set = |set: &J| {
            let folders: Vec<String> = set.arr("folders").iter().filter_map(J::as_str).map(str::to_owned).collect();
            let kept = set.get("kept").and_then(|kept| Some((kept.str("folder")?.to_owned(), kept.str("name")?.to_owned())));
            let from = |from: &J| {
                let status = ["local", "fetched", "cached"].into_iter().find(|status| from.str("status") == Some(*status))?;
                Some(Start { of: from.str("of")?.to_owned(), head: from.str("head").filter(|head| commit_ok(head))?.to_owned(), status })
            };
            Some(Set {
                key: set.str("key").filter(|key| key_ok(key))?.to_owned(),
                folders,
                kept,
                apart: set.flag("apart"),
                from: set.arr("from").iter().filter_map(from).collect(),
                at: set.num("at").map_or(0, |at| at as u64),
            })
        };
        Self(all.arr("sets").iter().filter_map(set).collect())
    }

    fn text(&self) -> String {
        let set = |set: &Set| {
            let mut told = J::obj().with("key", set.key.as_str()).with("folders", J::Arr(set.folders.iter().map(|folder| folder.as_str().into()).collect()));
            if let Some((folder, name)) = &set.kept {
                told.set("kept", J::obj().with("folder", folder.as_str()).with("name", name.as_str()));
            }
            if set.apart {
                told.set("apart", true);
            }
            let from = |from: &Start| J::obj().with("of", from.of.as_str()).with("head", from.head.as_str()).with("status", from.status);
            told.with("from", J::Arr(set.from.iter().map(from).collect())).with("at", set.at)
        };
        J::obj().with("version", 1u64).with("sets", J::Arr(self.0.iter().map(set).collect())).text() + "\n"
    }

    /// Puts the workspace in `folder` among those of `key`. The folder may
    /// have been that of another before, which is gone then.
    fn add(&mut self, key: &str, folder: &str) {
        for set in &mut self.0 {
            set.folders.retain(|one| one != folder);
        }
        self.set(key).folders.push(folder.to_owned());
    }

    /// Those of `key`, of whom this may be the first that is heard.
    fn set(&mut self, key: &str) -> &mut Set {
        let at = self.0.iter().position(|set| set.key == key).unwrap_or_else(|| {
            self.0.push(Set { key: key.to_owned(), ..Set::default() });
            self.0.len() - 1
        });
        &mut self.0[at]
    }

    /// Where the branches of `key` begin in this repository, of this base.
    fn begins(&self, key: &str, of: &str) -> Option<&Start> {
        self.0.iter().find(|set| set.key == key)?.from.iter().find(|from| from.of == of)
    }

    /// Notes where they begin there.
    fn begin(&mut self, key: &str, from: Start, now: u64) {
        let set = self.set(key);
        set.from.retain(|one| one.of != from.of);
        set.from.push(from);
        set.at = now;
    }

    /// Forgets the workspaces that are gone, and with the last of them what
    /// they were made for. One that is `there` alone may be the first of
    /// several, and where none is yet, the first is being made.
    fn without_gone(&mut self, there: impl Fn(&str) -> bool, now: u64) {
        for set in &mut self.0 {
            set.folders.retain(|folder| there(folder));
        }
        self.0.retain(|set| !set.folders.is_empty() || !set.from.is_empty() && now.saturating_sub(set.at) < BEFORE);
    }

    fn of(&self, folder: &str) -> Option<&Set> {
        self.0.iter().find(|set| set.folders.iter().any(|one| one == folder))
    }

    /// What the list says of the workspace in `folder`, until a person chose
    /// among those of its task.
    pub fn row(&self, folder: &str) -> String {
        self.of(folder).filter(|set| set.open()).map(|set| format!(r#","abreast":"{}""#, set.key)).unwrap_or_default()
    }

    /// The one that was kept in place of that in `folder`: its own folder,
    /// and what it was called then.
    pub fn kept_instead(&self, folder: &str) -> Option<(&str, &str)> {
        self.of(folder)?.kept.as_ref().filter(|(kept, _)| kept != folder).map(|(kept, name)| (kept.as_str(), name.as_str()))
    }
}

/// `projects abreast ID`: who else was given the task of workspace `id`, with
/// what each changed since its branch began; and what a person chose among
/// them: `keep` this one, all of them `apart`, or neither any more, `again`.
pub(super) fn answer(core: &mut UnixStream, id: &str, choice: Option<&str>) -> Result<String, String> {
    let listing = super::exchange(core, false, &["list"])?;
    // Also where another one has the same folder: what is in it is the same.
    let rows = cleanup::every(&listing);
    let own = rows.iter().find(|row| row.id == id).ok_or(ALONE)?;
    let set = load().of(&own.folder).cloned().ok_or(ALONE)?;
    let theirs: Vec<&Row> = set.folders.iter().filter_map(|folder| rows.iter().find(|row| row.folder == *folder)).collect();
    if let Some(choice) = choice {
        if theirs.len() < 2 && choice != "again" {
            return Err(ALONE.into());
        }
        change(|all| {
            let set = all.0.iter_mut().find(|one| one.key == set.key).ok_or(ALONE)?;
            (set.kept, set.apart) = ((choice == "keep").then(|| (own.folder.clone(), own.name.clone())), choice == "apart");
            Ok(())
        })?;
        // Every window and phone reads the list again; a Core that knows no
        // such word has it read when something else changes.
        let _ = super::exchange(core, false, &["list-changed"]);
        let others = theirs.iter().filter(|row| row.folder != own.folder).map(|row| row.id.as_str().into()).collect();
        return Ok(J::obj().with("version", 1u64).with("others", J::Arr(others)).text());
    }
    let told = each(&theirs, |row| {
        let told = J::obj().with("id", row.id.as_str()).with("name", row.name.as_str()).with("folder", row.folder.as_str()).with("branch", row.branch.as_str());
        match changed(row) {
            Some((added, removed, files)) => told.with("added", added as u64).with("removed", removed as u64).with("files", files as u64),
            None => told,
        }
    });
    let kept = set.kept.as_ref().and_then(|(kept, _)| theirs.iter().find(|row| row.folder == *kept));
    let told = J::obj().with("version", 1u64).with("workspaces", J::Arr(told));
    Ok(match kept {
        Some(kept) => told.with("kept", kept.id.as_str()),
        None => told,
    }
    .text())
}

/// How many lines came and went in a workspace since its branch began, in all
/// its repositories, and in how many files: none where one of them cannot
/// tell, as where another branch is checked out there.
fn changed(row: &Row) -> Option<(usize, usize, usize)> {
    let mut all = (0, 0, 0);
    for part in &row.parts {
        let key = format!("branch.{}.moonshipStart", part.branch);
        let start = git(Path::new(&part.source), &["config", "--local", "--get", &key], Duration::from_secs(5)).filter(|_| !part.branch.is_empty())?;
        let (added, removed, files) = crate::review::changed_since(&part.folder, start.trim()).ok()?;
        all = (all.0 + added, all.1 + removed, all.2 + files);
    }
    Some(all)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn those_of_one_task_are_told_as_such_until_one_or_all_of_them_were_kept() {
        let mut all = Abreast::default();
        for folder in ["/w/a", "/w/b", "/w/c"] {
            all.add("k0123456", folder);
        }
        all.add("other0123", "/w/d");
        assert_eq!(all.row("/w/b"), r#","abreast":"k0123456""#);
        assert_eq!((all.row("/w/d"), all.row("/w/e")), (r#","abreast":"other0123""#.to_owned(), String::new()));
        assert_eq!(all.kept_instead("/w/b"), None);
        all.0[0].kept = Some(("/w/b".into(), "Login · Codex".into()));
        assert_eq!(all.row("/w/b") + &all.row("/w/a"), "");
        assert_eq!((all.kept_instead("/w/a"), all.kept_instead("/w/b"), all.kept_instead("/w/d")), (Some(("/w/b", "Login · Codex")), None, None));
        // As it is kept in its file.
        assert_eq!(Abreast::read(&all.text()), all);
        (all.0[0].kept, all.0[0].apart) = (None, true);
        assert_eq!(all.row("/w/a"), "");
        assert_eq!(all.kept_instead("/w/a"), None);
        assert_eq!(Abreast::read(&all.text()), all);
    }

    #[test]
    fn a_workspace_that_is_gone_is_among_no_others_nor_is_a_new_one_in_its_folder() {
        let mut all = Abreast::default();
        for folder in ["/w/a", "/w/b"] {
            all.add("k0123456", folder);
        }
        all.0[0].kept = Some(("/w/a".into(), "Login · Codex".into()));
        // What was kept is merged and gone: the other was not kept all the
        // same.
        all.without_gone(|folder| folder != "/w/a", 0);
        assert_eq!((all.row("/w/b"), all.kept_instead("/w/b")), (String::new(), Some(("/w/a", "Login · Codex"))));
        // The next that is made in its folder is another piece of work.
        all.add("other0123", "/w/a");
        assert_eq!(all.row("/w/a"), r#","abreast":"other0123""#);
        assert_eq!(all.kept_instead("/w/a"), None);
        all.without_gone(|folder| folder != "/w/b", 0);
        assert_eq!(all.0.len(), 1, "with the last of them it is forgotten");
        assert_eq!(all.row("/w/a"), r#","abreast":"other0123""#);
    }

    #[test]
    fn where_the_first_of_a_task_begins_is_known_before_it_has_a_folder_and_as_long_as_one_is_there() {
        let from = |of: &str, head: char, status| Start { of: of.into(), head: head.to_string().repeat(40), status };
        let mut all = Abreast::default();
        all.begin("k0123456", from("/o/.git origin/main", 'a', "fetched"), 1000);
        assert_eq!(all.begins("k0123456", "/o/.git origin/main"), Some(&from("/o/.git origin/main", 'a', "fetched")));
        // Not for another task, nor of another branch.
        assert_eq!((all.begins("other0123", "/o/.git origin/main"), all.begins("k0123456", "/o/.git main")), (None, None));
        assert_eq!(Abreast::read(&all.text()), all);
        assert_eq!(all.row("/w/a"), "");
        // None was made in an hour: it is forgotten.
        let mut later = all.clone();
        later.without_gone(|_| true, 1000 + BEFORE - 1);
        assert_eq!(later, all);
        later.without_gone(|_| true, 1000 + BEFORE);
        assert_eq!(later, Abreast::default());
        // With one there the next begins where it did, however late.
        all.add("k0123456", "/w/a");
        all.without_gone(|_| true, 1_000_000);
        assert_eq!(all.begins("k0123456", "/o/.git origin/main").map(|from| from.status), Some("fetched"));
        all.without_gone(|_| false, 1_000_000);
        assert_eq!(all, Abreast::default());
    }

    /// As 0.52.0 wrote it.
    #[test]
    fn works_that_0_52_began_beside_each_other_are_so_still() {
        let kept = Abreast::read("{\"version\":1,\"sets\":[{\"key\":\"abcd1234\",\"folders\":[\"/work/app\",\"/work/test\"],\"from\":[],\"at\":5}]}\n");
        assert!(kept.row("/work/app").contains("abcd1234"));
    }

    #[test]
    fn what_does_not_read_is_nobody_abreast() {
        for text in ["", "{", "[]", r#"{"version":1}"#, r#"{"version":1,"sets":[{"folders":["/w/a"]},{"key":"no key","folders":["/w/a"]}]}"#] {
            assert_eq!(Abreast::read(text), Abreast::default(), "{text}");
        }
        let read = Abreast::read(r#"{"version":1,"sets":[{"key":"k0123456","folders":["/w/a",7],"kept":"/w/z","from":[{"of":"/o/.git main","head":"main","status":"local"}]}]}"#);
        assert_eq!(read.0, [Set { key: "k0123456".into(), folders: vec!["/w/a".into()], ..Set::default() }]);
        assert!(key_ok("k0123456") && !key_ok("k012") && !key_ok("k012-456") && !key_ok(&"k".repeat(65)));
    }
}
