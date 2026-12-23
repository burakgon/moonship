//! Codex names each conversation a person had in `session_index.jsonl`, a
//! line whenever one is named, the last of an id counting; programs' (`codex
//! exec`) and sub-agents' are not there. Its record, under the day it was
//! begun, says on its first line where it works.
use super::{Conversation, Held, Memo, MOST};
use crate::chat::js::J;
use std::collections::{HashMap, HashSet};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

/// How much of the index is read, from its end: the newest are there.
const INDEX: u64 = 1 << 20;

/// How much of a record's first line is read: its folder is near its
/// beginning, in a line of tens of kilobytes.
const HEAD: u64 = 8 << 10;

/// Its own folder: `CODEX_HOME`, else `~/.codex`.
pub(super) fn home() -> Option<PathBuf> {
    crate::agents::Agent::Codex.home()
}

pub(super) fn read(home: &Path, memo: &mut Memo, only: Option<&str>) -> Vec<Conversation> {
    // Each named conversation, by where its last line is: the later, the
    // newer.
    let mut named: HashMap<String, (usize, String)> = HashMap::new();
    for (at, line) in index(home).lines().enumerate() {
        let Some(told) = J::parse_agent(line) else { continue };
        let (Some(id), Some(name)) = (told.str("id"), told.str("thread_name")) else { continue };
        if crate::resume::uuid(id) && only.is_none_or(|only| only == id) {
            named.insert(id.to_owned(), (at, name.to_owned()));
        }
    }
    let mut named: Vec<_> = named.into_iter().collect();
    named.sort_by_key(|(_, (at, _))| std::cmp::Reverse(*at));
    named.truncate(MOST);
    // Each day's folder listed once.
    let days: HashSet<u64> = named.iter().filter_map(|(id, _)| Some(crate::codex::begun(id)? / 86_400_000)).collect();
    let records: HashMap<String, PathBuf> = days
        .into_iter()
        .flat_map(|day| crate::codex::records(home, day * 86_400_000))
        // One edited has further records: the first, plain one says it all.
        .filter(|(id, record)| record.file_name().is_some_and(|name| name.to_string_lossy().ends_with(&format!("-{id}.jsonl"))))
        .collect();
    named
        .into_iter()
        .filter_map(|(id, (_, name))| {
            let record = records.get(&id)?;
            let (folder, _) = memo.of(record, |_| Some((folder(record)?, String::new())))?;
            let used = std::fs::metadata(record).ok()?.modified().ok().map_or(0, super::ms);
            Some(Conversation { agent: "codex", title: super::titled(&name)?, id, folder, used, running: false, profile: String::new(), file: record.clone(), journal: None })
        })
        .collect()
}

/// The end of the index, from its first whole line.
fn index(home: &Path) -> String {
    let path = home.join("session_index.jsonl");
    let len = std::fs::metadata(&path).map_or(0, |meta| meta.len());
    super::last_lines(&path, len, INDEX).join("\n")
}

/// Where a conversation works: the first `cwd` of its record's first line,
/// the session's. None for a session Codex made for its own reviewer, which
/// is no conversation of the person's: its record says so, whatever its
/// name (`thread_source` "guardian_review", from a sub-agent "guardian",
/// protocol.rs `SessionMeta`), and Codex's own list leaves it out.
fn folder(record: &Path) -> Option<String> {
    let mut file = std::fs::File::open(record).ok()?;
    file.seek(SeekFrom::Start(0)).ok()?;
    let mut head = Vec::new();
    file.take(HEAD).read_to_end(&mut head).ok()?;
    let head = String::from_utf8_lossy(&head);
    let line = head.split('\n').next()?;
    if !line.contains(r#""type":"session_meta""#) {
        return None;
    }
    let payload = line.find(r#""payload":{"#)?;
    let told = |key: &str| super::strings(&line[payload..], key).next();
    if told("thread_source").as_deref() == Some("guardian_review") || line[payload..].contains(r#""source":{"subagent":{"other":"guardian"}}"#) {
        return None;
    }
    super::strings(&line[payload..], "cwd").next().filter(|cwd| cwd.starts_with('/'))
}

/// Where a Codex that runs by itself holds the lock of the conversation it
/// writes.
pub(super) fn locks(home: &Path) -> Option<PathBuf> {
    Some(home.join("thread-writer-locks")).filter(|folder| folder.is_dir())
}

/// Those that a Codex running by itself holds: one on the server all of a
/// person's Codex share is made for several clients, and resuming it joins
/// it there.
pub(super) fn running(home: &Path, held: &Held) -> HashSet<String> {
    let Some(folder) = locks(home) else { return HashSet::new() };
    held.in_folder(&folder).filter(|(_, pid)| !crate::codex::serves(*pid)).map(|(id, _)| id.to_owned()).collect()
}
