//! Git's stash belongs to all the worktrees. Before asking Git to move
//! any files, give this deletion a random name in both places. There is
//! no interval after a successful push in which we still need to write
//! down which entry it made.
use super::{Result, UNREADABLE, leftover, shift, stash, sys, visible};
use crate::review::history;
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

const CHECK: &str = "An interrupted deletion needs attention. Check this worktree and Git’s stash in a Terminal.";
const STASHED: &str = "Git couldn’t restore all the files. Check the workspace and its entry in Git’s stash.";

pub(super) struct Waiting {
    pub dir: PathBuf,
    tag: String,
}

/// Where a folder waits, and how its name begins there: beside itself; and
/// one in the folder of a `work` beside that, by a sign of its way in it, so
/// that it never stands in another repository.
fn beside(folder: &Path, work: Option<&Path>) -> Result<(PathBuf, String)> {
    let way = work.and_then(|work| Some((work, folder.strip_prefix(work).ok().filter(|way| !way.as_os_str().is_empty())?)));
    let (at, sign) = match way {
        Some((work, way)) => {
            let [a, b, c, d, ..] = sys::sha256(way.as_os_str().as_bytes());
            (work, format!(".{a:02x}{b:02x}{c:02x}{d:02x}"))
        }
        None => (folder, String::new()),
    };
    let name = at.file_name().and_then(|s| s.to_str()).ok_or(UNREADABLE)?;
    Ok((at.parent().ok_or(UNREADABLE)?.into(), format!(".deleting-{name}{sign}")))
}

impl Waiting {
    pub fn new(folder: &Path, work: Option<&Path>) -> Result<Self> {
        if let Some(earlier) = Self::find(folder, work)? {
            return Err(format!("An earlier deletion left {}. Check that folder first.", visible(earlier.dir.as_os_str())));
        }
        let tag = crate::consult::receipt().map_err(|_| UNREADABLE)?;
        let (at, prefix) = beside(folder, work)?;
        Ok(Self { dir: at.join(format!("{prefix}.{tag}")), tag })
    }

    fn find(folder: &Path, work: Option<&Path>) -> Result<Option<Self>> {
        let (at, prefix) = beside(folder, work)?;
        let entries = match fs::read_dir(at) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            other => other.map_err(|_| CHECK)?,
        };
        let mut found = None;
        for entry in entries {
            let entry = entry.map_err(|_| CHECK)?;
            let name = entry.file_name();
            let Some(rest) = name.to_str().and_then(|s| s.strip_prefix(&prefix)) else { continue };
            // Before tagged deletions a waiting folder had only the prefix.
            let tag = match rest.strip_prefix('.') {
                Some(tag) if tag.len() == 32 && tag.bytes().all(|c| c.is_ascii_hexdigit()) => tag,
                None if rest.is_empty() => "",
                _ => continue,
            };
            if found.is_some() || !entry.file_type().is_ok_and(|t| t.is_dir()) {
                return Err(CHECK.into());
            }
            found = Some(Self { dir: entry.path(), tag: tag.into() });
        }
        Ok(found)
    }

    pub fn push(&self, name: &str) -> Result<()> {
        let message = format!("{name} [{}]", self.tag);
        stash(&self.dir, &["push", "--quiet", "--include-untracked", "--message", &message])?;
        Ok(())
    }

    fn restore(&self) -> Result<()> {
        if self.tag.is_empty() {
            return Ok(());
        }
        let tag = format!("[{}]", self.tag);
        let rows = stash(&self.dir, &[
            "list", "--format=%H %P%x00%gs", "--fixed-strings", &format!("--grep-reflog={tag}"), "-2",
        ]).map_err(|_| STASHED)?;
        let mut rows = std::str::from_utf8(&rows).map_err(|_| STASHED)?.lines();
        // Stopped before the push, or there was no work to stash.
        let Some(row) = rows.next() else { return Ok(()) };
        let (objects, message) = row.split_once('\0').ok_or(STASHED)?;
        let mut ids = objects.split(' ');
        let oid = ids.next().filter(|s| history::oid(s)).ok_or(STASHED)?;
        let parent = ids.next().ok_or(STASHED)?;
        let current = super::git(&self.dir, &["rev-parse", "--verify", "HEAD"], None, super::FAILED).map_err(|_| STASHED)?;
        if rows.next().is_some() || !message.ends_with(&tag) || current.strip_suffix(b"\n") != Some(parent.as_bytes()) {
            return Err(STASHED.into());
        }
        // Never pop. Even after looking up the exact entry the list can
        // move again. Keep its backup, including after a partial apply.
        stash(&self.dir, &["apply", "--quiet", "--index", oid]).map(drop).map_err(|_| STASHED.into())
    }

    pub fn back(&self, from: &Path, folder: &Path) -> Result<()> {
        // Git would move it into a folder that is there.
        if !vacant(folder) {
            let [here, there] = [&self.dir, folder].map(|at| visible(at.as_os_str()));
            return Err(format!("A deletion that was cut off left its files at {here}. There are others at {there} by now: move those away first."));
        }
        let restored = self.restore();
        if let Some(parent) = folder.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if shift(from, &self.dir, folder).is_err() {
            return Err(format!("{CHECK} The folder is at {}.", visible(self.dir.as_os_str())));
        }
        restored
    }
}

/// Whether nothing stands at `folder`. An empty folder may keep a place in a
/// repository around it: it goes, with what the system and tools leave in any
/// folder that somebody looks at.
fn vacant(folder: &Path) -> bool {
    if folder.symlink_metadata().is_ok_and(|meta| meta.is_dir()) {
        let names: Vec<_> = fs::read_dir(folder).into_iter().flatten().flatten().collect();
        let left = |entry: &fs::DirEntry| entry.file_type().is_ok_and(|kind| kind.is_file()) && leftover(&entry.path()) && entry.path().extension().is_none_or(|end| end != "log");
        if names.iter().all(left) {
            names.iter().for_each(|entry| drop(fs::remove_file(entry.path())));
            let _ = fs::remove_dir(folder);
        }
    }
    folder.symlink_metadata().is_err()
}

/// Puts a worktree back that a deletion set aside and did not finish. Of
/// several in one `work` an outer one is asked for before those inside it.
pub(crate) fn recover(folder: &Path, work: Option<&Path>) -> Result<()> {
    if folder.join(".git").symlink_metadata().is_ok() {
        return Ok(());
    }
    let Some(waiting) = Waiting::find(folder, work)? else { return Ok(()) };
    // Two clients may request a preview together after a crash.
    let dir = sys::document::folder(&waiting.dir).map_err(|_| CHECK)?;
    if !sys::try_lock(&dir).unwrap_or(false)
        || !sys::document::read(&dir, ".git").is_ok_and(|file| file.metadata().is_ok_and(|m| m.is_file()))
    {
        return Err(format!("{CHECK} The folder is at {}.", visible(waiting.dir.as_os_str())));
    }
    waiting.back(&waiting.dir, folder)
}
