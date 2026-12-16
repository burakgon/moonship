//! Git's stash belongs to all the worktrees. Before asking Git to move
//! any files, give this deletion a random name in both places. There is
//! no interval after a successful push in which we still need to write
//! down which entry it made.
use super::{Result, UNREADABLE, shift, stash, sys, visible};
use crate::review::history;
use std::fs;
use std::path::{Path, PathBuf};

const CHECK: &str = "An interrupted deletion needs attention. Check this worktree and Git’s stash in a Terminal.";
const STASHED: &str = "Git couldn’t restore all the files. Check the workspace and its entry in Git’s stash.";

pub(super) struct Waiting {
    pub dir: PathBuf,
    tag: String,
}

fn prefix(folder: &Path) -> Result<String> {
    let name = folder.file_name().and_then(|s| s.to_str()).ok_or(UNREADABLE)?;
    Ok(format!(".deleting-{name}"))
}

impl Waiting {
    pub fn new(folder: &Path) -> Result<Self> {
        if let Some(earlier) = Self::find(folder)? {
            return Err(format!("An earlier deletion left {}. Check that folder first.", visible(earlier.dir.as_os_str())));
        }
        let tag = crate::consult::receipt().map_err(|_| UNREADABLE)?;
        let dir = folder.with_file_name(format!("{}.{tag}", prefix(folder)?));
        Ok(Self { dir, tag })
    }

    fn find(folder: &Path) -> Result<Option<Self>> {
        let prefix = prefix(folder)?;
        let entries = match fs::read_dir(folder.parent().ok_or(UNREADABLE)?) {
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
        let restored = self.restore();
        if shift(from, &self.dir, folder).is_err() {
            return Err(format!("{CHECK} The folder is at {}.", visible(self.dir.as_os_str())));
        }
        restored
    }
}

pub(crate) fn recover(folder: &Path) -> Result<()> {
    if folder.symlink_metadata().is_ok() {
        return Ok(());
    }
    let Some(waiting) = Waiting::find(folder)? else { return Ok(()) };
    // Two clients may request a preview together after a crash.
    let dir = sys::document::folder(&waiting.dir).map_err(|_| CHECK)?;
    if !sys::try_lock(&dir).unwrap_or(false)
        || !sys::document::read(&dir, ".git").is_ok_and(|file| file.metadata().is_ok_and(|m| m.is_file()))
    {
        return Err(CHECK.into());
    }
    waiting.back(&waiting.dir, folder)
}
