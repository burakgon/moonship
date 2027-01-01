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
//! seconds; where that is not there nothing is, and [`reads`] says so. An
//! OpenCode before its database kept a file each under `storage/session`.
use super::said::{LINE, Said};
use super::{Conversation, Held, Memo, MOST};
use crate::chat::js::J;
use std::collections::{HashMap, HashSet, VecDeque};
use std::io::Read;
use std::os::fd::AsRawFd;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdout, Command, Stdio};
use std::time::{Duration, Instant};

/// How long `sqlite3` may take to list them.
const LIMIT: Duration = Duration::from_secs(5);
/// The most it may write then.
const MOST_BYTES: usize = 8 << 20;
/// How many conversations one `sqlite3` is asked the messages of.
const TOGETHER: usize = 32;
/// How often in a row it may end without telling any of them: its database
/// is not read on then.
const CUTS: u8 = 3;
/// The program its database is read with.
const SQLITE: &str = "sqlite3";
/// Why none of its conversations is told.
pub(super) const UNREAD: &str = "its database does not read";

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

/// Whether what was said in its conversations can be read here.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Reads {
    Yes,
    /// Only once this program is on the computer.
    Needs(&'static str),
    /// Its conversations are those of an OpenCode before its database.
    No,
}

pub(super) fn reads(home: &Path) -> Reads {
    match database(home) {
        Some(_) if sqlite().is_none() => Reads::Needs(SQLITE),
        None if home.join("storage/session").is_dir() => Reads::No,
        _ => Reads::Yes,
    }
}

