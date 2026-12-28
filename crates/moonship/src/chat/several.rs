//! The Git repositories of a project as a conversation has them: the one its
//! folder lies in first, then the others. A turn's files are kept, counted
//! and taken back in each, and told in the turn's `checkpoint`: the first's
//! as ever, those of the others in `others` (docs/chat.md). Of a project with
//! one repository nothing here is asked, and nothing is said of it.

use super::checkpoint::Restored;
use super::js::J;
use super::turns::Way;
use crate::projects::repositories::Of;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// A repository of the project a conversation is in.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Place {
    /// As the project's list has it; empty where that has none for it.
    pub id: String,
    /// What a person reads.
    pub name: String,
    pub folder: PathBuf,
}

impl Place {
    /// As an item names it.
    pub fn json(&self) -> J {
        J::obj().with("id", self.id.as_str()).with("name", self.name.as_str()).with("folder", self.folder.display().to_string())
    }

    /// The one `told` is of: none where the project had one repository then.
    pub fn of(told: &J) -> Option<Place> {
        let folder = told.str("folder").filter(|folder| folder.starts_with('/'))?;
        let text = |key: &str| told.str(key).unwrap_or_default().to_owned();
        Some(Place { id: text("id"), name: text("name"), folder: PathBuf::from(folder) })
    }

    /// What its notes are told apart by.
    pub fn key(&self) -> &str {
        if self.id.is_empty() { &self.name } else { &self.id }
    }

    /// `path` of it as the conversation says it, beside those of the others.
    pub fn path(&self, path: &str) -> String {
        format!("{}/{path}", self.name)
    }

    /// Whether `folder` is in it, and in no repository inside it.
    pub fn holds(&self, folder: &Path) -> bool {
        folder.starts_with(&self.folder) && !folder.ancestors().take_while(|at| *at != self.folder).any(|at| at.join(".git").symlink_metadata().is_ok())
    }
}

/// Why the files of a turn cannot go back, as its checkpoint `told` says why
/// of the first repository, with its name where the project has several.
pub fn not_back(told: &J, why: &str) -> String {
    format!("The files cannot be taken back{}: {why}", told.str("name").map(|name| format!(" in {name}")).unwrap_or_default())
}

/// `why`, as it is said behind the name of a repository: what is said of
/// "this folder" is said of it.
pub fn of_it(why: &str) -> String {
    match why.strip_prefix("This folder") {
        Some(rest) => rest.strip_prefix("'s").map_or_else(|| format!("it{rest}"), |rest| format!("its{rest}")),
        None => why.replacen(" in this folder", " in it", 1),
    }
}

/// The project `folder` is of, with those of its repositories that are there:
/// none where the one that folder lies in is all it has.
#[cfg_attr(test, allow(unreachable_code, unused_variables))]
pub fn project(folder: &Path) -> Option<Of> {
    // No unit test reads what this computer has: it says it itself.
    #[cfg(test)]
    return tests::TOLD.with(|told| tests::project(&told.lock().unwrap()));
    let text = folder.to_str().filter(|text| text.starts_with('/'))?;
    let mut project = crate::projects::repositories::of(text);
    if !project.several() {
        return None;
    }
    project.repositories.retain(|one| Path::new(&one.folder).is_dir());
    Some(project)
}

/// The repositories of the project `folder` is of, as far as they are there:
/// the one `folder` lies in first, else the first that the project has. None
/// where the project's one repository is all there is.
pub fn of(folder: &Path) -> Vec<Place> {
    project(folder).map_or_else(Vec::new, |project| of_project(project, folder))
}

/// Those of `project`, for a conversation in `folder`: none where that is in
/// a checkout which is none of them. Its files are its own then, and going
/// back in it touches no repository that it is not in.
pub fn of_project(project: Of, folder: &Path) -> Vec<Place> {
    if project.apart(folder) {
        return Vec::new();
    }
    let all = project.repositories.into_iter().map(|one| Place { id: one.id, name: one.name, folder: one.folder.into() });
    first(folder, all.collect())
}

/// `all` with the one `folder` lies in before the others.
fn first(folder: &Path, mut all: Vec<Place>) -> Vec<Place> {
    let own = (0..all.len()).filter(|&at| folder.starts_with(&all[at].folder)).max_by_key(|&at| all[at].folder.as_os_str().len());
    if let Some(own) = own {
        let own = all.remove(own);
        all.insert(0, own);
    }
    all
}

