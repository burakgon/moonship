//! What this computer offers whoever starts work on it (0.50): where a new
//! project goes and where the last ones went, the folders that are no project
//! yet, and what stands at a folder before anything is made there. Whoever asks
//! draws a page by it, so that it is answered at once: of a folder its files
//! are read, and no program is started for it.
use super::address::{self, place};
use super::general::{General, everyday};
use super::settings::Store;
use super::tools::{expand, gh};
use super::{checkout, resuming};
use crate::chat::js::J;
use std::collections::{BTreeMap, BTreeSet};
use std::os::unix::net::UnixStream;
use std::path::{Component, Path, PathBuf};
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// How many folders are told that are no project yet.
const MOST: usize = 500;
/// How many names beside projects are looked at for them.
const NAMES: usize = 5000;
/// So long the folders are looked through: what no time is left for is told
/// without what was not read.
const WAIT: Duration = Duration::from_millis(1500);
/// How many other remotes of a repository are told.
const OTHERS: usize = 16;

/// The repository in `folder` by its addresses: its origin's, and those of its
/// other remotes that are another. Where none is called `origin` the only one
/// is it, as in a clone that was told another name for it.
pub(super) fn addresses(folder: &str) -> (Option<String>, Vec<String>) {
    let remotes = checkout::remotes(folder);
    let origin = remotes.iter().find(|(name, _)| name == "origin").or(remotes.first().filter(|_| remotes.len() == 1));
    let origin = origin.and_then(|(_, url)| place(url)).map(|place| place.origin());
    let mut others: Vec<String> = Vec::new();
    for other in remotes.iter().filter_map(|(_, url)| place(url)).map(|place| place.origin()) {
        if others.len() < OTHERS && !origin.iter().chain(&others).any(|known| address::same(known, &other)) {
            others.push(other);
        }
    }
    (origin, others)
}

/// The home of the person whose computer this is.
pub(super) fn home() -> PathBuf {
    expand("~").unwrap_or_else(|| PathBuf::from("/"))
}

/// A row of the list by its folder, and whether that is its project's own.
pub(super) struct Row {
    pub folder: String,
    pub id: String,
    pub project: String,
    pub root: String,
    pub own: bool,
}

/// What the list has, with every folder that it names.
#[derive(Default)]
pub(super) struct Listed {
    rows: Vec<Row>,
    folders: BTreeSet<String>,
}

impl Listed {
    pub fn read(core: &mut UnixStream) -> Result<Self, String> {
        let list = J::parse(&super::exchange(core, false, &["list"])?).ok_or(super::UPDATE)?;
        let mut listed = Listed { rows: Vec::new(), folders: BTreeSet::new() };
        for row in list.arr("workspaces") {
            let of = |key: &str| row.str(key).unwrap_or_default().to_owned();
            let (folder, root) = (of("folder"), of("root"));
            listed.rows.push(Row { own: folder == root, id: of("id"), project: of("project"), folder: folder.clone(), root: root.clone() });
            listed.folders.extend([folder, root]);
        }
        Ok(listed)
    }

    /// The folders of the projects themselves.
    pub fn projects(&self) -> impl Iterator<Item = &Path> {
        self.rows.iter().filter(|row| row.own).map(|row| Path::new(&row.folder))
    }

    /// The row of `folder`: of several the one that folder belongs to.
    pub fn row(&self, folder: &Path) -> Option<&Row> {
        let at = |row: &&Row| Path::new(&row.folder) == folder;
        self.rows.iter().find(|row| row.own && at(row)).or_else(|| self.rows.iter().find(at))
    }

