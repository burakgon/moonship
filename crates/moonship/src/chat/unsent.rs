//! What a chat that followed an agent in its Terminal had of the person's
//! and could not type there before it ended: kept on this computer by the
//! agent's conversation, beside the journals, until the next chat of that
//! conversation here takes it in, where every window and phone shows it,
//! not sent, with its words. The follower's own journal goes with it; this
//! does not.
//!
//! `<state>/chats/unsent/<agent>-<session>.json`: a list of `user` items as
//! the journal has them, without `at` and `turn`, each `failed` with its
//! `why`. A chat that takes it in renames it `<agent>-<session>.<pid>.<n>.taken`
//! and removes that only once it has them kept: a claim of a chat that no
//! longer runs is the next one's to take. Beside it, in `chats/draft`, is
//! what stood in the field of such a chat (`Talk::take_draft`).

use super::js::J;
use std::io::Write;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::PathBuf;

/// Why a message still on its way to the Terminal was not typed there.
pub const NOT_TYPED: &str = "The chat of its Terminal ended before it was typed there.";

/// No more are kept of one conversation: the oldest go.
const MOST: usize = 50;
/// How long they are kept for a conversation never shown again, as a
/// journal is after its tab closed.
const KEPT: std::time::Duration = std::time::Duration::from_secs(30 * 24 * 60 * 60);

/// Where what outlives a chat of a Terminal is kept of `session` of `agent`:
/// `<state>/chats/<kind>/<agent>-<session>.json`; nothing for a name that is
/// not one. The person's state folder's, beside the journals of the chats in
/// Terminals, wherever this program keeps its own: a chat in a Terminal is
/// told no `MOONSHIP_RESTORE`, a follower the window started may be. The
/// one keeps it and the other, a chat its conversation is resumed in, takes
/// it: both find it here.
pub(super) fn place(kind: &str, agent: &str, session: &str) -> Option<PathBuf> {
    let named = |s: &str| !s.is_empty() && s.len() <= 128 && !s.starts_with('.') && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
    if !named(agent) || !named(session) {
        return None;
    }
    Some(state()?.join("chats").join(kind).join(format!("{agent}-{session}.json")))
}

#[cfg(not(test))]
fn state() -> Option<PathBuf> {
    let file = crate::restore::path_of(None, std::env::var_os("XDG_STATE_HOME").as_deref(), std::env::var_os("HOME").as_deref())?;
    file.parent().map(std::path::Path::to_path_buf)
}

/// One of their own for the tests of this program's parts: none of them
/// reads or writes the person's. It goes as the tests end.
#[cfg(test)]
pub(crate) fn state() -> Option<PathBuf> {
    fn own() -> PathBuf {
        std::env::temp_dir().join(format!("moonship-state-{}", std::process::id()))
    }
    extern "C" fn gone() {
        let _ = std::fs::remove_dir_all(own());
    }
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| crate::sys::at_exit(gone));
    Some(own())
}

fn path(agent: &str, session: &str) -> Option<PathBuf> {
    place("unsent", agent, session)
}

/// Makes `folder`, for its owner alone, where it is not there yet.
pub(super) fn folder(folder: &std::path::Path) -> Result<(), String> {
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(folder).map_err(|e| e.to_string())
}

/// As `place_whole`, and lets go of what was kept there for conversations not
/// shown again for thirty days.
pub(super) fn write(path: &std::path::Path, text: &str) -> Result<(), String> {
    let folder = path.parent().ok_or("no folder to keep it in")?;
    self::folder(folder)?;
    forget_old(folder);
    place_whole(path, text)
}

fn beside(path: &std::path::Path, pid: u32) -> PathBuf {
    path.with_extension(format!("{pid}.part"))
}

/// What program `pid` was writing for `path` as it was ended goes.
pub(super) fn none_beside(path: &std::path::Path, pid: u32) {
    let _ = std::fs::remove_file(beside(path, pid));
}