/// How the repositories of a conversation in `folder` are asked for on
/// another thread, each time as they are then.
pub fn reader(folder: &Path) -> impl Fn() -> Vec<Place> + Send + 'static {
    let folder = folder.to_owned();
    #[cfg(test)]
    let told = tests::TOLD.with(std::sync::Arc::clone);
    move || {
        #[cfg(test)]
        return tests::project(&told.lock().unwrap()).map_or_else(Vec::new, |project| of_project(project, &folder));
        #[cfg(not(test))]
        of(&folder)
    }
}

/// How many repositories are at work at once: Git reads the disk for each.
const AT_ONCE: usize = 4;

/// Does `what` for each of `all`, up to four side by side, and tells what
/// came of each in their order. A thread that cannot begin is done without:
/// this one works along.
pub fn each<T: Send, R: Send>(all: Vec<T>, what: impl Fn(T) -> R + Sync) -> Vec<R> {
    let count = all.len();
    let waiting = Mutex::new(all.into_iter().enumerate());
    let done = Mutex::new(Vec::with_capacity(count));
    let work = || {
        loop {
            let next = waiting.lock().unwrap_or_else(|held| held.into_inner()).next();
            let Some((at, one)) = next else { return };
            let came = what(one);
            done.lock().unwrap_or_else(|held| held.into_inner()).push((at, came));
        }
    };
    std::thread::scope(|scope| {
        for _ in 1..count.min(AT_ONCE) {
            let _ = std::thread::Builder::new().name("chat-repositories".into()).spawn_scoped(scope, work);
        }
        work();
    });
    let mut done = done.into_inner().unwrap_or_else(|held| held.into_inner());
    done.sort_by_key(|(at, _)| *at);
    done.into_iter().map(|(_, came)| came).collect()
}

/// "web", "web and server", "web, server and docs".
pub fn named<'a>(names: impl IntoIterator<Item = &'a str>) -> String {
    let names: Vec<&str> = names.into_iter().collect();
    match names.split_last() {
        None => String::new(),
        Some((last, [])) => (*last).to_owned(),
        Some((last, others)) => format!("{} and {last}", others.join(", ")),
    }
}

/// What the item of a turn, or of a repository in it, tells of the others.
pub fn others(turn: &J) -> &[J] {
    turn.get(super::talk::CHECKPOINT).unwrap_or(turn).arr("others")
}

/// What the turn of `item` changed in every repository it tells of: files,
/// lines added and lines removed, each as far as it was counted.
pub fn sums(item: &J) -> [Option<u64>; 3] {
    let count = |of: &J, key: &str| of.num(key).filter(|n| n.is_finite() && *n >= 0.0).map(|n| n as u64);
    ["files", "add", "del"].map(|key| std::iter::once(item).chain(others(item)).filter_map(|of| count(of, key)).reduce(|a, b| a.saturating_add(b)))
}

/// How many files the turn of `item` changed: not known where it counted
/// none and one of the repositories could not be looked at.
pub fn files(item: &J) -> Option<u64> {
    let whole = std::iter::once(item).chain(others(item)).all(|of| of.num("files").is_some());
    sums(item)[0].filter(|files| *files > 0 || whole)
}

/// The names of the repositories the turn of `item` changed files in, where
/// it tells of several.
pub fn changed_in(item: &J) -> Option<String> {
    let others = others(item);
    let first = item.get(super::talk::CHECKPOINT).filter(|_| !others.is_empty()).map(|told| (told, item));
    let all = first.into_iter().chain(others.iter().map(|told| (told, told)));
    let names: Vec<&str> = all.filter(|(_, count)| count.num("files").is_some_and(|files| files > 0.0)).filter_map(|(told, _)| told.str("name")).collect();
    (!names.is_empty()).then(|| named(names))
}

/// The files the turn of `item` names, each as a path in its repository, and
/// behind that one's name where it tells of several.
pub fn files_named(item: &J) -> Vec<String> {
    let others = others(item);
    let own = item.get(super::talk::CHECKPOINT).filter(|_| !others.is_empty()).and_then(|told| told.str("name"));
    let all = std::iter::once((own, item)).chain(others.iter().map(|told| (told.str("name"), told)));
    let paths = |(name, of): (Option<&str>, &J)| of.arr("named").iter().filter_map(|file| file.str("path")).map(|path| name.map_or_else(|| path.to_owned(), |name| format!("{name}/{path}"))).collect::<Vec<_>>();
    all.flat_map(paths).collect()
}

/// What taking files back did in each repository, as they were asked: no
/// place is told of the only one a project has.
#[derive(Clone, Debug, Default)]
pub struct Backs(pub Vec<(Option<Place>, Restored)>);

