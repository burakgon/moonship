//! OpenCode keeps its conversations in a database of its own,
//! `opencode.db` in its folder of data, a row each with its title, folder
//! and times, a sub-agent's naming its parent. OpenCode 1 has them in
//! `session`, their messages in `message` and what those say in `part`;
//! OpenCode 2 in `session_v2`, `session_message` and `session_part`. The
//! second takes over what the first left there, once, under the same names,
//! and leaves the old rows as they were: of a conversation both have, its
//! own row tells, and one the old tables alone have was deleted since,
//! unless an OpenCode 1 used it later.
//!
//! It is read through the system's `sqlite3`, read-only and within a few
//! seconds; where that is not there nothing is. An OpenCode before its
//! database kept a file each under `storage/session`.
use super::{Conversation, Held, Memo, MOST};
use crate::chat::js::J;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

/// How long `sqlite3` may take to list them.
const LIMIT: Duration = Duration::from_secs(5);
/// The most it may write then.
const MOST_BYTES: usize = 8 << 20;
/// The program its database is read with.
const SQLITE: &str = "sqlite3";

/// Its folder of data: `$XDG_DATA_HOME/opencode`, else
/// `~/.local/share/opencode`.
pub(super) fn home() -> Option<PathBuf> {
    let data = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).filter(|p| p.is_absolute());
    let data = data.or_else(|| Some(std::env::var_os("HOME").map(PathBuf::from).filter(|p| p.is_absolute())?.join(".local/share")))?;
    Some(data.join("opencode"))
}

/// Its database, where it has one: `$OPENCODE_DB`, in the folder of data
/// where that is no whole path, else `opencode.db` there.
fn database(home: &Path) -> Option<PathBuf> {
    let name = std::env::var_os("OPENCODE_DB").filter(|name| !name.is_empty()).unwrap_or_else(|| "opencode.db".into());
    Some(home.join(name)).filter(|file| file.is_file())
}

pub(super) fn read(home: &Path, _: &mut Memo, only: Option<&str>) -> Vec<Conversation> {
    let mut found = match database(home) {
        Some(file) => rows(file, only),
        None => files(home, only),
    };
    found.sort_by_key(|c| std::cmp::Reverse(c.used));
    found.truncate(MOST);
    found
}

/// `sqlite3`, to print each row it is asked for on a line of its own,
/// whatever the person's own `.sqliterc` says: none where it is not here.
fn sqlite() -> Option<Command> {
    let mut command = Command::new(crate::agents::Paths::default().find(SQLITE)?);
    // Another program may be writing: it is waited for a moment.
    command.args(["-readonly", "-batch", "-init", "/dev/null", "-noheader", "-list", "-cmd", ".timeout 1000"]);
    Some(command)
}

/// All `sqlite3` answers to `query`: none where it is not here, cannot
/// read the database or takes too long.
fn ask(file: &Path, query: &str) -> Option<String> {
    let mut command = sqlite()?;
    command.arg(file).arg(query);
    let mut run = crate::usage::Run::start(command, &std::env::temp_dir(), false).ok()?.most(MOST_BYTES);
    match run.end(Instant::now() + LIMIT) {
        Ok((out, Some(0))) => Some(out),
        _ => None,
    }
}

/// Which tables a database has.
struct Database {
    tables: HashSet<String>,
}

/// Its conversations, as its database has them.
fn rows(file: PathBuf, only: Option<&str>) -> Vec<Conversation> {
    // The id is checked before it is in the query: OpenCode's own form.
    if only.is_some_and(|id| !crate::resume::opencode_session(id)) {
        return Vec::new();
    }
    let told = Database::open(&file).and_then(|db| ask(&file, &db.list(only)?));
    let told = told.iter().flat_map(|out| out.lines()).filter_map(row);
    told.collect()
}

/// A conversation, as a row of [`Database::list`] tells it: what it is
/// named, or else the first words in it.
fn row(line: &str) -> Option<Conversation> {
    let told = J::parse_agent(line)?;
    let [id, title, folder, used, words] = told.as_arr() else { return None };
    let title = words.as_str().and_then(super::titled).or_else(|| title.as_str().and_then(super::titled));
    conversation(id.as_str()?, title, folder.as_str()?, used.as_num())
}

impl Database {
    fn open(file: &Path) -> Option<Database> {
        let told = ask(file, "SELECT name FROM sqlite_master WHERE type = 'table'")?;
        Some(Database { tables: told.lines().map(str::to_owned).collect() })
    }

