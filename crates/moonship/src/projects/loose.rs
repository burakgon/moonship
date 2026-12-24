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
/// How far below a folder that tools make again another repository is looked
/// for: `vendor/github.com/x/lib` and `.build/checkouts/lib` are.
const BENEATH: usize = 3;
/// Folders that only tools fill, by names that mean nothing else, beside the
/// hidden ones they keep. Here is no `.gitignore` that says of another, as
/// `out`, `build` or `vendor`, that nobody wrote in it.
const FETCHED: [&str; 8] = ["DerivedData", "Pods", "__pycache__", "bower_components", "elm-stuff", "node_modules", "venv", "xcuserdata"];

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
/// files that were made or changed there, by name, but for what only tools
/// leave or fetch. `root` is the project's folder where the work had copies
/// of what is in it, and `made` when its first worktree was made, after
/// those: what did not change since is as it was copied. `worktrees` are the
/// work's own; another repository there is somebody's, and nothing goes.
pub(super) fn changed(place: &Path, root: Option<&Path>, made: Option<(i64, i64)>, worktrees: &[&Path]) -> Result<Vec<String>, String> {
    let clones = clones(place, worktrees)?;
    let mut names = Vec::new();
    let mut waiting = all(place);
    waiting.reverse();
    while let Some((path, meta)) = waiting.pop() {
        let Ok(name) = path.strip_prefix(place) else { continue };
        if worktrees.contains(&path.as_path()) || clones.contains(&path) || by_tools(&path, &meta) || names.len() >= FILES {
            continue;
        }
        let there = there(root, name, &meta);
        if meta.is_dir() {
            // A folder of the work's own goes by its name, where it has
            // anything to lose and none of the worktrees.
            if there.is_none() && !worktrees.iter().any(|worktree| worktree.starts_with(&path)) {
                if holds_any(&path, &meta, &clones) {
                    names.push(format!("{}/", removal::visible(name.as_os_str())));
                }
            } else {
                waiting.extend(all(&path).into_iter().rev());
            }
            continue;
        }
        let lost = match there {
            Some(there) => !alike(&path, &meta, &there, made),
            None => meta.is_symlink() || meta.len() > 0,
        };
        if lost {
            names.push(removal::visible(name.as_os_str()));
        }
    }
    Ok(names)
}

/// Whether beside the `worktrees` in `place` all is as it was laid out:
/// nothing was made or changed there, whatever its name. Asked before
/// Moonship deletes a piece of work that nobody looked at.
pub(super) fn untouched(place: &Path, root: Option<&Path>, made: Option<(i64, i64)>, worktrees: &[&Path]) -> bool {
    let mut waiting = all(place);
    while let Some((path, meta)) = waiting.pop() {
        let Ok(name) = path.strip_prefix(place) else { return false };
        if worktrees.contains(&path.as_path()) {
            continue;
        }
        let there = there(root, name, &meta);
        let as_it_was = match &there {
            Some(there) => meta.is_dir() || alike(&path, &meta, there, made),
            None => meta.is_dir() && worktrees.iter().any(|worktree| worktree.starts_with(&path)),
        };
        if !as_it_was {
            return false;
        }
        if meta.is_dir() {
            waiting.extend(all(&path));
        }
    }
    true
}

/// What the project at `root` has by this name, where it is of the kind of
/// `meta`.
fn there(root: Option<&Path>, name: &Path, meta: &Metadata) -> Option<PathBuf> {
    let there = root?.join(name);
    (there.symlink_metadata().ok()?.file_type() == meta.file_type()).then_some(there)
}

/// Whether the file or link at `path` is still the copy of the one at
/// `there`, or has the same in it.
fn alike(path: &Path, meta: &Metadata, there: &Path, made: Option<(i64, i64)>) -> bool {
    if made.is_some_and(|made| (meta.ctime(), meta.ctime_nsec()) <= made) {
        return true;
    }
    if meta.is_symlink() {
        return matches!((fs::read_link(path), fs::read_link(there)), (Ok(here), Ok(there)) if here == there);
    }
    let as_long = there.symlink_metadata().is_ok_and(|there| there.len() == meta.len());
    as_long && meta.len() <= BYTES && matches!((fs::read(path), fs::read(there)), (Ok(here), Ok(there)) if here == there)
}