impl Backs {
    /// All of it as one, each path as the conversation says it. What one says
    /// of another inside it that is among these or the `others`, which stay,
    /// is left out: that is said of its own.
    pub fn joined(&self, others: &[&Place]) -> Restored {
        if let [(None, one)] = self.0.as_slice() {
            return one.clone();
        }
        let known: Vec<&Place> = self.0.iter().filter_map(|(place, _)| place.as_ref()).chain(others.iter().copied()).collect();
        let mut all = Restored::default();
        for (place, one) in &self.0 {
            let own = |path: &String| !place.as_ref().is_some_and(|place| path.ends_with('/') && known.iter().any(|other| other.folder == place.folder.join(path)));
            let paths = |paths: &[String]| paths.iter().filter(|path| own(path)).map(|path| place.as_ref().map_or_else(|| path.clone(), |place| place.path(path))).collect::<Vec<_>>();
            all.changed += one.changed;
            all.new_left |= one.new_left;
            all.kept_as_they_are.extend(paths(&one.kept_as_they_are));
            all.failed.extend(paths(&one.failed));
            all.left_out.extend(paths(&one.left_out));
            all.unnamed.extend(paths(&one.unnamed));
            all.changed_since.extend(paths(&one.changed_since));
            all.gone.extend(paths(&one.gone));
        }
        all
    }

    /// How each goes back to what it was just before.
    pub fn again(&self) -> Vec<Way> {
        self.0.iter().map(|(place, one)| Way { place: place.clone(), to: one.before.tree.clone(), from: one.to.clone(), works: Vec::new() }).collect()
    }