pub(super) fn read(home: &Path, memo: &mut Memo, only: Option<&str>) -> Vec<Conversation> {
    let mut found = match database(home) {
        Some(file) => rows(file, only).unwrap_or_else(|| {
            memo.unread.insert("opencode", if sqlite().is_some() { UNREAD.into() } else { format!("it needs {SQLITE}") });
            Vec::new()
        }),
        None => files(home, memo, only),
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

/// Its conversations, as its database has them: none where that cannot be
/// read, or is not one of OpenCode's that is known here.
fn rows(file: PathBuf, only: Option<&str>) -> Option<Vec<Conversation>> {
    // The id is checked before it is in the query: OpenCode's own form.
    if only.is_some_and(|id| !crate::resume::opencode_session(id)) {
        return Some(Vec::new());
    }
    let told = ask(&file, &Database::open(&file)?.list(only)?)?;
    Some(told.lines().filter_map(row).map(|c| Conversation { file: file.clone(), ..c }).collect())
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

    /// Asks for what was said in conversation `id`, a row for each: whether
    /// the person said it, and the words. Then its id, that all of it came.
    fn said(&self, id: &str) -> String {
        let mut ask = String::new();
        if self.second() {
            let words = |of: &str| format!("CASE WHEN json_valid({of}.data) THEN json_extract({of}.data, '$.text') END");
            let mut all = vec![format!("SELECT m.seq AS seq, 0 AS late, 0 AS part, 1 AS you, {} AS words FROM session_message m WHERE m.session_id = '{id}' AND m.type = 'user'", words("m"))];
            if self.has(&["session_part"]) {
                all.push(format!("SELECT m.seq, 0, p.ordinal, 0, {} FROM session_message m JOIN session_part p ON p.message_id = m.id WHERE m.session_id = '{id}' AND m.type = 'assistant' AND p.type = 'text'", words("p")));
            }
            // Answers of before that table, and those taken over from
            // OpenCode 1, have their parts in the message.
            all.push(format!("SELECT m.seq, 1, c.key, 0, json_extract(c.value, '$.text') FROM session_message m, json_each(CASE WHEN json_valid(m.data) THEN m.data ELSE '{{}}' END, '$.content') c WHERE m.session_id = '{id}' AND m.type = 'assistant' AND c.type = 'object' AND json_extract(c.value, '$.type') = 'text'"));
            ask += &format!("SELECT json_array(you, substr(words, 1, {LINE})) FROM ({}) WHERE typeof(words) = 'text' ORDER BY seq, late, part; ", all.join(" UNION ALL "));
        }
        if self.first() {
            let but = if self.second() { format!(" AND NOT EXISTS (SELECT 1 FROM session_v2 WHERE id = '{id}')") } else { String::new() };
            ask += &format!("SELECT json_array(you, substr(words, 1, {LINE})) FROM ({FIRST_SAID} WHERE m.session_id = '{id}'{but}) WHERE typeof(words) = 'text' ORDER BY at, message, part; ");
        }
        ask + &format!("SELECT json_array('{id}')")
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

/// How far what was said in a conversation was read.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Told {
    Whole,
    /// Not all of it in its time.
    Late,
    /// `sqlite3` could not read it.
    Cut,
}

/// The databases one search reads, each by one `sqlite3` at a time that
/// tells of several conversations.
#[derive(Default)]
pub(super) struct Reading(HashMap<PathBuf, Open>);

struct Open {
    /// None of one that is not read: it is no database, or not one of these.
    database: Option<Database>,
    telling: Option<Telling>,
    /// How often in a row it told nothing.
    cuts: u8,
}

impl Reading {
    /// Gives each message of conversation `id` in the database `file` to
    /// `take`, in their order, until `until`. `next` are the conversations
    /// there that will be asked for after it.
    pub(super) fn said(&mut self, file: &Path, id: &str, next: impl Iterator<Item = String>, until: Instant, take: impl FnMut(Said)) -> Told {
        let open = self.0.entry(file.to_owned()).or_insert_with(|| Open { database: Database::open(file), telling: None, cuts: 0 });
        let Some(database) = &open.database else { return Told::Cut };
        if !open.telling.as_ref().is_some_and(|telling| telling.left.iter().any(|left| left == id)) {
            open.telling = Telling::of(file, database, std::iter::once(id.to_owned()).chain(next));
        }
        let told = open.telling.as_mut().map_or(Told::Cut, |telling| telling.of_one(id, until, take));
        match told {
            Told::Whole => open.cuts = 0,
            Told::Late => {}
            Told::Cut => {
                open.telling = None;
                open.cuts += 1;
                if open.cuts == CUTS {
                    open.database = None;
                }
            }
        }
        told
    }

    /// Whether all it was asked for could be read.
    pub(super) fn whole(&self) -> bool {
        self.0.values().all(|open| open.database.is_some())
    }
}

/// One `sqlite3` that tells what was said in several conversations, one
/// after the other, as far as it is read: it ends with this.
struct Telling {
    sqlite: Child,
    out: ChildStdout,
    /// What it wrote and was not read yet, from `at` on; and how far that
    /// was looked through for the end of a line.
    wrote: Vec<u8>,
    at: usize,
    looked: usize,
    /// The conversations it has not told all of yet, in their order.
    left: VecDeque<String>,
}

impl Telling {
    fn of(file: &Path, database: &Database, ids: impl Iterator<Item = String>) -> Option<Telling> {
        let left: VecDeque<String> = ids.filter(|id| crate::resume::opencode_session(id)).take(TOGETHER).collect();
        let mut command = sqlite()?;
        command.arg(file).args(left.iter().map(|id| database.said(id))).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
        let mut sqlite = command.spawn().ok()?;
        let out = sqlite.stdout.take()?;
        let telling = Telling { sqlite, out, wrote: Vec::new(), at: 0, looked: 0, left };
        crate::sys::set_nonblocking(telling.out.as_raw_fd()).ok()?;
        Some(telling)
    }

    /// Gives each message of conversation `id` to `take`. What it told of
    /// those before is passed over.
    fn of_one(&mut self, id: &str, until: Instant, mut take: impl FnMut(Said)) -> Told {
        loop {
            let line = match self.line(until) {
                Ok(Some(line)) => line,
                Ok(None) => return Told::Cut,
                Err(late) => return late,
            };
            let Some(told) = std::str::from_utf8(&line).ok().and_then(J::parse_agent) else { continue };
            match told.as_arr() {
                [J::Str(whole)] => {
                    self.left.retain(|left| left != whole);
                    if whole == id {
                        return Told::Whole;
                    }
                }
                [you, J::Str(words)] if self.left.front().is_some_and(|now| now == id) => take(Said { you: you.as_num() == Some(1.0), text: words.clone(), of: String::new() }),
                _ => {}
            }
        }
    }

    /// The next line it writes: none once it wrote its last.
    fn line(&mut self, until: Instant) -> Result<Option<Vec<u8>>, Told> {
        loop {
            if let Some(end) = self.wrote[self.looked..].iter().position(|&b| b == b'\n').map(|end| self.looked + end) {
                let line = self.wrote[self.at..end].to_vec();
                (self.at, self.looked) = (end + 1, end + 1);
                return Ok(Some(line));
            }
            // What was read goes only now, not with each line.
            self.wrote.drain(..self.at);
            (self.at, self.looked) = (0, self.wrote.len());
            let mut chunk = [0u8; 64 << 10];
            match self.out.read(&mut chunk) {
                Ok(0) => return Ok(None),
                Ok(n) => self.wrote.extend_from_slice(&chunk[..n]),
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    let left = until.saturating_duration_since(Instant::now());
                    if left.is_zero() {
                        return Err(Told::Late);
                    }
                    let _ = crate::sys::poll(&mut [crate::sys::PollFd { fd: self.out.as_raw_fd(), events: crate::sys::POLLIN, revents: 0 }], left);
                }
                Err(_) => return Ok(None),
            }
        }
    }
}

impl Drop for Telling {
    fn drop(&mut self) {
        // Nobody reads on: what it would still tell is not waited for.
        let _ = self.sqlite.kill();
        let _ = self.sqlite.wait();
    }
}

fn conversation(id: &str, title: Option<String>, folder: &str, used: Option<f64>) -> Option<Conversation> {
    if !crate::resume::opencode_session(id) || !folder.starts_with('/') {
        return None;
    }
    let title = title.unwrap_or_else(|| "A conversation of OpenCode's".to_owned());
    let used = used.filter(|u| u.is_finite() && *u >= 0.0).map_or(0, |u| u as u64);
    Some(Conversation { agent: "opencode", id: id.to_owned(), title, folder: folder.to_owned(), used, branch: String::new(), running: false, profile: String::new(), file: PathBuf::new(), journal: None })
}

/// Its conversations as an OpenCode before its database kept them: a
/// file each, in a folder for each project.
fn files(home: &Path, memo: &mut Memo, only: Option<&str>) -> Vec<Conversation> {
    let mut found = Vec::new();
    for project in memo.within("opencode", &home.join("storage").join("session")) {
        for path in memo.within("opencode", &project.path()).iter().map(std::fs::DirEntry::path) {
            let Some(id) = path.file_name().and_then(|n| n.to_str()).and_then(|n| n.strip_suffix(".json")) else { continue };
            if only.is_some_and(|only| only != id) || !crate::resume::opencode_session(id) {
                continue;
            }
            let Some(told) = memo.had("opencode", std::fs::read_to_string(&path)).and_then(|text| J::parse_agent(&text)) else { continue };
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
