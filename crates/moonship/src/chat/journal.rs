//! A conversation on disk: `<state>/chats/<chat>.jsonl`, the user's alone.
//! Its first line tells the agent, the folder, the agent's session and the
//! version; every later line is an item as it was when it was finished or
//! its send changed state, written `id`, `kind`, `at` first, and the last
//! line with an id counts. A line without an id changes the first one: the
//! last one of those counts too. Lines are only ever added, so a program
//! killed at any moment leaves every whole line it wrote; a torn last line
//! is cut off at the next open.

use super::js::J;
use std::fs::{File, OpenOptions};
use std::io::{self, BufRead, Read, Seek, Write};
use std::os::unix::fs::{FileExt, MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

/// Where conversations are kept: beside the restore file, which tests
/// move with `MOONSHIP_RESTORE`.
pub fn folder() -> Option<PathBuf> {
    Some(crate::restore::path()?.parent()?.join("chats"))
}

pub fn path(chat: &str) -> Option<PathBuf> {
    Some(folder()?.join(format!("{chat}.jsonl")))
}

/// Every folder conversations of this computer are kept in. Programs in
/// Terminals are not told `MOONSHIP_RESTORE`: theirs is the user's state
/// folder, wherever this program's is.
pub fn folders() -> Vec<PathBuf> {
    let mut folders: Vec<PathBuf> = folder().into_iter().collect();
    let state = std::env::var_os("XDG_STATE_HOME").map(PathBuf::from).filter(|p| p.is_absolute());
    let state = state.or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/state")));
    if let Some(theirs) = state.map(|s| s.join("moonship").join("chats")).filter(|f| !folders.contains(f)) {
        folders.push(theirs);
    }
    folders
}

/// Every conversation kept in `folders`, by its chat, with its journal and when
/// that was written last: the newest first, and each once, as two of these
/// folders may be one by a link. And whether these are all: why not, where one
/// of the folders is there and cannot be looked into now.
pub fn all(folders: &[PathBuf]) -> (Vec<(String, PathBuf, std::time::SystemTime)>, io::Result<()>) {
    let mut all: Vec<(String, PathBuf, std::time::SystemTime)> = Vec::new();
    let mut whole = Ok(());
    let within = |folder: &PathBuf| match std::fs::read_dir(folder) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => {
            whole = Err(e);
            None
        }
        entries => entries.ok(),
    };
    for entry in folders.iter().filter_map(within).flatten().flatten() {
        let name = entry.file_name();
        let Some(chat) = name.to_str().and_then(|name| name.strip_suffix(".jsonl")).filter(|chat| valid(chat)) else { continue };
        let Ok(written) = entry.metadata().and_then(|meta| meta.modified()) else { continue };
        all.push((chat.to_owned(), entry.path(), written));
    }
    all.sort_by_key(|(.., written)| std::cmp::Reverse(*written));
    let mut chats = std::collections::HashSet::new();
    all.retain(|(chat, ..)| chats.insert(chat.clone()));
    (all, whole)
}

/// The first line of the journal at `path`: its head as it was made.
pub fn head(path: &Path) -> Option<J> {
    let mut first = String::new();
    // It may have the words that went along with the conversation.
    io::BufRead::read_line(&mut io::BufReader::new(File::open(path).ok()?.take(8 << 20)), &mut first).ok()?;
    J::parse(first.trim_end())
}

/// The journal of `chat`, in whichever of `folders` has it.
pub fn find(folders: &[PathBuf], chat: &str) -> Option<PathBuf> {
    folders.iter().map(|folder| folder.join(format!("{chat}.jsonl"))).find(|path| path.is_file())
}

/// The member of a head that says its `title` is a person's name for it, which
/// its agent does not know.
pub const NAMED: &str = "named";
/// How long a conversation is kept after its tab closed.
const KEPT: std::time::Duration = std::time::Duration::from_secs(30 * 24 * 60 * 60);
/// How long a copy of another conversation is kept in which nothing came about
/// since it began: there is nothing in it to go back to (0.52).
const UNUSED: std::time::Duration = std::time::Duration::from_secs(24 * 60 * 60);
/// How long a program that was told to end may take until it is gone.
const ENDS: std::time::Duration = std::time::Duration::from_secs(5);
/// How long the next one waits for its conversation, which has nothing else to
/// do: also a program that was killed is gone only once the disk has taken what
/// it wrote last, and a busy one takes its time.
pub const GOES: std::time::Duration = std::time::Duration::from_secs(30);

/// Lets go of conversations whose tab closed more than 30 days ago, with
/// their files: never one a program holds (its lock), nor one `saved` names
/// (`restore::waits::all_said`). Files that outlived theirs (`give_back`) go as
/// long after it. A copy that was opened and shut again goes after a day.
pub fn sweep(saved: &[u8]) {
    for folder in folders() {
        sweep_in(&folder, saved);
    }
}

/// The conversation at `path` is in a tab now, whether or not anything is
/// written in it: its 30 days begin anew. The folder of its files has the time
/// of that, as the lists tell by its own when something was last said in it.
pub fn in_a_tab(path: &Path) {
    let files = path.with_extension("");
    let _ = super::unsent::folder(&files);
    let _ = File::open(&files).and_then(|files| files.set_modified(std::time::SystemTime::now()));
}

/// How long ago the conversation at `path` was last of use: a line written in
/// it, a draft or a file put beside it, or a tab that had it. None where that
/// cannot be told.
fn age(path: &Path) -> Option<std::time::Duration> {
    let written = path.metadata().and_then(|meta| meta.modified()).ok()?;
    let last = match path.with_extension("").metadata() {
        Ok(files) => written.max(files.modified().ok()?),
        Err(e) if e.kind() == io::ErrorKind::NotFound => written,
        Err(_) => return None,
    };
    last.elapsed().ok()
}

/// Whether the journal at `path` is one of a copy in which nothing came about
/// since it began, with nothing in its field either, which is kept beside it.
fn unused(path: &Path) -> bool {
    let copy = |head: J| matches!(head.get("from"), Some(J::Obj(_))) && head.str("draft").is_none_or(str::is_empty);
    head(path).is_some_and(copy) && gone(&path.with_extension("").join("draft.json")) && super::kin::unused(path)
}

/// Whether nothing is at `path`, for sure.
fn gone(path: &Path) -> bool {
    path.try_exists().is_ok_and(|there| !there)
}