    /// The repository around `folder` that is added with it, in its place:
    /// none that is for files of all kinds.
    fn adds<'a>(&self, folder: &'a Path) -> Option<&'a Path> {
        let own = checkout::nearest(folder).filter(|own| *own != folder)?;
        General::here(self.projects()).is_none_or(|general| !general.has(own)).then_some(own)
    }

    /// Whether the list names `folder` itself.
    pub fn names(&self, folder: &str) -> bool {
        self.folders.contains(folder)
    }

    pub fn by_id(&self, id: &str) -> Option<&Row> {
        self.rows.iter().find(|row| row.id == id)
    }

    /// The row of the project itself that `row` is of.
    pub fn own(&self, row: &Row) -> Option<&Row> {
        self.rows.iter().find(|one| one.own && one.root == row.root)
    }

    /// Whether `folder` is in the list, lies in one that is, or holds one.
    fn has(&self, folder: &str, home: &Path) -> bool {
        let within = format!("{folder}/");
        self.folders.contains(folder)
            || Path::new(folder).ancestors().skip(1).take_while(|above| !home.starts_with(above)).filter_map(Path::to_str).any(|above| self.folders.contains(above))
            || self.folders.range(within.clone()..).next().is_some_and(|next| next.starts_with(&within))
    }
}

/// Whether `folder` is out of sight: a program keeps what is in it.
fn hidden(folder: &Path, home: &Path) -> bool {
    let below = folder.strip_prefix(home).unwrap_or(folder);
    below.components().any(|part| matches!(part, Component::Normal(name) if name.as_encoded_bytes().starts_with(b"."))) || cfg!(target_os = "macos") && below.starts_with("Library")
}

/// The folder in this home around `folder` that a Mac asks a person about
/// before a program reads what is in it.
fn guarded(folder: &Path, home: &Path) -> Option<PathBuf> {
    crate::review::GUARDED.iter().map(|name| home.join(name)).find(|guarded| cfg!(target_os = "macos") && folder.starts_with(guarded))
}

/// The folder a person's projects are in, and so where a new or a cloned one
/// goes where nobody says another folder for it: `said`, where Settings say
/// one, else the one that most of `projects` are in and that `can` be used,
/// else `default`.
pub(super) fn usual<'a>(said: Option<PathBuf>, projects: impl Iterator<Item = &'a Path>, home: &Path, default: PathBuf, can: impl Fn(&Path) -> bool) -> PathBuf {
    if let Some(said) = said {
        return said;
    }
    let projects: Vec<&Path> = projects.filter(|project| !home.starts_with(project)).collect();
    let mut beside: BTreeMap<&Path, usize> = BTreeMap::new();
    // What lies in a project is a part of it, and no place for others.
    for above in projects.iter().filter_map(|project| project.parent()).filter(|above| !projects.iter().any(|project| above.starts_with(project))) {
        *beside.entry(above).or_default() += 1;
    }
    let mut beside: Vec<(&Path, usize)> = beside.into_iter().filter(|(above, _)| can(above)).collect();
    beside.sort_by_key(|(above, count)| (std::cmp::Reverse(*count), *above != default));
    beside.first().map_or(default, |(above, _)| above.to_path_buf())
}

/// The same by the settings in `store`, where something can be made in it.
fn usual_by<'a>(store: &Store, projects: impl Iterator<Item = &'a Path>, home: &Path) -> PathBuf {
    let said = Some(store.all.projects.as_str()).filter(|said| !said.is_empty()).and_then(expand);
    let default = expand(&super::settings::projects_default()).unwrap_or_else(|| home.to_owned());
    usual(said, projects, home, default, |above| above.is_dir() && crate::sys::writable(above))
}

/// The same as things stand here.
pub(super) fn usual_here(listed: &Listed) -> PathBuf {
    usual_by(&super::settings::load(), listed.projects(), &home())
}

/// A folder that is no project yet, with the agents that worked in it and
/// when one last did, in seconds since 1970.
#[derive(Default)]
struct Near {
    agents: Vec<&'static str>,
    last: u64,
}

