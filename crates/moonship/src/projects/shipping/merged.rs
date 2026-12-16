//! A positive result from GitHub can outlive the remote branch. The
//! deletion worker reads only local evidence and never asks the network.
use super::{remote::Pull, ship};
use crate::projects::catalog::read_private;
use crate::restore;
use std::path::PathBuf;

fn path(id: &str) -> Option<PathBuf> {
    if !crate::projects::valid_id(id) {
        return None;
    }
    let mut path = restore::path()?.into_os_string();
    path.push(format!(".projects.{id}.merged"));
    Some(path.into())
}

pub(super) fn observe(id: &str, push: &ship::Push, pull: &Pull) {
    let (head, digest) = push.merged_tip(id);
    if pull.state == "merged" && pull.head == head && pull.base != push.target
        && let Some(path) = path(id)
        && read_private(&path, 32).ok().flatten().as_deref() != Some(&digest)
    {
        let _ = restore::write(&path, &digest);
    }
}

/// Absence, corruption, a different checkout or a new tip all leave
/// the ordinary local test for unreachable commits in charge.
pub(in crate::projects) fn tip(id: &str, folder: &str, branch: &str) -> Option<String> {
    let saved = read_private(&path(id)?, 32).ok()??;
    let push = ship::push_preview(folder).ok()?;
    let (head, expected) = push.merged_tip(id);
    (push.branch == branch && saved == expected).then(|| head.to_owned())
}

pub(in crate::projects) fn forget(id: &str) {
    if let Some(path) = path(id) {
        let _ = std::fs::remove_file(path);
    }
}
