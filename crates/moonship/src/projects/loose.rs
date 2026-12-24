//! What stands beside the repositories of a project without Git: a README, a
//! compose file, instructions for agents, a folder of notes. A new piece of
//! work gets copies of them, so that nothing in it writes to the project's
//! own, and a deletion names what was made or changed there. Links go as
//! links, and a repository never as a mere folder.
use crate::review::workspaces::removal;
use std::fs::{self, Metadata};
use std::os::unix::fs::{DirBuilderExt, MetadataExt};
use std::path::{Path, PathBuf};

/// One that has more than this is not copied, nor are all together more than
/// twice of it: a new piece of work is waited for.
const BYTES: u64 = 200 << 20;
const FILES: usize = 5_000;
/// As many names as a card can show.
const NAMES: usize = 100;

/// The names beside the repositories, in their order.
#[derive(Debug, Default, PartialEq)]
pub(super) struct Loose {
    /// These come along.
    pub names: Vec<String>,
    /// And these are too large.
    pub large: Vec<String>,
}

/// Whether a folder is a repository, or a worktree, of its own.
fn repository(at: &Path) -> bool {
    at.join(".git").symlink_metadata().is_ok()
}

/// The files, links and folders in `folder`, by name. macOS leaves a file of
/// its own about anywhere.
fn all(folder: &Path) -> Vec<(PathBuf, Metadata)> {
    let mut all: Vec<_> = fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.file_name() != ".DS_Store")
        .filter_map(|entry| Some((entry.path(), entry.path().symlink_metadata().ok()?)))
        .filter(|(_, meta)| meta.is_file() || meta.is_symlink() || meta.is_dir())
        .collect();
    all.sort_by(|(a, _), (b, _)| a.cmp(b));
    all
}

/// The same without the repositories among them.
fn within(folder: &Path) -> Vec<(PathBuf, Metadata)> {
    let mut all = all(folder);
    all.retain(|(path, meta)| !meta.is_dir() || !repository(path));
    all
}

/// How much is at `path`, counted until it is more than there may be.
fn much(path: &Path, meta: &Metadata, most: (u64, usize)) -> Option<(u64, usize)> {
    let (mut bytes, mut files) = (0, 0);
    let mut waiting = vec![(path.to_path_buf(), meta.clone())];
    while let Some((path, meta)) = waiting.pop() {
        files += 1;
        if meta.is_dir() {
            waiting.extend(within(&path));
        } else {
            bytes += meta.len();
        }
        if bytes > most.0 || files + waiting.len() > most.1 {
            return None;
        }
    }
    Some((bytes, files))
}

/// What a new piece of work of the project at `root` gets of it. The home
/// folder and what is above it hold more than any project.
pub(super) fn of(root: &str) -> Loose {
    let mut loose = Loose::default();
    if super::repositories::above_home(root) {
        return loose;
    }
    let mut left = (2 * BYTES, 2 * FILES);
    for (path, meta) in within(Path::new(root)) {
        let Some(name) = path.file_name().and_then(|name| name.to_str()).map(str::to_owned) else { continue };
        match much(&path, &meta, (left.0.min(BYTES), left.1.min(FILES))) {
            Some((bytes, files)) => {
                left = (left.0 - bytes, left.1 - files);
                loose.names.push(name);
            }
            None => loose.large.push(name),
        }
    }
    loose
}

impl Loose {
    /// Copies them from the project at `root` into the new folder `place`:
    /// the names of those that did not go whole.
    pub fn copy(&self, root: &str, place: &Path) -> Vec<String> {
        let failed = |name: &&String| {
            let from = Path::new(root).join(name);
            !from.symlink_metadata().is_ok_and(|meta| copy(&from, &meta, &place.join(name)))
        };
        self.names.iter().filter(failed).cloned().collect()
    }