/// `projects places`.
pub(super) fn answer(core: &mut UnixStream) -> Result<String, String> {
    let began = Instant::now();
    let store = super::settings::load();
    let listed = Listed::read(core)?;
    let others = resuming::homes(core).unwrap_or_default();
    let home = home();
    let usual = usual_by(&store, listed.projects(), &home);
    // Each on a thread of its own: neither waits for the other, and a page
    // never for either longer than for the rest.
    let (tell, worked) = mpsc::channel();
    std::thread::spawn(move || tell.send(crate::conversations::worked_in(&others)));
    let account = std::thread::spawn({
        let store = store.clone();
        move || account(&store)
    });
    let left = || WAIT.saturating_sub(began.elapsed());
    let worked = worked.recv_timeout(left()).unwrap_or_default();
    let folders = folders(&store, &listed, worked, &usual, &home, &|| left().is_zero());
    let text = |path: &Path| path.to_string_lossy().into_owned();
    let mut general: Vec<PathBuf> = vec![usual.clone()];
    general.extend(["Downloads", "Desktop", "Documents"].map(|name| home.join(name)).into_iter().filter(|folder| *folder != usual));
    let all = |paths: Vec<PathBuf>| J::Arr(paths.into_iter().filter(|path| path.is_dir()).map(|path| J::Str(text(&path))).collect());
    let last = store.all.last.iter().filter_map(|folder| expand(folder)).filter(|folder| *folder != usual && folder.is_dir()).take(super::settings::LAST).collect();
    let mut told = J::obj().with("version", 1u64).with("home", text(&home)).with("usual", text(&usual)).with("usualThere", usual.is_dir()).with("last", all(last)).with("general", all(general)).with("git", super::tools::has_git()).with("gitInstall", super::tools::git_install());
    if let Some(account) = account.join().ok().flatten() {
        told.set("github", account);
    }
    Ok(told.with("folders", J::Arr(folders)).text())
}

/// The account that GitHub's own program is signed in with here, as its
/// settings have it, so that nothing is asked over the network: empty where
/// there is none, and none without that program.
pub(super) fn account(store: &Store) -> Option<String> {
    let name = gh(&["config", "get", "user", "--host", "github.com"], Duration::from_secs(2))?;
    if name.ok && !name.out.trim().is_empty() {
        return Some(name.out.trim().to_owned());
    }
    // One signed in by a token alone has no name there.
    let token = gh(&["auth", "token", "--hostname", "github.com"], Duration::from_secs(2)).is_some_and(|token| token.ok);
    Some(if token { super::making::github_user(store) } else { String::new() })
}