/// The repositories beside the `worktrees` in `place` that only a tool had
/// to do with: in a folder it makes again, and with nothing of their own.
/// Any other is somebody's work, and the error names it.
fn clones(place: &Path, worktrees: &[&Path]) -> Result<Vec<PathBuf>, String> {
    let theirs = |found: &Path| removal::another(found.strip_prefix(place).unwrap_or(found));
    let mut clones = Vec::new();
    let mut waiting = removal::folders(place);
    waiting.reverse();
    while let Some(folder) = waiting.pop() {
        if worktrees.contains(&folder.as_path()) {
            continue;
        }
        if folder.strip_prefix(place).is_ok_and(removal::built) {
            for found in removal::repositories(&folder, BENEATH, worktrees) {
                if removal::has_own(&found) {
                    return Err(theirs(&found));
                }
                clones.push(found);
            }
        } else if repository(&folder) {
            return Err(theirs(&folder));
        } else {
            waiting.extend(removal::folders(&folder).into_iter().rev());
        }
    }
    Ok(clones)
}

/// Whether nobody misses what is at `path`, by its name alone.
fn by_tools(path: &Path, meta: &Metadata) -> bool {
    let name = path.file_name().and_then(|name| name.to_str()).unwrap_or_default();
    if meta.is_file() { !name.ends_with(".log") && removal::leftover(path) } else { FETCHED.contains(&name) || name.starts_with('.') && removal::built(Path::new(name)) }
}

