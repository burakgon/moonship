//! OpenCode keeps its conversations in a database of its own,
//! `opencode.db` in its folder of data: a row each in `session`, with its
//! title, folder and times, a sub-agent's naming its parent. It is read
//! through the system's `sqlite3`, read-only and within a few seconds;
//! where that is not there, or the database is not, nothing is listed. An
//! OpenCode before its database kept a file each under `storage/session`.
use super::{Conversation, Held, Memo, MOST};
use crate::chat::js::J;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// How long `sqlite3` may take.
const LIMIT: Duration = Duration::from_secs(5);
/// The most it may write.
const MOST_BYTES: usize = 8 << 20;

/// Its folder of data: `$XDG_DATA_HOME/opencode`, else
/// `~/.local/share/opencode`.
pub(super) fn home() -> Option<PathBuf> {
    let data = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).filter(|p| p.is_absolute());
    let data = data.or_else(|| Some(std::env::var_os("HOME").map(PathBuf::from).filter(|p| p.is_absolute())?.join(".local/share")))?;
    Some(data.join("opencode"))
}

pub(super) fn read(home: &Path, _: &mut Memo, only: Option<&str>) -> Vec<Conversation> {
    let base = std::env::var("OPENCODE_DB").ok().filter(|db| db.starts_with('/')).map(PathBuf::from);
    let db = base.unwrap_or_else(|| home.join("opencode.db"));
    let mut found = if db.is_file() { rows(&db, only) } else { files(home, only) };
    found.sort_by_key(|c| std::cmp::Reverse(c.used));
    found.truncate(MOST);
    found
}

/// Its conversations, as its database has them.
fn rows(db: &Path, only: Option<&str>) -> Vec<Conversation> {
    // The id is checked before it is in the query: OpenCode's own form.
    let only = match only {
        Some(id) if crate::resume::opencode_session(id) => format!(" AND id = '{id}'"),
        Some(_) => return Vec::new(),
        None => String::new(),
    };
    let query = format!("SELECT id, title, directory, time_updated FROM session WHERE parent_id IS NULL AND time_archived IS NULL{only} ORDER BY time_updated DESC LIMIT {MOST}");
    let mut command = std::process::Command::new("sqlite3");
    command.args(["-readonly", "-json"]).arg(db).arg(query);
    let Ok(mut run) = crate::usage::Run::start(command, &std::env::temp_dir(), false).map(|run| run.most(MOST_BYTES)) else { return Vec::new() };
    let Ok((out, Some(0))) = run.end(Instant::now() + LIMIT) else { return Vec::new() };
    parse(&out)
}

/// The rows `sqlite3 -json` printed.
pub(super) fn parse(out: &str) -> Vec<Conversation> {
    let Some(J::Arr(rows)) = J::parse_agent(out.trim()) else { return Vec::new() };
    rows.iter().filter_map(|row| conversation(row.str("id")?, row.str("title"), row.str("directory")?, row.num("time_updated"))).collect()
}

fn conversation(id: &str, title: Option<&str>, folder: &str, used: Option<f64>) -> Option<Conversation> {
    if !crate::resume::opencode_session(id) || !folder.starts_with('/') {
        return None;
    }
    let title = title.and_then(super::titled).unwrap_or_else(|| "A conversation of OpenCode's".to_owned());
    let used = used.filter(|u| u.is_finite() && *u >= 0.0).map_or(0, |u| u as u64);
    Some(Conversation { agent: "opencode", id: id.to_owned(), title, folder: folder.to_owned(), used, running: false, profile: String::new() })
}

/// Its conversations as an OpenCode before its database kept them: a
/// file each, in a folder for each project.
fn files(home: &Path, only: Option<&str>) -> Vec<Conversation> {
    let Ok(projects) = std::fs::read_dir(home.join("storage").join("session")) else { return Vec::new() };
    let mut found = Vec::new();
    for project in projects.flatten().map(|d| d.path()).filter(|p| p.is_dir()) {
        let Ok(files) = std::fs::read_dir(&project) else { continue };
        for path in files.flatten().map(|d| d.path()) {
            let Some(id) = path.file_name().and_then(|n| n.to_str()).and_then(|n| n.strip_suffix(".json")) else { continue };
            if only.is_some_and(|only| only != id) || !crate::resume::opencode_session(id) {
                continue;
            }
            let Some(told) = crate::sys::small_text(&path, 1 << 20).and_then(|text| J::parse_agent(&text)) else { continue };
            // A sub-agent's goes on with its parent.
            if told.str("parentID").is_some() {
                continue;
            }
            let used = told.get("time").and_then(|t| t.num("updated"));
            found.extend(conversation(id, told.str("title"), told.str("directory").unwrap_or_default(), used));
        }
    }
    found
}

/// Which of them an OpenCode works on is not told in its files.
pub(super) fn running(_home: &Path, _held: &Held) -> HashSet<String> {
    HashSet::new()
}