fn sweep_in(folder: &Path, saved: &[u8]) {
    let Ok(entries) = std::fs::read_dir(folder) else { return };
    for entry in entries.flatten() {
        let (name, path) = (entry.file_name().to_string_lossy().into_owned(), entry.path());
        if valid(&name) {
            let old = entry.metadata().and_then(|meta| meta.modified()).is_ok_and(|at| at.elapsed().is_ok_and(|age| age > KEPT));
            if old && gone(&folder.join(format!("{name}.jsonl"))) {
                let _ = std::fs::remove_dir_all(path);
            }
            continue;
        }
        let Some(chat) = name.strip_suffix(".jsonl").filter(|c| valid(c)) else { continue };
        if saved.windows(chat.len()).any(|w| w == chat.as_bytes()) || held_at(&path) {
            in_a_tab(&path);
            continue;
        }
        let goes = || age(&path).is_some_and(|age| age > KEPT || age > UNUSED && unused(&path));
        if !goes() {
            continue;
        }
        // Nobody has it, nor had it since it was looked at.
        let Ok(file) = File::open(&path) else { continue };
        if !crate::sys::try_lock(&file).unwrap_or(false) || !goes() {
            continue;
        }
        // Its checkpoints go with it (0.29), from the repository of the
        // folder its head names and from each other its turns tell of.
        forget_checkpoints(chat, &repositories(&path));
        let _ = std::fs::remove_dir_all(folder.join(chat));
        let _ = std::fs::remove_file(path);
    }
}

/// Lets go of the checkpoints of `chat` in these [`repositories`] of its.
pub fn forget_checkpoints(chat: &str, repositories: &[PathBuf]) {
    for repo in repositories.iter().filter_map(|folder| super::checkpoint::Repo::of(folder)) {
        let _ = repo.forget(chat);
    }
}

/// The folders the conversation kept at `path` has checkpoints in: its own,
/// and the repositories its turns tell of.
pub fn repositories(path: &Path) -> Vec<PathBuf> {
    let mut all: Vec<PathBuf> = Vec::new();
    let mut add = |told: &J| {
        if let Some(folder) = told.str("folder").map(PathBuf::from).filter(|folder| folder.is_absolute() && !all.contains(folder)) {
            all.push(folder);
        }
    };
    let _ = walk(path, |line, text| {
        match &line {
            Line::Head(head) => add(head),
            Line::Item { kind, .. } if kind == "turn" => {
                if let Some(told) = J::parse(text).as_ref().and_then(|item| item.get(super::talk::CHECKPOINT)) {
                    add(told);
                    told.arr("others").iter().for_each(&mut add);
                }
            }
            Line::Item { .. } => {}
        }
        true
    });
    all
}

/// Whether chat `chat` has a conversation here.
pub fn exists(chat: &str) -> bool {
    valid(chat) && find(&folders(), chat).is_some_and(|path| !is_bare(&path))
}

/// Whether the journal at `path` has not even its first line: its program
/// ended, or the disk was full, as that was written. Nothing was ever said in
/// it. One that cannot be read now may have all of its lines.
fn is_bare(path: &Path) -> bool {
    let mut first = Vec::new();
    File::open(path).and_then(|file| io::BufReader::new(file).read_until(b'\n', &mut first)).is_ok_and(|_| first.last() != Some(&b'\n'))
}

/// Whether a program has the conversation of `chat` open now.
pub fn held(chat: &str) -> bool {
    let file = Some(chat).filter(|chat| valid(chat)).and_then(|chat| find(&folders(), chat)).and_then(|path| File::open(path).ok());
    file.is_some_and(|file| !crate::sys::try_lock(&file).unwrap_or(false))
}

/// Whether one has the journal at `path` open, asked without being taken for
/// one by whoever asks the same now.
pub fn held_at(path: &Path) -> bool {
    File::open(path).is_ok_and(|file| crate::sys::locked(&file))
}

/// Waits until no program has the journal at `path` open any more: one that
/// was told to end has it until it is gone. False where one keeps it.
pub fn let_go(path: &Path) -> bool {
    let_go_within(path, ENDS)
}

/// The same for `most` at most.
pub fn let_go_within(path: &Path, most: std::time::Duration) -> bool {
    let until = std::time::Instant::now() + most;
    while held_at(path) {
        if std::time::Instant::now() >= until {
            return false;
        }
        std::thread::sleep(std::time::Duration::from_millis(25));
    }
    true
}

/// What the person wrote in the chat `chat` that never went to its agent, in
/// its order, each as the conversation has it. None where nothing of theirs was
/// ever in it: what it is to begin with is with its start alone then.
pub fn unsent(chat: &str) -> io::Result<Option<Vec<J>>> {
    let Some(path) = Some(chat).filter(|chat| valid(chat)).and_then(|chat| find(&folders(), chat)) else { return Ok(None) };
    let (mut all, mut wrote): (Vec<(f64, String, J)>, bool) = (Vec::new(), false);
    walk(&path, |line, text| {
        if let Line::Item { id, kind, at, .. } = line {
            // A damaged line takes nothing away from the one before it.
            let item = (kind == "user").then(|| J::parse(text));
            if item != Some(None) {
                wrote |= item.is_some();
                all.retain(|(_, known, _)| *known != id);
                all.extend(item.flatten().map(|item| (at, id, item)));
            }
        }
        true
    })?;
    all.sort_by(|a, b| a.0.total_cmp(&b.0));
    // Several that became one are in that, also where the program ended before
    // they were gone.
    let within = |id: &str, key: &str| all.iter().any(|(_, other, item)| other != id && item.arr("with").iter().any(|with| with.as_str() == Some(key)));
    let said = all.iter().filter(|(_, id, item)| matches!(item.str("state"), Some("waiting" | "failed")) && !item.str("key").is_some_and(|key| within(id, key)));
    Ok(wrote.then(|| said.map(|(.., item)| item.clone()).collect()))
}

