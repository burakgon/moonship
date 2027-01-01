//! Which Git repositories stand in a project's folder, which one a project
//! can have and what it says where it cannot, and the words of a person who
//! adds one or takes one out. All of it is read in a worker, never in the
//! Core's own loop; the Core looks once more at the one it is to keep. The
//! worker also looks at every row once a Core has started, and tells what the
//! Core follows them by.
use super::super::checkout::{self, describe, linked, same_repository, submodule_of, worktrees};
use super::super::tools::{expand, git_said};
use super::super::{Route, UNKNOWN, asked, catalog, exchange, leaving, making, saved_folder, saved_place, settings, setup_root, valid_id};
use super::{KeptRow, Of, named, now, path_ok};
use crate::json::quoted;
use crate::review::workspaces::{destination_name, home};
use std::collections::{BTreeMap, BTreeSet};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::{Duration, Instant};

/// A folder without Git has the repositories in it by itself while there are
/// this many or fewer. With more, a person says which.
pub(super) const BY_THEMSELVES: usize = 8;
/// How many names of a folder are looked at.
const LOOKED: usize = 10_000;
const NONE: &str = "There is no Git repository in this folder.";
const HOME: &str = "Your home folder cannot be a repository of a project.";
/// Said of a folder on another computer than the project's.
pub(crate) const ELSEWHERE: &str = "All repositories of a project are on one computer.";
const NO_FOLDER: &str = "Choose an existing folder on this computer.";
/// Of a folder that is no project in the list.
pub(in crate::projects) const ADD_FIRST: &str = "Add this folder as a project first.";
pub(in crate::projects) const USAGE: &str = "Use projects repositories FOLDER, projects repositories FOLDER add PATH or projects repositories FOLDER remove PATH.";

/// Whether the home folder is `folder` or below it.
pub(in crate::projects) fn above_home(folder: &str) -> bool {
    home().is_some_and(|home| home.starts_with(folder))
}

/// The repositories right beneath `root`, by name: each a folder with a Git
/// folder of its own, neither a worktree of another nor a submodule, which
/// comes with the one it is in. Nothing is looked for in the home folder or
/// above it: a mere look into a folder there makes macOS ask for it.
pub(in crate::projects) fn beneath(root: &str) -> Vec<String> {
    if above_home(root) {
        return Vec::new();
    }
    let entries = std::fs::read_dir(root).into_iter().flatten().take(LOOKED).flatten();
    let folders = entries.filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir())).filter_map(|entry| entry.path().to_str().map(str::to_owned));
    let mut all: Vec<String> = folders.filter(|folder| path_ok(folder) && refused(folder).is_ok()).collect();
    all.sort_by_cached_key(|folder| (folder.to_lowercase(), folder.clone()));
    all
}

/// Why `folder` itself is not made a repository: others stand in it.
pub(in crate::projects) fn none_in(folder: &str) -> Result<(), String> {
    let all = beneath(folder);
    let names: Vec<&str> = all.iter().map(|folder| named(folder)).collect();
    let said = match names.as_slice() {
        [] => return Ok(()),
        [one] => return Err(format!("{one} in this folder is a Git repository already.")),
        [one, two] => format!("{one} and {two}"),
        [one, two, three] => format!("{one}, {two} and {three}"),
        [one, two, more @ ..] => format!("{one}, {two} and {} more", more.len()),
    };
    Err(format!("{said} in this folder are Git repositories already."))
}

/// Why no project can have the repository of `folder`, a whole path.
pub(super) fn refused(folder: &str) -> Result<(), String> {
    let (own, _) = describe(folder).ok_or(NONE)?;
    if above_home(folder) {
        return Err(HOME.into());
    }
    if own != folder {
        return Err(format!("This is a worktree of {0}. Add {0}’s own folder.", named(&own)));
    }
    if let Some(above) = submodule_of(folder) {
        return Err(format!("{} is a submodule of {1}: it comes with {1}.", named(folder), named(&above)));
    }
    Ok(())
}

/// Looks for repositories in a project's folder without Git, and has the
/// Core put those in that the project did not have. A worktree of one that is
/// kept bare is not taken so: beside it others of the same repository may
/// stand. Told are all that are there.
fn look(core: &mut UnixStream, root: &str) -> Vec<String> {
    let found = beneath(root);
    if describe(root).is_some() || found.is_empty() || found.len() > BY_THEMSELVES {
        return found;
    }
    // Nothing to say while the project has them all.
    let kept = now();
    let folders: Vec<&str> = found.iter().map(String::as_str).filter(|folder| !linked(folder)).collect();
    if !folders.iter().all(|folder| kept.knows(root, folder)) {
        // An earlier Core knows no such word and has none.
        let _ = exchange(core, false, &[&["repositories-found", root], &folders[..]].concat());
    }
    found
}

