//! Pi writes each conversation to a file of its own under `sessions` in its
//! folder, one folder for each folder it worked in: a header that says the
//! conversation and the folder, then a line for each entry. The first
//! message titles it, unless it was named (`session_info`); the file's time
//! says when it was used last.
use super::{Conversation, FAR, Held, Memo, MOST, Told};
use crate::chat::js::J;
use std::collections::HashSet;
use std::io::{self, BufRead, BufReader, Read};
use std::path::{Path, PathBuf};

/// How much of a file's beginning is read for its header.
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
    for folder in memo.within("pi", &home.join("sessions")) {
        for path in memo.within("pi", &folder.path()).iter().map(std::fs::DirEntry::path) {
            let Some(id) = id_of(&path) else { continue };
            if only.is_some_and(|only| only != id) {
                continue;
            }
            let Some(used) = memo.had("pi", std::fs::metadata(&path)).filter(std::fs::Metadata::is_file).and_then(|m| m.modified().ok()).map(super::ms) else { continue };
            files.push((path, used, id));
        }
    }
    files.sort_by_key(|(_, used, _)| std::cmp::Reverse(*used));
    files.truncate(MOST);
    files
        .into_iter()
        .filter_map(|(path, used, id)| {
            let Told { folder, title, branch } = memo.of("pi", &path, |len| said(&path, len, &id))?;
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
fn said(path: &Path, len: u64, id: &str) -> io::Result<Option<Told>> {
    let mut file = BufReader::new(std::fs::File::open(path)?);
    let mut line = Vec::new();
    let mut at = (&mut file).take(HEAD).read_until(b'\n', &mut line)? as u64;
    let header = J::parse_agent(&String::from_utf8_lossy(&line)).filter(|header| header.str("type") == Some("session") && header.str("id") == Some(id));
    let Some(folder) = header.as_ref().and_then(|header| header.str("cwd")).filter(|cwd| cwd.starts_with('/')) else { return Ok(None) };
    // The name it was given last, where it was given one.
    let named = |entry: &J| entry.str("name").filter(|_| entry.str("type") == Some("session_info")).and_then(super::titled);
    let mut title = super::last_lines(path, len, TAIL)?.iter().rev().filter(|line| line.contains(r#""session_info""#)).find_map(|line| named(&J::parse_agent(line)?));
    // Else its first message, however far that goes: it may have pictures.
    while title.is_none() && at < FAR {
        line.clear();
        let read = (&mut file).take(FAR - at).read_until(b'\n', &mut line)? as u64;
        if read == 0 {
            return Ok(None);
        }
        at += read;
        title = J::parse_agent(&String::from_utf8_lossy(&line)).and_then(|entry| first(&entry).or_else(|| named(&entry)));
    }
    Ok(Some(Told { folder: folder.to_owned(), title: title.unwrap_or_else(|| super::nameless("pi")), ..Told::default() }))
}

/// The words of a message of the person's, as a title.
fn first(entry: &J) -> Option<String> {
    let message = entry.get("message").filter(|m| entry.str("type") == Some("message") && m.str("role") == Some("user"))?;
    match message.get("content")? {
        J::Str(text) => super::titled(text),
        J::Arr(parts) => parts.iter().filter(|p| p.str("type") == Some("text")).find_map(|p| super::titled(p.str("text")?)),
        _ => None,
    }
}

/// Pi holds no file open while it works on a conversation: none is known
/// to run outside Moonship.
pub(super) fn running(_home: &Path, _held: &Held) -> HashSet<String> {
    HashSet::new()
}