    fn has(&self, tables: &[&str]) -> bool {
        tables.iter().all(|table| self.tables.contains(*table))
    }

    /// Whether it has the tables of OpenCode 1.
    fn first(&self) -> bool {
        self.has(&["session", "message", "part"])
    }

    /// Whether it has those of OpenCode 2.
    fn second(&self) -> bool {
        self.has(&["session_v2", "session_message"])
    }

    /// Asks for its newest conversations, or for the one with that id: its
    /// id, title, folder and when it was used last, and of one that has no
    /// name of its own yet the first words of the person. Not those of
    /// sub-agents, nor those put away.
    fn list(&self, only: Option<&str>) -> Option<String> {
        let only = only.map(|id| format!(" AND id = '{id}'")).unwrap_or_default();
        let of = |table: &str, which: u8, but: &str| format!("SELECT {which} AS which, id, title, directory, time_updated FROM {table} WHERE parent_id IS NULL AND time_archived IS NULL{only}{but}");
        let mut all = Vec::new();
        // The first words, by which table they are in.
        let mut words = String::new();
        if self.second() {
            all.push(of("session_v2", 2, ""));
            words += " WHEN 2 THEN (SELECT words FROM (SELECT m.seq AS seq, CASE WHEN json_valid(m.data) THEN json_extract(m.data, '$.text') END AS words FROM session_message m WHERE m.session_id = s.id AND m.type = 'user') WHERE trim(words, char(9, 10, 13, 32)) <> '' ORDER BY seq LIMIT 1)";
        }
        if self.first() {
            let mut but = String::new();
            if self.second() {
                but += " AND id NOT IN (SELECT id FROM session_v2)";
                if self.has(&["kv"]) {
                    but += " AND time_updated > coalesce((SELECT time_updated FROM kv WHERE key = 'migration.v1-v2' AND value LIKE '%\"completed\"%'), 0)";
                }
            }
            all.push(of("session", 1, &but));
            words += &format!(" WHEN 1 THEN (SELECT words FROM ({FIRST_SAID} WHERE m.session_id = s.id) WHERE you = 1 AND trim(words, char(9, 10, 13, 32)) <> '' ORDER BY at, message, part LIMIT 1)");
        }
        if all.is_empty() {
            return None;
        }
        let all = all.join(" UNION ALL ");
        // As it names one itself until its agent did.
        let unnamed = "s.title IS NULL OR s.title GLOB 'New session - ????-??-??T??:??:??.???Z'";
        Some(format!(
            "SELECT json_array(s.id, s.title, s.directory, s.time_updated, CASE WHEN {unnamed} THEN CASE s.which{words} END END) FROM (SELECT * FROM ({all}) ORDER BY time_updated DESC LIMIT {MOST}) s ORDER BY s.time_updated DESC"
        ))
    }

}

/// What was said as OpenCode 1 has it, each part of a message with whether
/// it is the person's: not what OpenCode added to a message, nor the summary
/// it makes of a long conversation, and no tool's.
const FIRST_SAID: &str = "SELECT m.time_created AS at, m.id AS message, p.id AS part, CASE WHEN json_valid(m.data) THEN json_extract(m.data, '$.role') = 'user' END AS you, \
CASE WHEN instr(p.data, '\"type\":\"text\"') > 0 AND json_valid(p.data) AND json_valid(m.data) THEN CASE WHEN json_extract(p.data, '$.type') = 'text' \
AND coalesce(json_extract(p.data, '$.synthetic'), 0) = 0 AND coalesce(json_extract(p.data, '$.ignored'), 0) = 0 \
AND (json_extract(m.data, '$.role') = 'user' OR json_extract(m.data, '$.role') = 'assistant' AND coalesce(json_extract(m.data, '$.summary'), 0) = 0) \
THEN json_extract(p.data, '$.text') END END AS words FROM message m JOIN part p ON p.message_id = m.id";

fn conversation(id: &str, title: Option<String>, folder: &str, used: Option<f64>) -> Option<Conversation> {
    if !crate::resume::opencode_session(id) || !folder.starts_with('/') {
        return None;
    }
    let title = title.unwrap_or_else(|| "A conversation of OpenCode's".to_owned());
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
            found.extend(conversation(id, told.str("title").and_then(super::titled), told.str("directory").unwrap_or_default(), used));
        }
    }
    found
}

/// Which of them an OpenCode works on is not told in its files.
pub(super) fn running(_home: &Path, _held: &Held) -> HashSet<String> {
    HashSet::new()
}