/// The look at the row of `folder`, which has no Git, before what it holds
/// is told: whether the project has any repository now.
pub(in crate::projects) fn look_in(core: &mut UnixStream, folder: &str) -> bool {
    look(core, folder);
    !now().row("", folder).repositories.is_empty()
}

/// After a folder was saved, by its path or by the id it had without a
/// project: what is in it is looked for. `list` is what the Core answered,
/// which is told anew where there is any.
pub(in crate::projects) fn after_saving(core: &mut UnixStream, saved: &str, list: String) -> String {
    let folder = if valid_id(saved) { saved_place(core, saved).ok() } else { expand(saved).and_then(|path| asked::real(path.to_str()?)) };
    let Some(folder) = folder.filter(|folder| describe(folder).is_none()) else { return list };
    if look(core, &folder).is_empty() {
        return list;
    }
    exchange(core, false, &["list"]).unwrap_or(list)
}

/// Every row is looked at once in the life of a Core: which project it is
/// of, and which repositories that one has there. A project that was saved by
/// an earlier Moonship gets those in its folder so. The Core starts a process
/// for it, since a folder on a disk that does not answer holds up whoever
/// looks, and a failure there must not end the Core.
pub(crate) fn start() {
    let look = || {
        std::thread::sleep(AFTER);
        let mut command = std::process::Command::new(crate::beside::own().ok()?);
        command.args(["projects", LOOK]).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).env_remove("MOONSHIP_TERMINAL");
        let mut child = command.spawn().ok()?;
        let until = Instant::now() + LIMIT;
        while matches!(child.try_wait(), Ok(None)) {
            if Instant::now() > until {
                let _ = child.kill();
                return child.wait().ok();
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        None
    };
    let _ = std::thread::Builder::new().name("repositories".into()).spawn(look);
}

/// The word of that process: not for people, so not in the help.
pub(in crate::projects) const LOOK: &str = "repositories-look";
const AFTER: Duration = Duration::from_secs(1);
const LIMIT: Duration = Duration::from_secs(60);
/// How many folders are looked at together, and how long these are waited
/// for: one that does not answer holds up none of the others.
const TOGETHER: usize = 64;
const MOMENT: Duration = Duration::from_secs(3);
/// How much of it is told to the Core at once.
const PORTION: usize = 16 << 10;

/// What `look` finds at each of `all`, of those that answer in time.
fn each<T: Clone + Send + 'static, R: Send + 'static>(all: &[T], look: fn(&T) -> R) -> Vec<(T, R)> {
    let mut found = Vec::with_capacity(all.len());
    for some in all.chunks(TOGETHER) {
        let (tell, told) = std::sync::mpsc::channel();
        for one in some {
            let (one, tell) = (one.clone(), tell.clone());
            let _ = std::thread::Builder::new().name("look".into()).spawn(move || {
                let seen = look(&one);
                let _ = tell.send((one, seen));
            });
        }
        drop(tell);
        let until = Instant::now() + MOMENT;
        while let Ok(one) = told.recv_timeout(until.saturating_duration_since(Instant::now())) {
            found.push(one);
        }
    }
    found
}

/// Tells the Core `words` and then `all`, in as many portions as that takes.
/// An earlier Core knows no such word, and looks itself.
fn tell(core: &mut UnixStream, words: &[&str], all: &[Vec<String>]) {
    let long = |one: &[String]| one.iter().map(String::len).sum::<usize>();
    let mut all = all.iter().peekable();
    while let Some(first) = all.next() {
        let mut size = long(first);
        let mut portion: Vec<&str> = words.iter().copied().chain(first.iter().map(String::as_str)).collect();
        while let Some(one) = all.next_if(|one| size + long(one) < PORTION) {
            size += long(one);
            portion.extend(one.iter().map(String::as_str));
        }
        let _ = exchange(core, false, &portion);
    }
}

/// The look itself.
pub(in crate::projects) fn once() {
    let Ok(Some(mut core)) = crate::cli::connect_running() else { return };
    // The project of each row, which the Core asks no folder for. One that
    // cannot be told is left as it was seen last.
    let all = catalog::rows_now();
    let rows = each(&all, |(_, folder)| (checkout::project(folder), describe(folder).is_some()));
    // So is a piece of work in whose folder there is no Git any more: that is
    // no project by itself for it. And one whose project went somewhere else
    // stays with it until the list says so.
    let (before, listed) = (catalog::roots_now(), all.iter().map(|(_, folder)| folder.as_str()).collect::<BTreeSet<_>>());
    let stays = |id: &String, root: &String| before.get(id).is_some_and(|was| catalog::stays(&listed, was, root));
    let tells = |id: &String, folder: &String, root: &String, git: bool| (git || root != folder || !before.contains_key(id)) && !stays(id, root);
    let seen = rows.iter().filter_map(|((id, folder), (root, git))| Some((id, folder, root.as_ref()?, *git))).filter(|(id, folder, root, git)| tells(id, folder, root, *git));
    let seen: Vec<Vec<String>> = seen.map(|(id, folder, root, _)| vec![id.clone(), folder.clone(), root.clone()]).collect();
    tell(&mut core, &["rows-seen"], &seen);
    // The repositories they have beside their own. What is not where it was
    // found goes, but not while the project's own folder is away, as on a
    // drive that is, or has nothing in it, as the place a drive will be at.
    let kept = now();
    let folders: Vec<String> = kept.folders().map(str::to_owned).collect::<BTreeSet<_>>().into_iter().collect();
    let there: BTreeMap<String, bool> = each(&folders, |folder| Path::new(folder).exists()).into_iter().collect();
    let is = |folder: &str, so: bool| there.get(folder) == Some(&so);
    let roots: Vec<String> = kept.projects.iter().map(|project| project.root.clone()).collect();
    let filled = each(&roots, |root| std::fs::read_dir(root).is_ok_and(|mut names| names.next().is_some()));
    let filled: BTreeSet<String> = filled.into_iter().filter_map(|(root, is)| is.then_some(root)).collect();
    for project in kept.projects.iter().filter(|project| filled.contains(&project.root)) {
        let gone = project.listed.iter().filter(|listed| listed.goes() && is(&listed.folder, false));
        tell(&mut core, &["repositories-gone", &project.root], &gone.map(|listed| vec![listed.folder.clone()]).collect::<Vec<_>>());
    }
    // And what is new in a folder without Git.
    let plain: BTreeSet<&str> = rows.iter().filter(|(_, (root, git))| root.is_some() && !git).map(|((_, folder), _)| folder.as_str()).collect();
    for folder in plain {
        look(&mut core, folder);
    }
    given_before(&mut core, &rows.iter().filter_map(|(_, (root, _))| root.as_deref()).collect());
}

/// What a person gave a project lies under the name that its folder had then. It
/// is another one where they named a link to it, up to 0.36, or moved it, up to
/// 0.61 or as something ended in between: then the project has none of it. Where
/// the link leads to one of `projects`, or one of them says that it was called
/// so, it goes there.
fn given_before(core: &mut UnixStream, projects: &BTreeSet<&str>) {
    let alone: Vec<String> = making::given().into_iter().filter(|folder| !projects.contains(folder.as_str()) && saved(folder).is_err()).collect();
    let named = settings::told().formerly;
    let now = |from: &str, leads: std::io::Result<std::path::PathBuf>| match leads {
        Ok(folder) => folder.to_str().map(str::to_owned),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let was = destination_name(from);
            named.iter().find(|(_, names)| names.contains(&was)).map(|(root, _)| root.clone())
        }
        Err(_) => None,
    };
    let mut any = false;
    for (from, leads) in each(&alone, |folder| Path::new(folder).canonicalize()) {
        if let Some(to) = now(&from, leads).filter(|to| *to != from && projects.contains(to.as_str())) {
            // The link may lead elsewhere than when they allowed something.
            any |= making::follows(&from, &to, false).is_ok();
            if settings::load().came(&from, &to) {
                let _ = settings::went(&from);
            }
        }
    }
    if any {
        let _ = exchange(core, false, &["list-changed"]);
    }
}