/// The folders that are no project yet: those that agents worked in, the last
/// one first, then those beside the projects by their names.
fn folders(store: &Store, listed: &Listed, worked: Vec<(String, &'static str, u64)>, usual: &Path, home: &Path, late: &dyn Fn() -> bool) -> Vec<J> {
    let workspaces = expand(&store.workspaces_of("").0).unwrap_or_default();
    // A Mac was asked for the folders that projects are in, and no page has
    // it ask for another.
    let asks = |folder: &Path| guarded(folder, home).is_some_and(|guarded| !listed.projects().any(|project| project.starts_with(&guarded)));
    let may = |folder: &Path| !everyday(folder, home) && folder != usual && !hidden(folder, home) && !folder.starts_with(&workspaces) && folder.to_str().is_some_and(|folder| !listed.has(folder, home));
    let mut near: BTreeMap<String, Near> = BTreeMap::new();
    for (folder, agent, used) in worked {
        // As it would be in the list: by its real path, and a folder in a
        // repository by that one.
        let Ok(real) = Path::new(&folder).canonicalize() else { continue };
        // One for files of all kinds is around it and no more.
        let its = if asks(&real) { None } else { checkout::nearest(&real).filter(|own| *own == real || !everyday(own, home) && *own != usual).and_then(Path::to_str).and_then(checkout::describe) };
        let folder = its.map_or(real, |(root, _)| PathBuf::from(root));
        if !may(&folder) {
            continue;
        }
        let Some(folder) = folder.to_str() else { continue };
        let near = near.entry(folder.to_owned()).or_default();
        near.last = near.last.max(used / 1000);
        if !near.agents.contains(&agent) {
            near.agents.push(agent);
        }
    }
    // What lies in a project beside another is a part of it.
    let inner = |above: &Path| listed.projects().any(|project| !home.starts_with(project) && above.starts_with(project));
    let beside: BTreeSet<&Path> = listed.projects().filter_map(Path::parent).filter(|above| !hidden(above, home) && !above.starts_with(&workspaces) && !inner(above)).chain([usual]).collect();
    let entries = beside.into_iter().filter_map(|above| Some((above, std::fs::read_dir(above).ok()?))).flat_map(|(above, entries)| entries.flatten().map(move |entry| (above, entry)));
    for (above, entry) in entries.take(NAMES).take_while(|_| !late()) {
        let path = entry.path();
        // Among files of all kinds only a repository looks like a project.
        let plain = above != usual && everyday(above, home) && !path.join(".git").exists();
        if !plain && entry.file_type().is_ok_and(|kind| kind.is_dir()) && may(&path) && let Some(path) = path.to_str() {
            near.entry(path.to_owned()).or_default();
        }
    }
    let mut near: Vec<(String, Near)> = near.into_iter().collect();
    near.sort_by_cached_key(|(folder, near)| (std::cmp::Reverse(near.last), folder.to_lowercase()));
    let mut told = Vec::new();
    for (folder, near) in near {
        if told.len() == MOST {
            break;
        }
        let mut one = J::obj().with("folder", folder.as_str());
        let read = !late() && !asks(Path::new(&folder));
        let git = if read {
            let described = checkout::describe(&folder);
            // A worktree is its repository's.
            if described.as_ref().is_some_and(|(root, _)| *root != folder) {
                continue;
            }
            described.is_some()
        } else {
            Path::new(&folder).join(".git").exists()
        };
        if git && read {
            tell_addresses(&mut one, &folder);
        }
        one.set("git", git);
        if near.last > 0 {
            one.set("agents", J::Arr(near.agents.into_iter().map(J::from).collect()));
            one.set("last", near.last);
        }
        told.push(one);
    }
    told
}

fn tell_addresses(one: &mut J, folder: &str) {
    let (origin, others) = addresses(folder);
    if let Some(origin) = origin {
        one.set("origin", origin);
    }
    if !others.is_empty() {
        one.set("remotes", J::Arr(others.into_iter().map(J::Str).collect()));
    }
}

/// A folder as a page names one, whether or not it is there: from `/` or from
/// `~`, without a way back in it.
pub(super) fn named(folder: &str) -> Result<PathBuf, String> {
    let no = || "Name a folder from / or from ~, as ~/Developer/orbit.".to_owned();
    let folder = expand(folder).ok_or_else(no)?;
    let plain = folder.components().all(|part| matches!(part, Component::RootDir) || matches!(part, Component::Normal(name) if name.len() <= 255));
    // Written anew, without a slash at its end or two in it.
    if plain { Ok(folder.components().collect()) } else { Err(no()) }
}

/// What stands at a folder, and what would come of making it there.
pub(super) struct Stands {
    pub folder: PathBuf,
    /// The same by its real path, as the list would have it.
    pub real: PathBuf,
    pub taken: Taken,
    /// The folders above it that are not there yet, the topmost first.
    pub makes: Vec<PathBuf>,
    /// Whether it can be made there, or written where it is there.
    pub writes: bool,
    /// The repository or the project around it, by its folder and its name.
    pub inside: Option<(String, String)>,
    /// Of a folder that is there, whether nothing is in it.
    pub empty: Option<bool>,
    /// The repository around it that is a project once it is added, in its
    /// place: by its folder and its name.
    pub adds: Option<(String, String)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Taken {
    Free,
    /// By a row of the list, by its id: also where its folder is gone.
    Project(String),
    Folder,
    File,
}

impl Stands {
    pub fn at(core: &mut UnixStream, folder: &str) -> Result<Self, String> {
        let folder = named(folder)?;
        let listed = Listed::read(core)?;
        Ok(Self::of(folder, &listed, &home()))
    }

    fn of(folder: PathBuf, listed: &Listed, home: &Path) -> Self {
        let is = folder.symlink_metadata().is_ok();
        let mut makes: Vec<PathBuf> = Vec::new();
        let mut above = folder.parent();
        while let Some(at) = above.filter(|at| at.symlink_metadata().is_err()) {
            makes.push(at.to_owned());
            above = at.parent();
        }
        makes.reverse();
        let above = above.unwrap_or(Path::new("/"));
        let real = if is { folder.canonicalize().ok() } else { above.canonicalize().ok().map(|real| real.join(folder.strip_prefix(above).unwrap_or(&folder))) };
        let real = real.unwrap_or_else(|| folder.clone());
        let taken = match listed.row(&real) {
            Some(row) => Taken::Project(row.id.clone()),
            None if !is => Taken::Free,
            None if folder.is_dir() => Taken::Folder,
            None => Taken::File,
        };
        let writes = if is { folder.is_dir() && crate::sys::writable(&folder) } else { above.is_dir() && crate::sys::writable(above) };
        let called = |above: &Path| {
            let name = || above.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
            Some((above.to_str()?.to_owned(), listed.row(above).filter(|row| row.own).map_or_else(name, |row| row.project.clone())))
        };
        let around = |above: &&Path| listed.row(above).is_some() || checkout::nearest(above) == Some(*above);
        let inside = real.ancestors().skip(1).take_while(|above| !home.starts_with(above)).find(around).and_then(called);
        let adds = Some(&real).filter(|_| taken == Taken::Folder).and_then(|real| listed.adds(real)).and_then(called);
        let empty = folder.is_dir().then(|| std::fs::read_dir(&folder).is_ok_and(|entries| entries.flatten().all(|entry| entry.file_name() == ".DS_Store")));
        Stands { folder, real, taken, makes, writes, inside, empty, adds }
    }

    fn json(&self) -> J {
        let text = |path: &Path| path.to_string_lossy().into_owned();
        let taken = match &self.taken {
            Taken::Free => "",
            Taken::Project(_) => "project",
            Taken::Folder => "folder",
            Taken::File => "file",
        };
        let mut told = J::obj().with("version", 1u64).with("folder", text(&self.folder)).with("taken", taken);
        if let Taken::Project(id) = &self.taken {
            told.set("project", id.as_str());
        }
        told.set("makes", J::Arr(self.makes.iter().map(|path| J::Str(text(path))).collect()));
        told.set("writes", self.writes);
        for (key, around) in [("inside", &self.inside), ("adds", &self.adds)] {
            if let Some((root, name)) = around {
                told.set(key, J::obj().with("root", root.as_str()).with("name", name.as_str()));
            }
        }
        if let Some(empty) = self.empty {
            told.set("empty", empty);
        }
        told
    }
}

/// `projects check FOLDER`.
pub(super) fn check(core: &mut UnixStream, folder: &str) -> Result<String, String> {
    Ok(Stands::at(core, folder)?.json().text())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn projects_go_where_settings_say_else_where_most_are_else_to_the_usual_one() {
        let (home, default) = (Path::new("/home/ada"), PathBuf::from("/home/ada/Projects"));
        let at = |said: Option<&str>, projects: &[&str], can: &dyn Fn(&Path) -> bool| usual(said.map(PathBuf::from), projects.iter().map(Path::new), home, default.clone(), can);
        let any = |_: &Path| true;
        assert_eq!(at(None, &[], &any), default);
        let most = ["/srv/orbit", "/work/notes", "/work/atlas"];
        assert_eq!(at(None, &most, &any), Path::new("/work"));
        assert_eq!(at(Some("/srv"), &most, &any), Path::new("/srv"));
        assert_eq!(at(None, &most, &|above: &Path| above != Path::new("/work")), Path::new("/srv"));
        // As many in each: the usual one, where it is one of them.
        assert_eq!(at(None, &["/home/ada/Projects/orbit", "/a/notes"], &any), default);
        // One inside another says nothing, nor does a home that is one.
        assert_eq!(at(None, &["/work/orbit", "/work/orbit/apps/web", "/work/orbit/apps/api", "/home/ada"], &any), Path::new("/work"));
    }
}