/// Writes `text` at `path`, for its owner alone, whole or not at all:
/// beside it, then put in its place.
pub(super) fn place_whole(path: &std::path::Path, text: &str) -> Result<(), String> {
    let beside = beside(path, std::process::id());
    let written = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&beside)
        .and_then(|mut file| file.write_all(text.as_bytes()).and_then(|()| file.sync_all()))
        .and_then(|()| std::fs::rename(&beside, path));
    if let Err(e) = written {
        let _ = std::fs::remove_file(&beside);
        return Err(e.to_string());
    }
    Ok(())
}

/// What is kept at `path`: nothing where there is no list.
fn read(path: &std::path::Path) -> Vec<J> {
    let text = std::fs::read(path).ok().and_then(|bytes| String::from_utf8(bytes).ok()).unwrap_or_default();
    match J::parse(&text) {
        Some(J::Arr(items)) => items.into_iter().filter(|item| item.str("id").is_some() && item.str("kind") == Some("user")).collect(),
        _ => Vec::new(),
    }
}

/// Keeps `items` for the conversation `session` of `agent`, after what is
/// kept of it already; one of the same id takes the place of the one kept.
pub fn keep(agent: &str, session: &str, items: Vec<J>) -> Result<(), String> {
    if items.is_empty() {
        return Ok(());
    }
    let path = path(agent, session).ok_or("this conversation has no name to keep them by")?;
    let mut kept = read(&path);
    kept.retain(|k| !items.iter().any(|item| item.str("id") == k.str("id")));
    kept.extend(items);
    let kept = kept.split_off(kept.len().saturating_sub(MOST));
    write(&path, &J::Arr(kept).text())
}

/// What is kept for the conversation `session` of `agent`, and what chats
/// that ended before they kept again what they took of it had claimed:
/// each claimed under a name of this program's own, so that of two chats
/// that start together one takes it whole and the other none. The items,
/// and the claims, for [`let_go`] once the chat has them kept.
pub fn take(agent: &str, session: &str) -> (Vec<J>, Vec<PathBuf>) {
    let (mut items, mut claims) = (Vec::new(), Vec::new());
    let Some(path) = path(agent, session) else { return (items, claims) };
    let (Some(folder), Some(name)) = (path.parent(), path.file_stem().and_then(|n| n.to_str())) else { return (items, claims) };
    let own = std::process::id();
    let mut found = vec![path.clone()];
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        // `<name>.<pid>.<n>.taken`, of a pid that no longer runs.
        let file = entry.file_name();
        let middle = file.to_str().and_then(|f| f.strip_prefix(name)?.strip_prefix('.')?.strip_suffix(".taken"));
        let pid = middle.and_then(|m| m.split_once('.').filter(|(_, n)| n.parse::<u32>().is_ok())).and_then(|(pid, _)| pid.parse::<u32>().ok());
        if pid.is_some_and(|pid| pid != own && i32::try_from(pid).is_ok_and(|pid| crate::sys::process(pid).is_none())) {
            found.push(entry.path());
        }
    }
    for (n, from) in found.into_iter().enumerate() {
        let claim = folder.join(format!("{name}.{own}.{n}.taken"));
        if std::fs::rename(&from, &claim).is_ok() {
            items.extend(read(&claim));
            claims.push(claim);
        }
    }
    (items, claims)
}

/// The chat has kept what it took, in its journal or anew for the next:
/// its claims go.
pub fn let_go(claims: Vec<PathBuf>) {
    for claim in claims {
        let _ = std::fs::remove_file(claim);
    }
}

/// Lets go of what was kept for conversations not shown again for 30 days.
fn forget_old(folder: &std::path::Path) {
    let now = std::time::SystemTime::now();
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let old = entry.metadata().and_then(|m| m.modified()).is_ok_and(|at| now.duration_since(at).is_ok_and(|age| age > KEPT));
        if old {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}