/// Whether the project at `root` is in the list, by any of its rows.
fn saved(root: &str) -> Result<(), String> {
    let (kept, rows, seen) = (now(), catalog::rows_now(), catalog::roots_now());
    let of = |id: &str, folder: &str| seen.get(id).is_some_and(|seen| seen == root) || kept.project_of(id, folder) == root;
    let any = rows.iter().any(|(_, folder)| folder == root) || rows.iter().any(|(id, folder)| of(id, folder));
    any.then_some(()).ok_or_else(|| ADD_FIRST.into())
}

/// The repository in `folder` stood elsewhere when Moonship made worktrees of
/// it, and somebody moved it since: its Git still keeps them, and they look
/// for it where nothing is. They are joined to it again, and what is kept of
/// it goes on here. A copy keeps them too, but not what was committed in them
/// since it was made, and the original may only be away: such a one is
/// another repository. One that is a project in the list too, if only by a
/// workspace, is moved on that one's page, with all its rows.
fn joined_again(core: &mut UnixStream, folder: &str) -> bool {
    let (kept, its) = (now(), worktrees(folder));
    let parts = || kept.works.iter().flat_map(|work| &work.parts).filter(|part| its.contains(&part.folder));
    let Some(from) = parts().map(|part| part.source.as_str()).find(|from| *from != folder && !Path::new(from).exists()) else { return false };
    if leaving::rows_of(core, from).map_or(true, |rows| !rows.is_empty()) || making::is_copy(&settings::identity_of(&settings::load(), from), Path::new(from), Path::new(folder)) {
        return false;
    }
    let mut repair = vec!["worktree", "repair", "--"];
    repair.extend(parts().filter(|part| part.source == from).map(|part| part.folder.as_str()));
    if !git_said(Path::new(folder), &repair, Duration::from_secs(30)).ok || exchange(core, false, &["moved", from, folder]).is_err() {
        return false;
    }
    if settings::load().projects.contains_key(from) {
        let _ = settings::moved(from, folder);
    }
    true
}