/// What stood in the field of the chat `chat` and was not sent, as its program
/// has it for every screen. None where that is nothing.
pub fn draft(chat: &str) -> io::Result<Option<J>> {
    let says = |draft: &J| draft.str("text").is_some_and(|text| !text.trim().is_empty()) || !draft.arr("quotes").is_empty() || !draft.arr("files").is_empty();
    for folder in folders().iter().filter(|_| valid(chat)) {
        match std::fs::read(folder.join(chat).join("draft.json")) {
            Ok(kept) => return Ok(J::parse(&String::from_utf8_lossy(&kept)).filter(says)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
    }
    Ok(None)
}

/// Takes away the conversation of `chat`, with its files, or those alone where
/// it is somewhere else by now: never one that a program has open.
pub fn forget(chat: &str) {
    if !valid(chat) || held(chat) {
        return;
    }
    for folder in folders() {
        let _ = std::fs::remove_dir_all(folder.join(chat));
        let _ = std::fs::remove_file(folder.join(format!("{chat}.jsonl")));
    }
}

/// The same where whoever wrote in it has all of it back: its files stay
/// where they lie, for it is by their paths that they have those. Its tab is
/// gone a moment before its program is, which is waited for.
pub fn give_back(chat: &str) {
    if !valid(chat) || find(&folders(), chat).is_some_and(|path| !let_go(&path)) {
        return;
    }
    for folder in folders() {
        let files = folder.join(chat);
        // And what was locked while that changed (`store`).
        for gone in ["draft.json", "draft.json.lock"] {
            let _ = std::fs::remove_file(files.join(gone));
        }
        // Where there are none their folder goes as well.
        if std::fs::remove_dir(&files).is_err() {
            let _ = File::open(&files).and_then(|files| files.set_modified(std::time::SystemTime::now()));
        }
        let _ = std::fs::remove_file(folder.join(format!("{chat}.jsonl")));
    }
}

/// The head of chat `chat` with every later change to it: none where it cannot
/// be read.
pub fn head_now(chat: &str) -> Option<J> {
    heads(&find(&folders(), chat)?).ok()
}

/// The same of the journal at `path`, read beside its program and without
/// changing anything. Its items are passed over: one of hundreds of megabytes
/// tells this in a moment.
pub fn heads(path: &Path) -> io::Result<J> {
    /// How the line of an item begins, which a change of the head has not.
    const ITEM: &[u8] = b"{\"id\":\"";
    let mut lines = io::BufReader::with_capacity(256 << 10, File::open(path)?);
    let (mut head, mut line) = (J::obj(), Vec::new());
    loop {
        line.clear();
        (&mut lines).take(ITEM.len() as u64).read_until(b'\n', &mut line)?;
        if line == ITEM {
            lines.skip_until(b'\n')?;
            continue;
        }
        if line.last() != Some(&b'\n') {
            lines.read_until(b'\n', &mut line)?;
        }
        // The last one may still be being written.
        if line.pop() != Some(b'\n') {
            return Ok(head);
        }
        if let Some(Line::Head(change)) = full(&line) {
            change.members().iter().for_each(|(key, value)| head.set(key, value.clone()));
        }
    }
}

/// The folder the chat of this head works in and the profile its agent is had
/// through, where that is another than its agent's own or another agent went on
/// in it.
pub fn had_through(head: &J) -> Option<(String, String)> {
    Some((head.str("folder")?.to_owned(), head.str("as").or(head.str("through"))?.to_owned()))
}

/// The agent of chat `chat` and the session of its own it goes on with.
pub fn session(chat: &str) -> Option<(String, String)> {
    session_in(&folders(), chat)
}

fn session_in(folders: &[PathBuf], chat: &str) -> Option<(String, String)> {
    let head = heads(&find(folders, chat)?).ok()?;
    Some((head.str("agent")?.to_owned(), head.str("session").filter(|session| !session.is_empty())?.to_owned()))
}

/// The chats kept here that go on with one of the `sessions` of `agent`, each
/// with its journal.
pub fn of_sessions(agent: &str, sessions: &[String]) -> Vec<(String, PathBuf)> {
    let mut all = Vec::new();
    for folder in folders() {
        for path in std::fs::read_dir(&folder).into_iter().flatten().flatten().map(|entry| entry.path()) {
            let Some(chat) = path.file_name().and_then(|name| name.to_str()?.strip_suffix(".jsonl")).filter(|chat| valid(chat)) else { continue };
            if session_in(std::slice::from_ref(&folder), chat).is_some_and(|(of, session)| of == agent && sessions.contains(&session)) {
                all.push((chat.to_owned(), path.clone()));
            }
        }
    }
    all
}

/// What a person named the conversation `session` of `agent`, which keeps no
/// names itself: as the chat has it that was here with it last.
pub fn named(agent: &str, session: &str) -> Option<String> {
    let written = |path: &Path| path.metadata().and_then(|meta| meta.modified()).ok();
    let (_, path) = of_sessions(agent, &[session.to_owned()]).into_iter().max_by_key(|(_, path)| written(path))?;
    let head = heads(&path).ok()?;
    head.str("title").filter(|_| head.flag(NAMED)).map(str::to_owned)
}

/// Gives each whole line of the journal at `path` to `each`, with what it
/// says, until that answers false: read as the file is now, without opening
/// it as its program does. That one holds it, and the last line may still
/// be being written.
pub fn walk(path: &Path, mut each: impl FnMut(Line, &str) -> bool) -> io::Result<()> {
    let mut lines = io::BufReader::with_capacity(256 << 10, File::open(path)?);
    let mut line = Vec::new();
    loop {
        line.clear();
        if io::BufRead::read_until(&mut lines, b'\n', &mut line)? == 0 || line.pop() != Some(b'\n') {
            return Ok(());
        }
        let Some(found) = scan(&line).or_else(|| full(&line)) else { continue };
        let Ok(text) = std::str::from_utf8(&line) else { continue };
        if !each(found, text) {
            return Ok(());
        }
    }
}

/// A chat's id: 32 hexadecimal digits in lower case.
pub fn valid(chat: &str) -> bool {
    chat.len() == 32 && chat.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

pub fn new_id() -> Result<String, String> {
    let mut bytes = [0u8; 16];
    crate::sys::random(&mut bytes).map_err(|e| e.to_string())?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

/// The id of the chat of the conversation that goes on in process `pid` of
/// Terminal `terminal`, which nothing keeps: one for as long as that process
/// runs, whichever program reads it. So what began from it, a side question
/// or a copy, finds it again after an update too. It begins with the
/// Terminal; none where the system tells nothing of the process.
pub fn there(terminal: u32, pid: crate::sys::Pid) -> Option<String> {
    let started = crate::sys::process(pid)?.started;
    Some(of(terminal, &format!("{pid} {started}")))
}

/// The same where the agent sleeps, whose conversation is kept in the file
/// `kept`: one for as long as it does.
pub fn asleep(terminal: u32, kept: &str) -> String {
    of(terminal, kept)
}

fn of(terminal: u32, what: &str) -> String {
    let of = crate::sys::sha256(format!("{terminal} {what}").as_bytes());
    format!("{terminal:08x}{}", of.iter().take(12).map(|b| format!("{b:02x}")).collect::<String>())
}

/// The Terminal such an id begins with. Any id does with some number: what
/// is found there tells whether it was one.
pub fn terminal_of(chat: &str) -> Option<u32> {
    u32::from_str_radix(chat.get(..8)?, 16).ok().filter(|_| valid(chat))
}

/// What a scan found of an item: where its last line is.
#[derive(Debug, Clone)]
pub struct Seen {
    pub id: String,
    pub kind: String,
    pub at: f64,
    pub turn: Option<String>,
    pub place: (u64, u32),
}

#[derive(Debug)]
pub struct Journal {
    file: File,
    end: u64,
    /// Nobody finds it once this program has ended.
    nowhere: bool,
    /// Lines that the disk did not take and a later program goes by: they go
    /// before the next that it takes ([`Journal::note`]).
    owed: Vec<String>,
}

impl Journal {
    /// A new journal whose first line is `head`.
    pub fn create(path: &Path, head: &J) -> io::Result<Journal> {
        Self::made(path, head, false)
    }

    /// One that goes with this program, whatever ends it: the file has no name
    /// once it is made, and no line of it waits for the disk.
    pub fn fleeting(path: &Path, head: &J) -> io::Result<Journal> {
        let journal = Self::made(path, head, true)?;
        let _ = std::fs::remove_file(path);
        Ok(journal)
    }

    fn made(path: &Path, head: &J, nowhere: bool) -> io::Result<Journal> {
        if let Some(parent) = path.parent() {
            use std::os::unix::fs::DirBuilderExt;
            std::fs::DirBuilder::new().recursive(true).mode(0o700).create(parent)?;
        }
        let file = OpenOptions::new().create(true).read(true).append(true).mode(0o600).open(path)?;
        lock(&file)?;
        if !is_bare(path) {
            return Err(io::ErrorKind::AlreadyExists.into());
        }
        file.set_len(0)?;
        let mut journal = Journal { file, end: 0, nowhere, owed: Vec::new() };
        journal.append(&head.text(), true)?;
        Ok(journal)
    }

    /// The journal at `path`, its head with every later change to it, and
    /// where each item's last line is, in the order the file has them.
    pub fn open(path: &Path) -> io::Result<(Journal, J, Vec<Seen>)> {
        let mut file = OpenOptions::new().read(true).append(true).open(path)?;
        lock(&file)?;
        // Whoever had it until now may have let go of it: what is written in a
        // file without a name is found by nobody.
        if file.metadata()?.ino() != path.metadata()?.ino() {
            return Err(io::ErrorKind::NotFound.into());
        }
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes)?;
        // A line the last program did not finish writing is no line.
        let whole = whole_lines(&bytes).len();
        if whole < bytes.len() {
            file.set_len(whole as u64)?;
            file.seek(io::SeekFrom::End(0))?;
        }
        let (head, seen) = laid_out(&bytes[..whole]).ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "a chat's journal begins with its head"))?;
        Ok((Journal { file, end: whole as u64, nowhere: false, owed: Vec::new() }, head, seen))
    }

    /// Adds a line, and with `sync` makes sure it is on the disk before
    /// going on: where it starts and how long it is. Where the disk does not
    /// take it the journal is as it was, and the caller has to say so: a
    /// line that is not there is read by nobody after this program.
    pub fn append(&mut self, line: &str, sync: bool) -> io::Result<(u64, u32)> {
        self.append_all(std::slice::from_ref(&line), sync).map(|places| places[0])
    }

    /// Adds several lines that belong together: all of them are there, or none
    /// where the disk refuses them.
    pub fn append_all(&mut self, lines: &[impl AsRef<str>], sync: bool) -> io::Result<Vec<(u64, u32)>> {
        let mut bytes = Vec::with_capacity(lines.iter().map(|line| line.as_ref().len() + 1).sum());
        let mut places = Vec::with_capacity(lines.len());
        for line in self.owed.iter().map(String::as_str).chain(lines.iter().map(AsRef::as_ref)) {
            places.push((self.end + bytes.len() as u64, line.len() as u32));
            bytes.extend_from_slice(line.as_bytes());
            bytes.push(b'\n');
        }
        let written = self.write(&bytes).and_then(|()| if sync { self.flush() } else { Ok(()) });
        if let Err(e) = written {
            // A line cut short (a full disk) is taken back whole, so that
            // every later place stays right and no later line is swallowed.
            let _ = self.file.set_len(self.end);
            return Err(e);
        }
        self.end += bytes.len() as u64;
        Ok(places.split_off(std::mem::take(&mut self.owed).len()))
    }

    /// Adds short lines that say what is so already, as a change of the head
    /// or that an item is gone. Nobody can take that back where the disk
    /// refuses them, so they wait in memory for the next line that it takes.
    /// Whether they are there now.
    pub fn note(&mut self, lines: &[impl AsRef<str>], sync: bool) -> bool {
        let noted = self.append_all(lines, sync).is_ok();
        if !noted {
            self.owed.extend(lines.iter().map(|line| line.as_ref().to_owned()));
        }
        noted
    }

    fn write(&mut self, bytes: &[u8]) -> io::Result<()> {
        crate::fall::step("write", Path::new("journal"))?;
        self.file.write_all(bytes)
    }

    /// Waits until all that was added is on the disk, in one that outlives
    /// this program.
    pub fn flush(&self) -> io::Result<()> {
        if self.nowhere {
            return Ok(());
        }
        crate::fall::step("flush", Path::new("journal"))?;
        self.file.sync_data()
    }

    /// All of it, as it is now.
    pub fn whole(&self) -> io::Result<Vec<u8>> {
        let mut bytes = vec![0; usize::try_from(self.end).map_err(io::Error::other)?];
        self.file.read_exact_at(&mut bytes, 0)?;
        Ok(bytes)
    }

    /// The same file, for a look at many of its lines off the program's loop:
    /// a short one, as it holds what keeps others from this conversation.
    pub fn beside(&self) -> Option<File> {
        self.file.try_clone().ok()
    }

    /// The same, to be read apart from this program, which writes on.
    pub fn so_far(&self) -> io::Result<SoFar> {
        Ok(SoFar { file: self.file.try_clone()?, at: 0, end: self.end })
    }

    /// The item whose line is at `place`.
    pub fn read(&self, place: (u64, u32)) -> Option<J> {
        read_in(&self.file, place)
    }
}

/// The item whose line is at `place` of a journal that is read beside its
/// program (`Journal::beside`).
pub fn read_in(file: &File, place: (u64, u32)) -> Option<J> {
    let mut bytes = vec![0; place.1 as usize];
    file.read_exact_at(&mut bytes, place.0).ok()?;
    J::parse(std::str::from_utf8(&bytes).ok()?)
}

/// What a journal had when it was asked for, from its beginning.
#[derive(Debug)]
pub struct SoFar {
    file: File,
    at: u64,
    end: u64,
}

impl Read for SoFar {
    fn read(&mut self, into: &mut [u8]) -> io::Result<usize> {
        let most = into.len().min(usize::try_from(self.end - self.at).unwrap_or(usize::MAX));
        let read = self.file.read_at(&mut into[..most], self.at)?;
        self.at += read as u64;
        Ok(read)
    }
}

/// One program to a conversation: a second one is told so, and ends. A
/// lock may outlive its holder for a moment, in a child the holder forked
/// that has not yet run its program: it is asked again for a little while.
pub(super) fn lock(file: &File) -> io::Result<()> {
    let until = std::time::Instant::now() + std::time::Duration::from_millis(300);
    loop {
        if crate::sys::try_lock(file)? {
            return Ok(());
        }
        if std::time::Instant::now() >= until {
            return Err(io::Error::new(io::ErrorKind::WouldBlock, "in use"));
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

/// The lines of a journal that were written to their end.
fn whole_lines(bytes: &[u8]) -> &[u8] {
    &bytes[..bytes.iter().rposition(|&b| b == b'\n').map_or(0, |at| at + 1)]
}

/// The head of a journal of these `lines` with every later change to it, and
/// where each item's last line is, in the order the file has them.
fn laid_out(lines: &[u8]) -> Option<(J, Vec<Seen>)> {
    let mut head = None;
    let mut seen: Vec<Seen> = Vec::new();
    let mut places = std::collections::HashMap::new();
    let mut at = 0;
    for line in lines.split(|&b| b == b'\n') {
        let start = at;
        at += line.len() + 1;
        if line.is_empty() {
            continue;
        }
        let Some(found) = scan(line).or_else(|| full(line)) else { continue };
        match found {
            Line::Item { id, kind, at: order, turn } => {
                let entry = Seen { id: id.clone(), kind, at: order, turn, place: (start as u64, line.len() as u32) };
                match places.get(&id) {
                    // Its beginning alone says nothing of the rest: one that
                    // is damaged further on is no reason to lose what the
                    // line before it says.
                    Some(_) if !reads(line) => {}
                    Some(&index) => seen[index] = entry,
                    None => {
                        places.insert(id, seen.len());
                        seen.push(entry);
                    }
                }
            }
            Line::Head(change) => match &mut head {
                None => head = Some(change),
                Some(head) => {
                    for (key, value) in change.members() {
                        head.set(key, value.clone());
                    }
                }
            },
        }
    }
    Some((head?, seen))
}

/// The conversation that the journal `of` keeps: its head as it is now, and its
/// items as each stood last, in their order, without those that were taken out.
pub fn read(mut of: impl Read) -> io::Result<(J, Vec<J>)> {
    let mut bytes = Vec::new();
    of.read_to_end(&mut bytes)?;
    let lines = whole_lines(&bytes);
    let (head, mut seen) = laid_out(lines).ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "a chat's journal begins with its head"))?;
    seen.retain(|seen| seen.kind != "gone");
    seen.sort_by(|a, b| a.at.total_cmp(&b.at));
    let item = |seen: &Seen| {
        let (from, long) = (seen.place.0 as usize, seen.place.1 as usize);
        J::parse(std::str::from_utf8(lines.get(from..from + long)?).ok()?)
    };
    Ok((head, seen.iter().filter_map(item).collect()))
}

/// A line of a journal: an item, as far as its beginning tells, or its
/// head, whose later lines change what the first said.
pub enum Line {
    Item { id: String, kind: String, at: f64, turn: Option<String> },
    Head(J),
}

/// An item's line as this program writes it, `{"id":…,"kind":…,"at":…,`
/// first, read without reading the rest: a journal of thousands of items
/// opens in milliseconds. `turn` is found where `set` puts it, next.
fn scan(line: &[u8]) -> Option<Line> {
    let text = std::str::from_utf8(line).ok()?;
    let rest = text.strip_prefix("{\"id\":\"")?;
    let (id, rest) = rest.split_once('"')?;
    let rest = rest.strip_prefix(",\"kind\":\"")?;
    let (kind, rest) = rest.split_once('"')?;
    let rest = rest.strip_prefix(",\"at\":")?;
    let end = rest.find([',', '}'])?;
    let at = rest[..end].parse().ok()?;
    let turn = rest[end..].strip_prefix(",\"turn\":\"").and_then(|r| r.split_once('"')).map(|(turn, _)| turn.to_owned());
    if id.contains('\\') || kind.contains('\\') || !text.ends_with('}') {
        return None;
    }
    Some(Line::Item { id: id.to_owned(), kind: kind.to_owned(), at, turn })
}

/// Whether a line can be read to its end.
fn reads(line: &[u8]) -> bool {
    std::str::from_utf8(line).is_ok_and(|text| crate::json::parse(text).is_some())
}

/// Any other line, read whole.
fn full(line: &[u8]) -> Option<Line> {
    let value = J::parse(std::str::from_utf8(line).ok()?)?;
    match (value.str("id"), value.str("kind"), value.num("at")) {
        (Some(id), Some(kind), Some(at)) => {
            Some(Line::Item { id: id.to_owned(), kind: kind.to_owned(), at, turn: value.str("turn").map(str::to_owned) })
        }
        (None, _, _) if matches!(value, J::Obj(_)) => Some(Line::Head(value)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_session_a_chat_goes_on_with_is_its_last_one() {
        let folder = std::env::temp_dir().join(format!("ms-journal-session-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let chat = "00112233445566778899aabbccddeeff";
        let path = folder.join("moonship/chats").join(format!("{chat}.jsonl"));
        let mut journal = Journal::create(&path, &J::obj().with("agent", "claude").with("session", "a")).unwrap();
        journal.append(r#"{"id":"u-1","kind":"user","at":1,"session":"not this"}"#, false).unwrap();
        journal.append(r#"{"session":"b"}"#, false).unwrap();
        // Held by its program, as it is while it runs.
        let folders = [folder.join("elsewhere"), folder.join("moonship/chats")];
        let read = (session_in(&folders, chat), session_in(&folders, "ffeeddccbbaa99887766554433221100"));
        drop(journal);
        let _ = std::fs::remove_dir_all(&folder);
        assert_eq!(read, (Some(("claude".into(), "b".into())), None));
    }

    #[test]
    fn what_was_kept_so_far_is_read_while_more_is_written() {
        let folder = std::env::temp_dir().join(format!("ms-journal-so-far-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let mut journal = Journal::create(&folder.join(format!("{}.jsonl", "a".repeat(32))), &J::obj().with("agent", "claude")).unwrap();
        journal.append(r#"{"id":"u-1","kind":"user","at":1}"#, false).unwrap();
        let mut so_far = journal.so_far().unwrap();
        journal.append(r#"{"id":"u-2","kind":"user","at":2}"#, false).unwrap();
        let mut read = String::new();
        so_far.read_to_string(&mut read).unwrap();
        // Both are written on and read whole after it.
        journal.append(r#"{"id":"u-3","kind":"user","at":3}"#, false).unwrap();
        let mut all = String::new();
        journal.so_far().unwrap().read_to_string(&mut all).unwrap();
        let _ = std::fs::remove_dir_all(&folder);
        assert!(read.ends_with("{\"id\":\"u-1\",\"kind\":\"user\",\"at\":1}\n") && read.lines().count() == 2, "{read}");
        assert_eq!(all.lines().map(|line| J::parse(line).unwrap().str("id").unwrap_or("-").to_owned()).collect::<Vec<_>>(), ["-", "u-1", "u-2", "u-3"]);
    }

    #[test]
    fn files_that_outlived_their_conversation_go_a_month_after_it() {
        let all = std::env::temp_dir().join(format!("ms-journal-files-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&all);
        let ago = |days: u64| std::time::SystemTime::now() - std::time::Duration::from_secs(days * 86_400);
        let folder = |chat: &str, days: u64| {
            std::fs::create_dir_all(all.join(chat)).unwrap();
            std::fs::write(all.join(chat).join("f1-notes.txt"), "notes").unwrap();
            File::open(all.join(chat)).unwrap().set_modified(ago(days)).unwrap();
        };
        let [old, new, kept] = ["a", "b", "c"].map(|letter| letter.repeat(32));
        for (chat, days) in [(&old, 31), (&new, 29), (&kept, 31)] {
            folder(chat, days);
        }
        // Its conversation is there, and written in since.
        std::fs::write(all.join(format!("{kept}.jsonl")), "").unwrap();
        sweep_in(&all, b"");
        let there = [&old, &new, &kept].map(|chat| all.join(chat).exists());
        let _ = std::fs::remove_dir_all(&all);
        assert_eq!(there, [false, true, true]);
    }

    /// Its last line may be much older than its tab, which closed a moment ago.
    #[test]
    fn a_conversation_goes_a_month_after_its_tab_closed_however_old_its_last_line_is() {
        let folder = std::env::temp_dir().join(format!("ms-journal-idle-{}", new_id().unwrap()));
        let ago = |days: u64| std::time::SystemTime::now() - std::time::Duration::from_secs(days * 86_400);
        let aged = |path: &Path, days: u64| File::open(path).unwrap().set_modified(ago(days)).unwrap();
        let [open, named, draft, left] = ["a", "b", "c", "d"].map(|letter| folder.join(format!("{}.jsonl", letter.repeat(32))));
        let made = |path: &Path| {
            let journal = Journal::create(path, &J::obj().with("agent", "antigravity")).unwrap();
            aged(path, 40);
            journal
        };
        let held = made(&open);
        [&named, &draft, &left].into_iter().for_each(|path| drop(made(path)));
        let there = || [&open, &named, &draft, &left].map(|path| path.exists());
        // Words that were written today and sent to nobody.
        std::fs::create_dir(draft.with_extension("")).unwrap();
        std::fs::write(draft.with_extension("").join("draft.json"), r#"{"text":"written today"}"#).unwrap();
        sweep_in(&folder, "b".repeat(32).as_bytes());
        assert_eq!(there(), [true, true, true, false]);
        // The lists tell when something was last said in it, as before.
        assert!(open.metadata().unwrap().modified().unwrap() < ago(39));
        drop(held);
        assert!(let_go(&open));
        sweep_in(&folder, b"");
        assert_eq!(there(), [true, true, true, false]);
        for path in [&open, &named, &draft] {
            aged(&path.with_extension(""), 31);
        }
        sweep_in(&folder, b"");
        assert_eq!((there(), std::fs::read_dir(&folder).unwrap().count()), ([false; 4], 0));
        std::fs::remove_dir_all(folder).unwrap();
    }

    /// Whoever opens it as it goes reads that it is gone, and writes nothing
    /// that nobody would find.
    #[test]
    fn a_conversation_that_goes_as_it_is_opened_is_not_there() {
        let path = std::env::temp_dir().join(format!("ms-journal-goes-{}.jsonl", new_id().unwrap()));
        let held = Journal::create(&path, &J::obj().with("agent", "claude")).unwrap();
        let opens = std::thread::spawn({
            let path = path.clone();
            move || Journal::open(&path).map(|_| ())
        });
        std::thread::sleep(std::time::Duration::from_millis(60));
        std::fs::remove_file(&path).unwrap();
        drop(held);
        assert_eq!(opens.join().unwrap().unwrap_err().kind(), io::ErrorKind::NotFound);
    }

    #[test]
    fn a_copy_that_was_opened_and_shut_again_goes_a_day_after_it() {
        const ABOVE: &str = "{\"id\":\"i1\",\"kind\":\"user\",\"at\":1,\"text\":\"Hi\"}\n";
        const BEGAN: &str = "{\"id\":\"from-i2\",\"kind\":\"note\",\"at\":2,\"text\":\"Forked\"}\n";
        let all = std::env::temp_dir().join(format!("ms-journal-unused-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&all);
        std::fs::create_dir_all(&all).unwrap();
        let copy = |chat: &str| J::obj().with("chat", chat).with("agent", "claude").with("folder", "/dev/orbit").with("from", J::obj().with("chat", "0".repeat(32)).with("as", "fork"));
        let mut n = 0;
        let mut keep = |head: &dyn Fn(&str) -> J, lines: &str, hours: u64| {
            n += 1;
            let chat = format!("{n:032x}");
            let path = all.join(format!("{chat}.jsonl"));
            std::fs::write(&path, format!("{}\n{lines}", head(&chat).text())).unwrap();
            File::open(&path).unwrap().set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(hours * 3_600)).unwrap();
            chat
        };
        let above = format!("{ABOVE}{BEGAN}");
        let shut = keep(&copy, &above, 30);
        let named = keep(&copy, &above, 30);
        let typed = keep(&copy, &above, 30);
        std::fs::create_dir_all(all.join(&typed)).unwrap();
        std::fs::write(all.join(&typed).join("draft.json"), r#"{"text":"And the lexer"}"#).unwrap();
        let stay = [
            keep(&copy, &above, 20),
            // Something was said in it, or run.
            keep(&copy, &format!("{above}{{\"id\":\"i3\",\"kind\":\"user\",\"at\":3,\"text\":\"Why?\"}}\n"), 30),
            keep(&copy, &format!("{above}{{\"id\":\"i3\",\"kind\":\"step\",\"at\":3,\"what\":\"ls\"}}\n"), 30),
            // Words for its field came along.
            keep(&|chat| copy(chat).with("draft", "Try it"), &above, 30),
            // It does not say where it began, and one that is no copy.
            keep(&copy, ABOVE, 30),
            keep(&|chat| J::obj().with("chat", chat).with("agent", "claude"), "", 30),
        ];
        sweep_in(&all, format!("moonship chat --open {named}").as_bytes());
        let there = |chat: &String| all.join(format!("{chat}.jsonl")).exists();
        let (gone, others) = (!there(&shut), [&named, &typed].into_iter().chain(&stay).filter(|chat| !there(chat)).count());
        let _ = std::fs::remove_dir_all(&all);
        assert_eq!((gone, others), (true, 0));
    }

    #[test]
    fn a_conversation_has_checkpoints_in_its_folder_and_in_every_repository_a_turn_of_it_told_of() {
        let folder = std::env::temp_dir().join(format!("ms-journal-repositories-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let path = folder.join("c.jsonl");
        let mut journal = Journal::create(&path, &J::obj().with("agent", "claude").with("folder", "/dev/web/src")).unwrap();
        for line in [
            r#"{"id":"t1","kind":"turn","at":1,"checkpoint":{"before":"aa"}}"#,
            r#"{"id":"s1","kind":"step","at":2,"checkpoint":{"folder":"/dev/not-a-turn"}}"#,
            r#"{"id":"t2","kind":"turn","at":3,"checkpoint":{"id":"a","name":"web","folder":"/dev/web","before":"bb","others":[{"id":"b","name":"server","folder":"/dev/server","before":"cc"}]}}"#,
            r#"{"id":"t2","kind":"turn","at":3,"checkpoint":{"id":"a","name":"web","folder":"/dev/web","before":"bb","others":[{"id":"b","name":"server","folder":"/dev/server","before":"cc"},{"id":"c","name":"docs","folder":"/dev/docs"}]}}"#,
            r#"{"id":"t2","kind":"gone","at":3}"#,
        ] {
            journal.append(line, false).unwrap();
        }
        let found = repositories(&path);
        drop(journal);
        let _ = std::fs::remove_dir_all(&folder);
        assert_eq!(found, ["/dev/web/src", "/dev/web", "/dev/server", "/dev/docs"].map(PathBuf::from));
    }

    #[test]
    fn the_last_line_of_an_item_counts_and_a_torn_line_is_cut_off() {
        let dir = std::env::temp_dir().join(format!("ms-journal-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("c.jsonl");
        let mut journal = Journal::create(&path, &J::obj().with("agent", "claude").with("session", "a")).unwrap();
        journal.append(r#"{"id":"i1","kind":"user","at":1,"text":"hi","state":"sending"}"#, true).unwrap();
        journal.append(r#"{"session":"b"}"#, false).unwrap();
        let second = journal.append(r#"{"id":"i1","kind":"user","at":1,"text":"hi","state":"sent"}"#, false).unwrap();
        journal.append(r#"{"id":"i2","kind":"step","at":2,"turn":"i0","verb":"run"}"#, false).unwrap();
        drop(journal);
        let mut file = OpenOptions::new().append(true).open(&path).unwrap();
        file.write_all(br#"{"id":"i3","kind":"te"#).unwrap();
        let (mut journal, head, seen) = Journal::open(&path).unwrap();
        assert_eq!(head.str("session"), Some("b"));
        assert_eq!(head.str("agent"), Some("claude"));
        assert_eq!(seen.len(), 2);
        assert_eq!(seen[0].place, second);
        assert_eq!(seen[1].turn.as_deref(), Some("i0"));
        assert_eq!(journal.read(seen[0].place).unwrap().str("state"), Some("sent"));
        let next = journal.append(r#"{"id":"i3","kind":"text","at":3}"#, false).unwrap();
        assert_eq!(journal.read(next).unwrap().str("kind"), Some("text"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
impl Journal {
    /// The disk refuses every write from now on, as a full one does: the
    /// journal at `path` is read only. What `take_writes` has it take them
    /// again with.
    pub fn refuse_writes(&mut self, path: &Path) -> File {
        std::mem::replace(&mut self.file, File::open(path).unwrap())
    }

    pub fn take_writes(&mut self, file: File) {
        self.file = file;
    }
}

#[cfg(test)]
mod review_tests {
    use super::*;

    /// Review F9: a line the disk takes only part of is taken back whole:
    /// every later place stays right, and the next open loses no line. Made
    /// on a real full disk: a disk image of a megabyte (macOS, `hdiutil`).
    #[test]
    #[ignore = "makes and mounts a disk image of a megabyte: cargo test -- --ignored a_full_disk"]
    fn a_full_disk_takes_back_a_torn_line_and_every_later_place_stays_right() {
        let dir = std::env::temp_dir().join(format!("ms-full-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let image = dir.join("full.dmg");
        let mount = dir.join("disk");
        let made = std::process::Command::new("hdiutil").args(["create", "-size", "1m", "-fs", "HFS+", "-volname", "full", "-quiet"]).arg(&image).status().unwrap();
        assert!(made.success());
        let attached = std::process::Command::new("hdiutil").args(["attach", "-nobrowse", "-quiet", "-mountpoint"]).arg(&mount).arg(&image).status().unwrap();
        assert!(attached.success());
        let path = mount.join("c.jsonl");
        let result = std::panic::catch_unwind(|| {
            let mut journal = Journal::create(&path, &J::obj().with("agent", "claude")).unwrap();
            journal.append(r#"{"id":"i1","kind":"user","at":1,"text":"one","state":"sent"}"#, true).unwrap();
            // Fill the disk but for a little, then a line longer than that.
            let filler = mount.join("filler");
            let mut fill = File::create(&filler).unwrap();
            let block = vec![b'x'; 4096];
            while fill.write_all(&block).is_ok() {}
            drop(fill);
            let long = format!(r#"{{"id":"i2","kind":"text","at":2,"text":"{}"}}"#, "w".repeat(64 << 10));
            let failed = journal.append(&long, true).unwrap_err();
            assert_eq!(failed.raw_os_error(), Some(28), "{failed}");
            // Space again: the next line lands where it says, and is read back.
            std::fs::remove_file(&filler).unwrap();
            let place = journal.append(r#"{"id":"i3","kind":"user","at":3,"text":"three","state":"sending"}"#, true).unwrap();
            assert_eq!(journal.read(place).and_then(|i| i.str("id").map(str::to_owned)).as_deref(), Some("i3"));
            drop(journal);
            let (_, _, seen) = Journal::open(&path).unwrap();
            let ids: Vec<&str> = seen.iter().map(|s| s.id.as_str()).collect();
            assert_eq!(ids, ["i1", "i3"]);
        });
        let _ = std::process::Command::new("hdiutil").args(["detach", "-quiet", "-force"]).arg(&mount).status();
        let _ = std::fs::remove_dir_all(&dir);
        result.unwrap();
    }

    #[test]
    fn several_lines_are_there_together_and_what_the_disk_owes_comes_before_the_next() {
        let path = std::env::temp_dir().join(format!("ms-owed-{}.jsonl", new_id().unwrap()));
        let mut j = Journal::create(&path, &J::obj().with("agent", "claude")).unwrap();
        let line = |n: u32, text: &str| format!(r#"{{"id":"i{n}","kind":"user","at":{n},"text":"{text}"}}"#);
        let places = j.append_all(&[line(1, "one"), line(2, "two")], true).unwrap();
        let text = |j: &Journal, place| j.read(place).unwrap().str("text").unwrap().to_owned();
        assert_eq!(places.iter().map(|place| text(&j, *place)).collect::<Vec<_>>(), ["one", "two"]);
        // A full disk takes none of them, and what is so all the same is kept
        // for when there is room.
        let takes = j.refuse_writes(&path);
        assert!(j.append_all(&[line(3, "three"), line(4, "four")], true).is_err());
        assert!(!j.note(&[r#"{"id":"i1","kind":"gone","at":-1}"#], true));
        assert!(j.append(&line(5, "five"), false).is_err());
        j.take_writes(takes);
        let place = j.append(&line(6, "six"), true).unwrap();
        assert_eq!(text(&j, place), "six");
        drop(j);
        let (_, _, seen) = Journal::open(&path).unwrap();
        assert_eq!(seen.iter().map(|seen| (seen.id.as_str(), seen.kind.as_str())).collect::<Vec<_>>(), [("i1", "gone"), ("i2", "user"), ("i6", "user")]);
        std::fs::remove_file(path).unwrap();
    }

    /// What its start page would have back of a chat whose program is gone:
    /// each message once, also where several had just become one.
    #[test]
    fn what_was_not_sent_is_read_from_the_journal_once() {
        let (chat, folder) = (new_id().unwrap(), folder().unwrap());
        let mut j = Journal::create(&folder.join(format!("{chat}.jsonl")), &J::obj().with("chat", chat.as_str())).unwrap();
        for (id, more) in [
            (1, r#""text":"one two","state":"waiting","key":"k1","with":["k2"]"#),
            (2, r#""text":"two","state":"waiting","key":"k2""#),
            (3, r#""text":"went","state":"sent","key":"k3""#),
            (4, r#""text":"failed","state":"failed","key":"k4""#),
            (5, r#""text":"kept","state":"waiting","key":"k5""#),
        ] {
            j.append(&format!(r#"{{"id":"i{id}","kind":"user","at":{id},{more}}}"#), true).unwrap();
        }
        // Damaged as it was changed: what it said before counts.
        j.append(r#"{"id":"i5","kind":"user","at":5,"text":"ke"#, true).unwrap();
        let said = unsent(&chat).unwrap().unwrap();
        assert_eq!(said.iter().map(|item| item.str("text").unwrap()).collect::<Vec<_>>(), ["one two", "failed", "kept"]);
        drop(j);
        // A program that another test starts has it until it runs.
        assert!(let_go(&folder.join(format!("{chat}.jsonl"))));
        forget(&chat);
        assert_eq!(unsent(&chat).unwrap(), None);
    }

    /// A line that is none, one of a later version, one that was cut short and
    /// a second program that would write cost nothing of the rest.
    #[test]
    fn bad_lines_zero_tail_and_a_second_writer_are_isolated() {
        let path = std::env::temp_dir().join(format!("ms-lines-{}.jsonl", new_id().unwrap()));
        let mut j = Journal::create(&path, &J::obj().with("version", "later")).unwrap();
        j.append(r#"{"id":"i1","kind":"user","at":1,"text":"a"}"#, true).unwrap();
        j.append("not JSON", false).unwrap();
        j.append(r#"{"id":"i2","kind":"future","at":2,"unknown":true}"#, false).unwrap();
        j.append(r#"{"id":"i3","kind":"user","at":3,"text":"b"}"#, true).unwrap();
        let end = j.end;
        assert_eq!(Journal::open(&path).unwrap_err().kind(), io::ErrorKind::WouldBlock);
        j.file.write_all(b"{\"id\":\"i4\",\0\0\0").unwrap();
        drop(j);
        let (mut j, head, seen) = Journal::open(&path).unwrap();
        assert_eq!(head.str("version"), Some("later"));
        assert_eq!(seen.len(), 3);
        assert_eq!(j.file.metadata().unwrap().len(), end);
        assert_eq!(j.append(r#"{"id":"i5","kind":"user","at":5}"#, true).unwrap().0, end);
        drop(j);
        assert_eq!(Journal::open(&path).unwrap().2.len(), 4);
        std::fs::remove_file(path).unwrap();
    }
}
