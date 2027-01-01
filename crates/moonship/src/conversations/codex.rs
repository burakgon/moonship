//! Codex names each conversation a person had in `session_index.jsonl`, a
//! line whenever one is named, the last of an id counting; programs' (`codex
//! exec`) and sub-agents' are not there. Its record, under the day it was
//! begun, says on its first line where it works.
use super::{Conversation, Held, Memo, MOST, Told};
use crate::chat::js::J;
use std::collections::{HashMap, HashSet};
use std::io::{self, BufRead, BufReader, Read};
use std::path::{Path, PathBuf};

/// How much of the index is read, from its end: the newest are there. More of
/// it where those are too few, as a conversation named over and over has many
/// lines, and for the one that is asked for.
const INDEX: u64 = 1 << 20;

/// How much of a record's first line is read: its folder is near its
/// beginning, in a line of tens of kilobytes, and at its end the branch.
const HEAD: u64 = 256 << 10;

/// Its own folder: `CODEX_HOME`, else `~/.codex`.
pub(super) fn home() -> Option<PathBuf> {
    crate::agents::Agent::Codex.home()
}

pub(super) fn read(home: &Path, memo: &mut Memo, only: Option<&str>) -> Vec<Conversation> {
    let index = super::from_its_end(&home.join("session_index.jsonl"), INDEX, |lines| names(&lines, only), |named| named.len() >= only.map_or(MOST, |_| 1));
    let mut named = memo.had("codex", index).unwrap_or_default();
    named.truncate(MOST);
    // Each day's folder listed once.
    let days: HashSet<PathBuf> = named.iter().filter_map(|(id, _)| Some(crate::codex::days(home, crate::codex::begun(id)?))).flatten().collect();
    let records: HashMap<String, PathBuf> = days
        .iter()
        .flat_map(|day| memo.within("codex", day))
        .filter_map(|entry| crate::codex::record(&entry))
        // One edited has further records: the first, plain one says it all.
        .filter(|(id, record)| record.file_name().is_some_and(|name| name.to_string_lossy().ends_with(&format!("-{id}.jsonl"))))
        .collect();
    named
        .into_iter()
        .filter_map(|(id, name)| {
            let record = records.get(&id)?;
            let Told { folder, branch, .. } = memo.of("codex", record, |_| begun(record))?;
            let used = std::fs::metadata(record).ok()?.modified().ok().map_or(0, super::ms);
            Some(Conversation { agent: "codex", title: super::titled(&name)?, id, folder, branch, used, running: false, profile: String::new(), file: record.clone(), journal: None })
        })
        .collect()
}

/// Each conversation that these lines of the index name, or the one that is
/// asked for, by its last line: the later that is, the newer, and first here.
fn names(lines: &[String], only: Option<&str>) -> Vec<(String, String)> {
    let (mut named, mut known) = (Vec::new(), HashSet::new());
    for line in lines.iter().rev() {
        // Most lines of a long one tell of one that a later line names.
        let new = |id: &String| crate::resume::uuid(id) && only.is_none_or(|only| only == id) && !known.contains(id);
        let Some(id) = super::strings(line, "id").next().filter(new) else { continue };
        let Some(name) = J::parse_agent(line).and_then(|told| told.str("thread_name").map(str::to_owned)) else { continue };
        known.insert(id.clone());
        named.push((id, name));
    }
    named
}

/// Where a conversation works, the first `cwd` of its record's first line,
/// the session's, and the branch it was begun on. None for a session Codex
/// made for its own reviewer, which is no conversation of the person's: its
/// record says so, whatever its name (`thread_source` "guardian_review",
/// from a sub-agent "guardian", protocol.rs `SessionMeta`), and Codex's own
/// list leaves it out.
fn begun(record: &Path) -> io::Result<Option<Told>> {
    let mut line = Vec::new();
    BufReader::new(std::fs::File::open(record)?.take(HEAD)).read_until(b'\n', &mut line)?;
    Ok(told(&String::from_utf8_lossy(&line)))
}

fn told(line: &str) -> Option<Told> {
    if !line.contains(r#""type":"session_meta""#) {
        return None;
    }
    let payload = line.find(r#""payload":{"#)?;
    let told = |key: &str| super::strings(&line[payload..], key).next();
    if told("thread_source").as_deref() == Some("guardian_review") || line[payload..].contains(r#""source":{"subagent":{"other":"guardian"}}"#) {
        return None;
    }
    let folder = super::strings(&line[payload..], "cwd").next().filter(|cwd| cwd.starts_with('/'))?;
    // What Codex was told to be may hold such words too: Git's own come
    // behind it.
    let branch = line.rfind(r#""git":{"#).and_then(|git| super::strings(&line[git..], "branch").next()).unwrap_or_default();
    Some(Told { folder, branch, ..Told::default() })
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