/// `projects repositories FOLDER [add PATH | remove PATH]`, on the computer
/// that has the project at `root`.
pub(in crate::projects) fn answer(core: &mut UnixStream, root: &str, change: &[&str]) -> Result<String, String> {
    let mut found = look(core, root);
    let added = match change {
        [] => None,
        ["add", path] => {
            // `studio:/work/server`, as a program names a folder elsewhere.
            if !path.starts_with('/') && path.contains(":/") {
                return Err(ELSEWHERE.into());
            }
            let folder = expand(path).and_then(|path| asked::real(path.to_str()?)).ok_or(NO_FOLDER)?;
            saved(root)?;
            // Of one that is kept bare a person may add any worktree, and one
            // is enough: both would be asked for the same branch.
            if let Some(one) = super::of(root).repositories.iter().find(|one| one.folder != folder && same_repository(&one.folder, &folder)) {
                return Err(format!("{} is a worktree of the same repository as {}, which is in this project already.", named(&folder), one.name));
            }
            let there = joined_again(core, &folder).then(|| super::of(root).repositories.into_iter().find(|one| one.folder == folder)).flatten();
            match there {
                Some(one) => Some(one.id),
                None => Some(exchange(core, false, &["repository-add", root, &folder]).map_err(older)?),
            }
        }
        ["remove", which] => {
            // By its id, as a window has it, or by its folder, which may be
            // gone.
            let folder = asked::real(which).unwrap_or_else(|| which.trim_end_matches('/').to_owned());
            let all = super::of(root).repositories;
            let one = all.iter().find(|one| if valid_id(which) { one.id == *which } else { one.folder == folder });
            exchange(core, false, &["repository-remove", root, one.map_or(which, |one| &one.id)]).map_err(older)?;
            // What was noted of its pull request goes along.
            if let Some(one) = one {
                super::super::pulls::Note::forget(&one.id);
            }
            None
        }
        _ => return Err(USAGE.into()),
    };
    let of = super::of(root);
    let kept = now();
    found.retain(|folder| of.repositories.iter().all(|one| one.folder != *folder && !same_repository(&one.folder, folder)));
    let all: Vec<String> = of.repositories.iter().map(|one| {
        let own = one.json();
        format!(r#"{},"ticked":{}}}"#, own.strip_suffix('}').unwrap_or(&own), kept.ticked(&one.id))
    }).collect();
    let found: Vec<String> = found.iter().map(|folder| quoted(folder)).collect();
    let added = added.map(|id| format!(r#","added":{}"#, quoted(&id))).unwrap_or_default();
    let unread = if super::unread() { r#","unread":true"# } else { "" };
    Ok(format!(r#"{{"version":1,"root":{},"repositories":[{}],"found":[{}]{added}{unread}}}"#, quoted(root), all.join(","), found.join(",")))
}

/// Where the Moonship of `computer` has one repository for each project.
pub(in crate::projects) fn update(computer: &str) -> String {
    format!("Update Moonship on {computer} to have several repositories in a project.")
}

/// A Core of before, while the program that asks it is newer.
fn older(why: String) -> String {
    if why == UNKNOWN { update("this computer") } else { why }
}

/// The same asked of another computer.
pub(in crate::projects) fn older_there(route: Route, args: &[&str], why: String) -> String {
    if route != Route::Remote || why != UNKNOWN || !matches!(args, ["repositories", _, ..]) {
        return why;
    }
    update(crate::bridge::selected().map_or("that computer", |there| &there.name))
}

/// The repositories of the row or the repository `id`, as this computer's
/// Core has them. One of before has one for each row.
pub(in crate::projects) fn of_id(core: &mut UnixStream, id: &str) -> Result<Of, String> {
    match exchange(core, false, &["repositories-of", id]) {
        Err(why) if why == UNKNOWN => {
            let folder = saved_folder(core, id)?;
            let root = setup_root(&folder)?;
            Ok(Of::new(root.clone(), &folder, String::new(), Some((id, &root)), Vec::new()))
        }
        told => KeptRow::read(&told?).map(KeptRow::seen).ok_or_else(|| super::super::UPDATE.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::scratch;
    use super::*;
    use std::fs;

    fn repository(at: &Path) {
        fs::create_dir_all(at.join(".git")).unwrap();
        fs::write(at.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
    }

    #[test]
    fn repositories_are_looked_for_one_level_down_and_only_whole_ones() {
        let dir = scratch("beneath");
        for name in ["web", "Api", ".hidden", "deep/inner"] {
            repository(&dir.join(name));
        }
        fs::create_dir(dir.join("notes")).unwrap();
        fs::write(dir.join("README.md"), "one\n").unwrap();
        // A link to one, a worktree of one and a submodule are not.
        std::os::unix::fs::symlink(dir.join("web"), dir.join("link")).unwrap();
        let worktree = dir.join("web/.git/worktrees/fix");
        fs::create_dir_all(&worktree).unwrap();
        fs::write(worktree.join("HEAD"), "ref: refs/heads/fix\n").unwrap();
        fs::write(worktree.join("commondir"), "../..\n").unwrap();
        fs::create_dir(dir.join("fix")).unwrap();
        fs::write(worktree.join("gitdir"), format!("{}\n", dir.join("fix/.git").display())).unwrap();
        fs::write(dir.join("fix/.git"), format!("gitdir: {}\n", worktree.display())).unwrap();
        let module = dir.join("web/.git/modules/server");
        fs::create_dir_all(&module).unwrap();
        fs::write(module.join("HEAD"), "ref: refs/heads/main\n").unwrap();
        fs::create_dir(dir.join("server")).unwrap();
        fs::write(dir.join("server/.git"), "gitdir: ../web/.git/modules/server\n").unwrap();
        // One whose Git folder stands elsewhere is whole.
        let apart = dir.join("deep/apart.git");
        fs::create_dir(&apart).unwrap();
        fs::write(apart.join("HEAD"), "ref: refs/heads/main\n").unwrap();
        fs::create_dir(dir.join("apart")).unwrap();
        fs::write(dir.join("apart/.git"), format!("gitdir: {}\n", apart.display())).unwrap();
        let at = |name: &str| dir.join(name).to_str().unwrap().to_owned();
        assert_eq!(beneath(dir.to_str().unwrap()), [at(".hidden"), at("apart"), at("Api"), at("web")]);
        assert_eq!(refused(&at("fix")).unwrap_err(), "This is a worktree of web. Add web’s own folder.");
        assert_eq!(refused(&at("server")).unwrap_err(), "server is a submodule of web: it comes with web.");
        assert_eq!(refused(&at("notes")).unwrap_err(), NONE);
        assert_eq!(refused(&at("web")), Ok(()));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_home_folder_is_never_looked_into_and_no_repository_of_a_project() {
        let home = home().unwrap();
        assert!(above_home(home.to_str().unwrap()) && above_home("/"));
        assert!(!above_home(home.join("web").to_str().unwrap()));
        assert_eq!(beneath(home.to_str().unwrap()), Vec::<String>::new());
    }
}