    /// For the answer of `projects bases`.
    pub fn json(&self) -> String {
        let list = |names: &[String]| names.iter().take(NAMES).map(|name| crate::json::quoted(name)).collect::<Vec<_>>().join(",");
        format!(r#","loose":[{}],"large":[{}]"#, list(&self.names), list(&self.large))
    }
}

/// Copies what is at `from`, goes on past what does not go, and tells
/// whether all of it went. The disk shares the blocks where it can.
fn copy(from: &Path, meta: &Metadata, to: &Path) -> bool {
    if meta.is_symlink() {
        return fs::read_link(from).and_then(|target| std::os::unix::fs::symlink(target, to)).is_ok();
    }
    if !meta.is_dir() {
        // Never over what is there, nor through a link.
        return to.symlink_metadata().is_err() && fs::copy(from, to).is_ok();
    }
    if fs::DirBuilder::new().mode(0o700).create(to).is_err() && !to.symlink_metadata().is_ok_and(|meta| meta.is_dir()) {
        return false;
    }
    let mut whole = true;
    for (path, meta) in within(from) {
        whole &= path.file_name().is_some_and(|name| copy(&path, &meta, &to.join(name)));
    }
    // Last, as a folder nobody may write in takes no file.
    whole & fs::set_permissions(to, meta.permissions()).is_ok()
}

/// What of the folder `place` of a piece of work would be lost with it:
/// files that were made or changed there, by name, but for what tools leave
/// or make again. `root` is the project's folder where the work had copies
/// of what is in it, and `made` when its first worktree was made, after
/// those: what did not change since is as it was copied. `worktrees` are the
/// work's own; another repository there is somebody's, and nothing goes.
pub(super) fn changed(place: &Path, root: Option<&Path>, made: Option<(i64, i64)>, worktrees: &[&Path]) -> Result<Vec<String>, String> {
    let mut names = Vec::new();
    let mut waiting = all(place);
    waiting.reverse();
    while let Some((path, meta)) = waiting.pop() {
        let Ok(name) = path.strip_prefix(place) else { continue };
        if worktrees.contains(&path.as_path()) || removal::rebuilt(name) || names.len() >= FILES {
            continue;
        }
        if meta.is_dir() && repository(&path) {
            return Err(format!("There is another Git repository in {}. Move it out first.", removal::visible(name.as_os_str())));
        }
        let there = root.map(|root| root.join(name));
        let same = there.as_ref().and_then(|there| there.symlink_metadata().ok()).filter(|there| there.file_type() == meta.file_type());
        if meta.is_dir() {
            // A folder of the work's own goes by its name, where it has
            // anything to lose and none of the worktrees.
            if same.is_none() && !worktrees.iter().any(|worktree| worktree.starts_with(&path)) && !holds_repository(&path) {
                if holds_any(&path, &meta) {
                    names.push(format!("{}/", removal::visible(name.as_os_str())));
                }
            } else {
                waiting.extend(all(&path).into_iter().rev());
            }
            continue;
        }
        let as_copied = same.is_some() && made.is_some_and(|made| (meta.ctime(), meta.ctime_nsec()) <= made);
        let alike = |there: &PathBuf| {
            if meta.is_symlink() {
                return matches!((fs::read_link(&path), fs::read_link(there)), (Ok(here), Ok(there)) if here == there);
            }
            meta.len() <= BYTES && same.as_ref().is_some_and(|there| there.len() == meta.len()) && matches!((fs::read(&path), fs::read(there)), (Ok(here), Ok(there)) if here == there)
        };
        let lost = !as_copied && (meta.is_symlink() || meta.len() > 0 || same.is_some()) && !there.as_ref().is_some_and(alike);
        if lost {
            names.push(removal::visible(name.as_os_str()));
        }
    }
    Ok(names)
}

/// Whether there is a repository below the folder `path`, but in what tools
/// make again.
fn holds_repository(path: &Path) -> bool {
    all(path).iter().any(|(path, meta)| meta.is_dir() && !by_tools(path) && (repository(path) || holds_repository(path)))
}

fn by_tools(path: &Path) -> bool {
    path.file_name().is_some_and(|name| removal::rebuilt(Path::new(name)))
}

/// Whether there is a file at `path` or below it that is worth its name.
fn holds_any(path: &Path, meta: &Metadata) -> bool {
    !by_tools(path) && if meta.is_dir() { all(path).iter().any(|(path, meta)| holds_any(path, meta)) } else { meta.is_symlink() || meta.len() > 0 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    fn lab(name: &str) -> (PathBuf, PathBuf) {
        let dir = std::env::temp_dir().join(format!("moonship-loose-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let (root, place) = (dir.join("acme"), dir.join("fix"));
        fs::create_dir_all(&root).unwrap();
        fs::create_dir_all(&place).unwrap();
        (root.canonicalize().unwrap(), place.canonicalize().unwrap())
    }

    fn write(at: &Path, text: &str) {
        fs::create_dir_all(at.parent().unwrap()).unwrap();
        fs::write(at, text).unwrap();
    }

    fn now() -> (i64, i64) {
        std::thread::sleep(std::time::Duration::from_millis(30));
        let time = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap();
        let now = (time.as_secs() as i64, i64::from(time.subsec_nanos()));
        std::thread::sleep(std::time::Duration::from_millis(30));
        now
    }

    #[test]
    fn what_stands_beside_the_repositories_is_copied_and_no_repository_with_it() {
        let (root, place) = lab("copied");
        write(&root.join("README.md"), "one\n");
        write(&root.join("docs/deep/notes.md"), "two\n");
        // Repositories, one level down and deeper, and a worktree of one.
        write(&root.join("web/.git/HEAD"), "ref: refs/heads/main\n");
        write(&root.join("tools/build.sh"), "#!/bin/sh\n");
        write(&root.join("tools/server/.git"), "gitdir: /elsewhere\n");
        write(&root.join("tools/server/main.rs"), "\n");
        write(&root.join(".DS_Store"), "x");
        symlink("web/config", root.join("config")).unwrap();
        let loose = of(root.to_str().unwrap());
        assert_eq!((loose.names.as_slice(), loose.large.len()), (["README.md", "config", "docs", "tools"].map(str::to_owned).as_slice(), 0));
        assert_eq!(loose.copy(root.to_str().unwrap(), &place), Vec::<String>::new());
        assert_eq!(fs::read_to_string(place.join("docs/deep/notes.md")).unwrap(), "two\n");
        assert_eq!(fs::read_link(place.join("config")).unwrap(), Path::new("web/config"));
        assert!(place.join("tools/build.sh").is_file() && !place.join("tools/server").exists() && !place.join("web").exists());
        // A change to a copy stays in the work.
        write(&place.join("README.md"), "changed\n");
        assert_eq!(fs::read_to_string(root.join("README.md")).unwrap(), "one\n");
        // What is there already is never written over: it is told.
        assert_eq!(loose.copy(root.to_str().unwrap(), &place), ["README.md", "config", "docs", "tools"]);
        assert_eq!(fs::read_to_string(place.join("README.md")).unwrap(), "changed\n");
        let _ = fs::remove_dir_all(root.parent().unwrap());
    }

    #[test]
    fn a_folder_too_large_for_the_wait_is_named_and_left() {
        let (root, _) = lab("large");
        write(&root.join("notes.md"), "one\n");
        fs::create_dir_all(root.join("assets")).unwrap();
        // A file that is large and takes nothing on the disk.
        fs::File::create(root.join("assets/film.mov")).unwrap().set_len(BYTES + 1).unwrap();
        fs::create_dir_all(root.join("many")).unwrap();
        for n in 0..FILES {
            fs::File::create(root.join(format!("many/{n}"))).unwrap();
        }
        let loose = of(root.to_str().unwrap());
        assert_eq!((loose.names, loose.large), (vec!["notes.md".to_owned()], vec!["assets".to_owned(), "many".to_owned()]));
        // Nothing of the home folder is a project's.
        let home = crate::review::workspaces::home().unwrap();
        assert_eq!(of(home.to_str().unwrap()), Loose::default());
        let _ = fs::remove_dir_all(root.parent().unwrap());
    }

    #[test]
    fn what_was_made_or_changed_beside_the_repositories_is_named_and_nothing_else() {
        let (root, place) = lab("changed");
        for name in ["README.md", "compose.yml", "docs/guide.md", "docs/old.md", "same.md"] {
            write(&root.join(name), "one\n");
        }
        let loose = of(root.to_str().unwrap());
        assert!(loose.copy(root.to_str().unwrap(), &place).is_empty());
        let made = now();
        let web = place.join("web");
        let told = |root: Option<&Path>, made: Option<(i64, i64)>| changed(&place, root, made, &[&web]).unwrap();
        assert_eq!(told(Some(&root), Some(made)), Vec::<String>::new());
        // The project's own changed since, or is gone: only that one is
        // nowhere else.
        write(&root.join("compose.yml"), "another\n");
        fs::remove_file(root.join("docs/old.md")).unwrap();
        assert_eq!(told(Some(&root), Some(made)), ["docs/old.md"]);
        // In the work: one changed, one written again as it was, new ones
        // and a new folder; what tools leave, and an empty file, are none.
        write(&place.join("docs/guide.md"), "two\n");
        write(&place.join("same.md"), "one\n");
        write(&place.join("notes.md"), "mine\n");
        write(&place.join("drafts/a.md"), "mine\n");
        write(&place.join("empty/none.txt"), "");
        write(&place.join("node_modules/x/index.js"), "made again\n");
        write(&place.join("server.log"), "said\n");
        write(&place.join("touched"), "");
        write(&web.join(".git"), "gitdir: /elsewhere\n");
        write(&web.join("src/main.rs"), "its own\n");
        assert_eq!(told(Some(&root), Some(made)), ["docs/guide.md", "docs/old.md", "drafts/", "notes.md"]);
        // Without a time to go by, what differs is told.
        assert_eq!(told(Some(&root), None), ["compose.yml", "docs/guide.md", "docs/old.md", "drafts/", "notes.md"]);
        // A work beside whose repositories nothing was copied.
        assert_eq!(told(None, Some(made)), ["README.md", "compose.yml", "docs/", "drafts/", "notes.md", "same.md"]);
        // One cloned there, wherever, is another's.
        write(&place.join("drafts/lib/.git/HEAD"), "ref: refs/heads/main\n");
        assert_eq!(changed(&place, Some(&root), Some(made), &[&web]).unwrap_err(), "There is another Git repository in drafts/lib. Move it out first.");
        let _ = fs::remove_dir_all(root.parent().unwrap());
    }
}
