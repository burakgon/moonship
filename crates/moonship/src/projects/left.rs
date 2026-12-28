//! What of a project another computer would not get by cloning it (0.50): the
//! commits that are on no remote, the changed files, and those with a key or a
//! password in them, which Git leaves out on purpose. Of those a person can
//! have one copied to a clone, each by its name and nothing beside them.
use super::checkout;
use super::tools::git;
use crate::chat::js::J;
use crate::review::ship::steps::{SECRETS, called};
use crate::sys::document;
use std::io::Read;
use std::path::Path;
use std::time::Duration;

/// The names of files that show what a private one looks like: they have no
/// key in them, and are in the repository.
const SAMPLES: &[&str] = &["*.example", "*.sample", "*.template", "*.dist", "*.defaults"];
/// Folders of what others made, ignored or not: a key in one is theirs.
const OTHERS: &[&str] = &["node_modules", "vendor", "target", "dist", "build", ".venv", "venv", "Pods", "DerivedData"];
/// How many such files are told, and how large one is at most.
const MOST: usize = 50;
const LARGEST: u64 = 512 << 10;
/// So long one Git of the few asked here has.
const WAIT: Duration = Duration::from_secs(3);
/// Said where a file is asked for that is none of those told.
const NONE: &str = "That file is none of those that stay behind.";

/// A private file of a project: its path in it, how large it is, and whether
/// Git ignores it.
pub(super) struct Private {
    pub path: String,
    pub size: u64,
    pub ignored: bool,
}

/// Whether the file at `path` is called as one with a key in it is.
pub(super) fn secret(path: &str) -> bool {
    called(SECRETS, path) && !called(SAMPLES, path)
}

/// The private files of the project at `root`: what Git ignores or does not
/// know and is called as a file with a key in it is, those nearest to its top
/// first. A folder that is left out whole is not looked through.
pub(super) fn private(root: &Path) -> Vec<Private> {
    let mut all: Vec<Private> = Vec::new();
    for ignored in [true, false] {
        let args: &[&str] = if ignored { &["ls-files", "-z", "--others", "--ignored", "--exclude-standard", "--directory"] } else { &["ls-files", "-z", "--others", "--exclude-standard", "--directory"] };
        let names = git(root, args, WAIT).unwrap_or_default();
        for path in names.split('\0').filter(|path| !path.is_empty() && !path.ends_with('/') && secret(path)) {
            let theirs = path.split('/').any(|part| OTHERS.contains(&part));
            let file = root.join(path).symlink_metadata().ok().filter(|meta| meta.is_file() && meta.len() <= LARGEST);
            if let Some(meta) = file.filter(|_| !theirs) {
                all.push(Private { path: path.to_owned(), size: meta.len(), ignored });
            }
        }
    }
    all.sort_by_cached_key(|file| (file.path.matches('/').count(), file.path.clone()));
    all.truncate(MOST);
    all
}

/// `projects left FOLDER`: of a project without Git nothing is told, as it is
/// nowhere else.
pub(super) fn answer(root: &str) -> Result<String, String> {
    let folder = Path::new(root);
    if checkout::describe(root).is_none() {
        return Ok(J::obj().with("version", 1u64).with("commits", 0u64).with("changed", 0u64).with("private", J::Arr(Vec::new())).text());
    }
    // Of every branch, and of a commit that is checked out without one.
    let count = |heads: &[&str]| git(folder, &[&["rev-list", "--count"], heads, &["--not", "--remotes"]].concat(), WAIT)?.trim().parse::<u64>().ok();
    let commits = count(&["--branches", "HEAD"]).or_else(|| count(&["--branches"])).unwrap_or(0);
    let private = private(folder);
    // One that Git would take is told by its name alone.
    let changed = crate::review::uncommitted(folder).unwrap_or(0).saturating_sub(private.iter().filter(|file| !file.ignored).count());
    let files = private.into_iter().map(|file| J::obj().with("path", file.path).with("size", file.size)).collect();
    Ok(J::obj().with("version", 1u64).with("commits", commits).with("changed", changed).with("private", J::Arr(files)).text())
}

/// `projects left-file FOLDER PATH`: one of exactly those, for a person.
pub(super) fn file(root: &str, path: &str) -> Result<String, String> {
    let folder = Path::new(root);
    if !private(folder).iter().any(|file| file.path == path) {
        return Err(NONE.into());
    }
    let bytes = read(folder, path).map_err(|_| format!("{path} could not be read."))?;
    Ok(J::obj().with("version", 1u64).with("data", crate::resume::encoded(&bytes)).text())
}

/// The file at `path` in `root`, through no link that was put in its way.
pub(super) fn read(root: &Path, path: &str) -> std::io::Result<Vec<u8>> {
    let mut folder = document::folder(root)?;
    let mut parts = path.split('/');
    let name = parts.next_back().unwrap_or_default();
    for part in parts {
        folder = document::directory(&folder, part)?;
    }
    let file = document::read(&folder, name)?;
    let meta = file.metadata()?;
    if !meta.is_file() || meta.len() > LARGEST {
        return Err(std::io::ErrorKind::InvalidInput.into());
    }
    let mut bytes = Vec::new();
    file.take(LARGEST + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > LARGEST { Err(std::io::ErrorKind::InvalidInput.into()) } else { Ok(bytes) }
}