/// Whether there is a file at `path` or below it that is worth its name.
fn holds_any(path: &Path, meta: &Metadata, clones: &[PathBuf]) -> bool {
    if by_tools(path, meta) || clones.iter().any(|clone| clone == path) {
        return false;
    }
    if meta.is_dir() { all(path).iter().any(|(path, meta)| holds_any(path, meta, clones)) } else { meta.is_symlink() || meta.len() > 0 }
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
        // and a new folder; what only tools leave, and an empty file, are
        // none.
        write(&place.join("docs/guide.md"), "two\n");
        write(&place.join("same.md"), "one\n");
        write(&place.join("notes.md"), "mine\n");
        write(&place.join("drafts/a.md"), "mine\n");
        write(&place.join("empty/none.txt"), "");
        for name in ["node_modules/x/index.js", "drafts/.venv/bin/python", ".next/cache/a", "docs/.guide.md.swp", ".claude/settings.local.json"] {
            write(&place.join(name), "made again\n");
        }
        write(&place.join("touched"), "");
        write(&web.join(".git"), "gitdir: /elsewhere\n");
        write(&web.join("src/main.rs"), "its own\n");
        assert_eq!(told(Some(&root), Some(made)), ["docs/guide.md", "docs/old.md", "drafts/", "notes.md"]);
        // Without a time to go by, what differs is told.
        assert_eq!(told(Some(&root), None), ["compose.yml", "docs/guide.md", "docs/old.md", "drafts/", "notes.md"]);
        // A work beside whose repositories nothing was copied.
        assert_eq!(told(None, Some(made)), ["README.md", "compose.yml", "docs/", "drafts/", "notes.md", "same.md"]);
        let _ = fs::remove_dir_all(root.parent().unwrap());
    }

    #[test]
    fn what_came_along_and_was_changed_is_named_whatever_its_folder_is_called() {
        let (root, place) = lab("named");
        write(&root.join("build/deploy.sh"), "one\n");
        write(&root.join("vendor/notes.md"), "one\n");
        let loose = of(root.to_str().unwrap());
        assert_eq!(loose.names, ["build", "vendor"], "they come along");
        assert!(loose.copy(root.to_str().unwrap(), &place).is_empty());
        let made = now();
        let web = place.join("web");
        write(&web.join(".git"), "gitdir: /elsewhere\n");
        let told = || changed(&place, Some(&root), Some(made), &[&web]).unwrap();
        assert_eq!(told(), Vec::<String>::new());
        for name in ["build/deploy.sh", "vendor/notes.md", "out/report.md", "coverage/lcov.info", "target/app", "server.log", "logs/run.log"] {
            write(&place.join(name), "an hour of work\n");
        }
        assert_eq!(told(), ["build/deploy.sh", "coverage/", "logs/", "out/", "server.log", "target/", "vendor/notes.md"]);
        let _ = fs::remove_dir_all(root.parent().unwrap());
    }

    #[test]
    fn a_repository_somebody_cloned_is_theirs_wherever_it_lies() {
        for at in [
            "drafts/lib", "vendor/lib", "vendor/github.com/x/lib", "build/tool", "target/x", "dist/site", "out/pages", "sub/vendor/lib",
            "vendor", "node_modules/fork", "node_modules/@x/lib", ".build/checkouts/lib", "run.log/lib", "a/deep/one/of/them/lib",
        ] {
            let (root, place) = lab(&format!("theirs-{}", at.replace('/', "-")));
            let web = place.join("web");
            write(&web.join(".git"), "gitdir: /elsewhere\n");
            // More to name than a card or a look takes, before it.
            for n in 0..2 * NAMES {
                write(&place.join(format!("{n}.md")), "mine\n");
            }
            // Git reads nothing here, and so can't say that nothing is lost.
            write(&place.join(at).join(".git/HEAD"), "ref: refs/heads/main\n");
            assert_eq!(changed(&place, Some(&root), Some(now()), &[&web]), Err(format!("There is another Git repository in {at}. Move it out first.")));
            assert!(!untouched(&place, Some(&root), Some(now()), &[&web]));
            let _ = fs::remove_dir_all(root.parent().unwrap());
        }
    }

    #[test]
    fn nothing_is_untouched_once_anything_was_made_there() {
        let (root, place) = lab("untouched");
        for name in ["README.md", "build/deploy.sh", "same.md"] {
            write(&root.join(name), "one\n");
        }
        assert!(of(root.to_str().unwrap()).copy(root.to_str().unwrap(), &place).is_empty());
        let made = now();
        let web = place.join("more/web");
        write(&web.join(".git"), "gitdir: /elsewhere\n");
        write(&web.join("src/main.rs"), "its own\n");
        let still = |root: Option<&Path>| untouched(&place, root, Some(made), &[&web]);
        // As it was laid out, also once the project's own changed; what macOS
        // leaves, and one written again as it was, are nobody's work.
        write(&root.join("README.md"), "another\n");
        write(&place.join(".DS_Store"), "looked at\n");
        write(&place.join("same.md"), "one\n");
        assert!(still(Some(&root)));
        for (name, text) in [("out/report.md", "asked for\n"), ("node_modules/x/index.js", "fetched\n"), ("run.log", "said\n"), ("empty", ""), ("more/notes.md", "mine\n")] {
            write(&place.join(name), text);
            assert!(!still(Some(&root)), "{name}");
            let first = place.join(name.split('/').next().unwrap());
            if name.starts_with("more/") { fs::remove_file(place.join(name)).unwrap() } else if first.is_dir() { fs::remove_dir_all(first).unwrap() } else { fs::remove_file(first).unwrap() }
            assert!(still(Some(&root)), "{name}");
        }
        fs::create_dir(place.join("empty")).unwrap();
        assert!(!still(Some(&root)), "a folder of its own");
        fs::remove_dir(place.join("empty")).unwrap();
        write(&place.join("build/deploy.sh"), "two\n");
        assert!(!still(Some(&root)), "a copy that was changed");
        fs::remove_dir_all(place.join("build")).unwrap();
        assert!(still(Some(&root)) && !still(None), "beside repositories where nothing was copied");
        let _ = fs::remove_dir_all(root.parent().unwrap());
    }
}
