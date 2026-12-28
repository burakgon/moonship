//! Pi writes each conversation to a file of its own under `sessions` in its
//! folder, one folder for each folder it worked in: a header that says the
//! conversation and the folder, then a line for each entry. The first
//! message titles it, unless it was named (`session_info`); the file's time
//! says when it was used last.
use super::{Conversation, Held, Memo, MOST, Told};
use crate::chat::js::J;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// How much of a file's beginning is read for its header and first message.
const HEAD: u64 = 256 << 10;
/// How much of its end is read for the name it was given last.
const TAIL: u64 = 256 << 10;

/// Its own folder: `PI_CODING_AGENT_DIR`, else `~/.pi/agent`.
pub(super) fn home() -> Option<PathBuf> {
    crate::agents::Agent::Pi.home()
}

pub(super) fn read(home: &Path, memo: &mut Memo, only: Option<&str>) -> Vec<Conversation> {
    // Every file, the newest first, at most `MOST`.
    let mut files: Vec<(PathBuf, u64, String)> = Vec::new();
    let Ok(folders) = std::fs::read_dir(home.join("sessions")) else { return Vec::new() };
    for folder in folders.flatten().map(|d| d.path()).filter(|p| p.is_dir()) {
        let Ok(entries) = std::fs::read_dir(&folder) else { continue };
        for path in entries.flatten().map(|d| d.path()) {
            let Some(id) = id_of(&path) else { continue };
            if only.is_some_and(|only| only != id) {
                continue;
            }
            let Some(used) = std::fs::metadata(&path).ok().filter(std::fs::Metadata::is_file).and_then(|m| m.modified().ok()).map(super::ms) else { continue };
            files.push((path, used, id));
        }
    }
    files.sort_by_key(|(_, used, _)| std::cmp::Reverse(*used));
    files.truncate(MOST);
    files
        .into_iter()
        .filter_map(|(path, used, id)| {
            let Told { folder, title, branch } = memo.of(&path, |len| said(&path, len, &id))?;
            Some(Conversation { agent: "pi", id, title, folder, branch, used, running: false, profile: String::new(), file: path, journal: None })
        })
        .collect()
}

/// The conversation a file is of, by its name: `<time>_<id>.jsonl`.
fn id_of(path: &Path) -> Option<String> {
    let name = path.file_name()?.to_str()?.strip_suffix(".jsonl")?;
    let (_, id) = name.rsplit_once('_')?;
    crate::resume::uuid(id).then(|| id.to_owned())
}

/// Where it works and what it is called: none of one whose header says
/// another conversation, or that has no message of the person's.
fn said(path: &Path, len: u64, id: &str) -> Option<Told> {
    let head = super::bytes(path, 0, HEAD)?;
    let head = String::from_utf8_lossy(&head);
    let mut lines = head.split('\n');
    let header = J::parse_agent(lines.next()?)?;
    if header.str("type") != Some("session") || header.str("id") != Some(id) {
        return None;
    }
    let folder = header.str("cwd").filter(|cwd| cwd.starts_with('/'))?.to_owned();
    let first = lines.filter_map(J::parse_agent).find_map(|entry| {
        let message = entry.get("message").filter(|m| entry.str("type") == Some("message") && m.str("role") == Some("user"))?;
        match message.get("content")? {
            J::Str(text) => super::titled(text),
            J::Arr(parts) => parts.iter().filter(|p| p.str("type") == Some("text")).find_map(|p| super::titled(p.str("text")?)),
            _ => None,
        }
    });
    // The name it was given last, where it was given one.
    let named = super::last_lines(path, len, TAIL)
        .iter()
        .rev()
        .filter(|line| line.contains(r#""session_info""#))
        .filter_map(|line| J::parse_agent(line))
        .find_map(|entry| entry.str("name").and_then(super::titled));
    Some(Told { folder, title: named.or(first)?, ..Told::default() })
}

/// Pi holds no file open while it works on a conversation: none is known
/// to run outside Moonship.
pub(super) fn running(_home: &Path, _held: &Held) -> HashSet<String> {
    HashSet::new()
}