    /// The names of those `which` holds for; none where there are none to
    /// tell apart.
    pub fn names(&self, which: impl Fn(&Restored) -> bool) -> Option<String> {
        let names: Vec<&str> = self.0.iter().filter(|(_, one)| which(one)).filter_map(|(place, _)| Some(place.as_ref()?.name.as_str())).collect();
        (!names.is_empty()).then(|| named(names))
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::projects::repositories::Repository;
    use std::sync::Arc;

    thread_local! {
        /// The repositories a test says its project has, for what it begins
        /// on its thread: none, as in a project with one, until it does.
        pub(crate) static TOLD: Arc<Mutex<Vec<Place>>> = Arc::default();
    }

    /// The project that has these, as it is told of one folder of theirs.
    pub(crate) fn project(all: &[Place]) -> Option<Of> {
        let one = |place: &Place| Repository { id: place.id.clone(), name: place.name.clone(), at: String::new(), folder: place.folder.display().to_string(), source: place.folder.display().to_string() };
        let root = all.first()?.folder.display().to_string();
        Some(Of { start: root.clone(), root, place: String::new(), repositories: all.iter().map(one).collect() })
    }

    pub(crate) fn place(id: &str, name: &str, folder: &Path) -> Place {
        Place { id: id.into(), name: name.into(), folder: folder.to_owned() }
    }

    /// Says from here on which repositories the test's project has.
    pub(crate) fn tell(all: &[Place]) {
        TOLD.with(|told| *told.lock().unwrap() = all.to_vec());
    }

    #[test]
    fn a_reason_behind_the_name_of_a_repository_is_said_of_it() {
        for (of_a_folder, said) in [
            ("This folder is in a partial clone.", "it is in a partial clone."),
            ("This folder's Git is too old.", "its Git is too old."),
            ("another agent worked in this folder at the same time.", "another agent worked in it at the same time."),
            ("Git could not keep the files.", "Git could not keep the files."),
        ] {
            assert_eq!(of_it(of_a_folder), said);
        }
        let told = |name: &str| not_back(&J::parse(name).unwrap(), "another agent worked in it at the same time.");
        assert_eq!(told(r#"{"name":"web"}"#), "The files cannot be taken back in web: another agent worked in it at the same time.");
        assert_eq!(told("{}"), "The files cannot be taken back: another agent worked in it at the same time.");
    }

    #[test]
    fn the_repository_a_conversation_is_in_comes_first_and_the_others_as_the_project_lists_them() {
        let all = ["/dev/acme/api", "/dev/acme/web", "/dev/acme/web/engine"].map(|folder| place(folder, folder.rsplit('/').next().unwrap(), Path::new(folder)));
        let names = |folder: &str| first(Path::new(folder), all.to_vec()).into_iter().map(|place| place.name).collect::<Vec<_>>();
        // Above them all, as an agent of a folder without Git starts.
        assert_eq!(names("/dev/acme"), ["api", "web", "engine"]);
        assert_eq!(names("/dev/acme/web/src"), ["web", "api", "engine"]);
        // In one inside another: the inner one's.
        assert_eq!(names("/dev/acme/web/engine/src"), ["engine", "api", "web"]);
        assert_eq!(names("/dev/acme/web-old"), ["api", "web", "engine"]);
    }

    #[test]
    fn each_is_done_once_and_told_in_its_order_four_at_a_time() {
        use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
        let (now, most) = (AtomicUsize::new(0), AtomicUsize::new(0));
        let came = each((0..9).collect(), |n: u64| {
            most.fetch_max(now.fetch_add(1, SeqCst) + 1, SeqCst);
            std::thread::sleep(std::time::Duration::from_millis(20 - 2 * n));
            now.fetch_sub(1, SeqCst);
            n * 10
        });
        assert_eq!(came, (0..9).map(|n| n * 10).collect::<Vec<_>>());
        assert!((2..=AT_ONCE).contains(&most.load(SeqCst)), "{most:?}");
        assert_eq!(each(Vec::<u8>::new(), |n| n), []);
    }

    #[test]
    fn names_are_told_as_a_person_says_them() {
        assert_eq!([named([]), named(["web"]), named(["web", "server"]), named(["web", "server", "docs"])], ["", "web", "web and server", "web, server and docs"]);
    }

    #[test]
    fn a_turns_counts_are_the_sum_of_every_repository_it_tells_of() {
        let item = |text: &str| J::parse(text).unwrap();
        let one = item(r#"{"id":"t1","kind":"turn","files":2,"add":3,"del":1,"checkpoint":{"before":"aa","after":"bb"}}"#);
        assert_eq!((sums(&one), files(&one), changed_in(&one)), ([Some(2), Some(3), Some(1)], Some(2), None));
        let running = item(r#"{"id":"t1","kind":"turn"}"#);
        assert_eq!((sums(&running), files(&running), changed_in(&running)), ([None; 3], None, None));
        let both = item(r#"{"id":"t1","kind":"turn","files":2,"add":3,"del":1,"checkpoint":{"id":"a","name":"web","folder":"/dev/web","others":[{"id":"b","name":"server","folder":"/dev/server","files":4,"add":48,"del":8},{"id":"c","name":"docs","folder":"/dev/docs","files":0,"add":0,"del":0}]}}"#);
        assert_eq!((sums(&both), files(&both), changed_in(&both).as_deref()), ([Some(6), Some(51), Some(9)], Some(6), Some("web and server")));
        // One that could not be looked at may have changed.
        let unsure = item(r#"{"id":"t1","kind":"turn","files":0,"add":0,"del":0,"checkpoint":{"id":"a","name":"web","folder":"/dev/web","others":[{"id":"b","name":"server","folder":"/dev/server","why":"Git could not keep the files."}]}}"#);
        assert_eq!((sums(&unsure)[0], files(&unsure), changed_in(&unsure)), (Some(0), None, None));
    }

    #[test]
    fn what_was_taken_back_in_several_is_told_as_one_with_the_name_of_each_before_its_paths() {
        let (web, server) = (place("a", "web", Path::new("/dev/web")), place("b", "server", Path::new("/dev/server")));
        let engine = place("c", "engine", Path::new("/dev/web/engine"));
        let paths = |all: &[&str]| all.iter().map(|path| (*path).to_owned()).collect::<Vec<_>>();
        let one = Restored { changed: 2, left_out: paths(&["engine/", "clone/", "big.bin"]), failed: paths(&["a.rs"]), ..Restored::default() };
        let other = Restored { changed: 1, new_left: true, kept_as_they_are: paths(&["b.rs"]), ..Restored::default() };
        let alone = Backs(vec![(None, one.clone())]);
        assert_eq!((alone.joined(&[]), alone.names(|_| true)), (one.clone(), None));
        let both = Backs(vec![(Some(web), one), (Some(server), other)]);
        let all = both.joined(&[&engine]);
        assert_eq!((all.changed, all.new_left, all.failed, all.kept_as_they_are), (3, true, paths(&["web/a.rs"]), paths(&["server/b.rs"])));
        // The project has the one inside, of which its own part tells.
        assert_eq!(all.left_out, ["web/clone/", "web/big.bin"]);
        assert_eq!((both.names(|_| true).as_deref(), both.names(|one| one.new_left).as_deref()), (Some("web and server"), Some("server")));
    }
}
