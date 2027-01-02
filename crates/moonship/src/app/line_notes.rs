//! Notes on lines, one store a project's folder on a computer (0.31): the
//! notes written on lines of its files and on lines of its diffs, each with
//! the lines it is about as they were, its words, whether it was sent and
//! when, and whether it is resolved. Every window of the App has the same,
//! and a file keeps them while no window is open.
//!
//! Before 0.31 a file's notes and a diff's were kept apart: the file's in
//! `file-notes`, one file a project, the diff's in `notes`, one file a
//! workspace. The first time a store is opened their notes come into it,
//! and the old file goes only once the new one is written: a person's words
//! are never lost on the way (`bring_in`). A file that cannot be read, or is
//! of a newer Moonship, is never written over. One in which something is no
//! note is put aside before it is, and the notes before that are there.
//!
//! As Orca's "Annotate AI Diff" (`docs/.../review/annotate-ai-diff.mdx`):
//! notes stay on their lines once sent, Resolve folds them, and only those
//! not resolved and not sent yet go in the next message.
use super::kept;
use crate::wire::{Reader, Writer};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Instant;

pub mod card;
pub mod head;

/// The kind of the store's file, and the version of what it holds.
pub const KIND: &str = "line-notes";
/// 2 keeps each note's id, so that every process that reads the store knows
/// a note by the same id (0.31).
const VERSION: u8 = 2;
/// The kinds of the files before 0.31: a project's files' notes, and a
/// workspace's diff's.
pub const OLD_FILES: &str = "file-notes";
pub const OLD_DIFF: &str = "notes";
/// The most lines one note is on, and notes a project keeps that are not
/// resolved. Resolved ones past `RESOLVED` go, the oldest first.
pub const LINES: usize = 400;
pub const MOST: usize = 200;
const RESOLVED: usize = 100;
const DRAFTS: usize = 50;
const INTRO: &str = "Please review these notes against the current files. The quoted lines are as they were when I wrote each note.\n";
/// The same over the notes on a plan, which go with the answer to it: what
/// every client says, held to by the shared cases.
const PLAN_INTRO: &str = "My notes on your plan. The quoted lines are the plan's.";
pub const TOO_LONG: &str = "That is too much for one message. Shorten a note or choose fewer lines.";
pub const TOO_MANY: &str = "Choose at most 400 lines for a note.";
pub const FULL: &str = "That is as many notes as a project keeps. Send or resolve some first.";
pub const NEWER: &str = "A newer Moonship keeps the notes of this project. Write them there.";
pub const UNREADABLE: &str = "The notes of this project could not be read, so nothing is written over them.";
pub const SOME: &str = "Some notes of this project could not be read. The file with them is kept beside the others.";

/// Lines of a file, from 0, and their text as it was when the note was
/// written.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FileAt {
    pub path: String,
    pub start: usize,
    pub end: usize,
    pub lines: Vec<String>,
    /// Its lines are no longer in the file as they were.
    pub changed: bool,
}

/// Lines of a diff: which diff (what is not committed, a commit, the
/// branch), the file, the lines by their index in the diff with their
/// mark and text, and how they read in a message.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DiffAt {
    /// 0 what is not committed, 1 a commit, 2 the branch.
    pub source: u32,
    pub commit: Vec<u8>,
    pub path: String,
    pub staged: bool,
    pub digest: [u8; 32],
    pub start: usize,
    pub end: usize,
    /// Each line: whether it was added (else there before), and its text.
    pub lines: Vec<(bool, String)>,
    /// Its lines are no longer in the diff.
    pub lost: bool,
    pub title: String,
    pub within: String,
    pub quote: String,
}

/// Lines of a plan that an agent asks to start on, in its chat, and their
/// text. A plan does not change: another is another text of the chat.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PlanAt {
    /// The plan's text and the card that asks about it, by their ids there.
    pub plan: String,
    pub ask: String,
    pub start: usize,
    pub end: usize,
    pub lines: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum At {
    File(FileAt),
    Diff(DiffAt),
    Plan(PlanAt),
}

impl Default for At {
    fn default() -> Self {
        At::File(FileAt::default())
    }
}

#[derive(Clone, Debug, Default)]
pub struct Note {
    /// Which note it is while the App runs, never kept.
    pub id: u64,
    pub at: At,
    pub body: String,
    pub resolved: bool,
    /// When it was sent, in seconds since 1970; 0 while it was not.
    pub sent: u64,
    /// When it was written.
    pub written: u64,
}

/// Notes are alike by where they are and what they say, whoever they are.
impl PartialEq for Note {
    fn eq(&self, other: &Note) -> bool {
        (&self.at, &self.body, self.resolved, self.sent) == (&other.at, &other.body, other.resolved, other.sent)
    }
}

impl Eq for Note {}

/// A new note's id: kept in the store, and the same in every process that
/// reads it, as no two processes make the same one.
pub fn fresh() -> u64 {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    let digest = crate::sys::sha256(format!("{}\0{now}\0{n}", std::process::id()).as_bytes());
    u64::from_le_bytes(digest[..8].try_into().unwrap_or([1; 8])) | 1
}

impl Note {
    pub fn new(at: At, body: String) -> Note {
        Note { id: fresh(), at, body, resolved: false, sent: 0, written: crate::core::seconds() }
    }

    /// The file it is on, as the project names it.
    pub fn path(&self) -> &str {
        match &self.at {
            At::File(at) => &at.path,
            At::Diff(at) => &at.path,
            At::Plan(_) => "",
        }
    }

    /// Its first and last line, from 0: of the file, the diff or the plan.
    pub fn span(&self) -> (usize, usize) {
        match &self.at {
            At::File(at) => (at.start, at.end),
            At::Diff(at) => (at.start, at.end),
            At::Plan(at) => (at.start, at.end),
        }
    }

    /// Whether its lines are no longer as they were.
    pub fn moved_away(&self) -> bool {
        match &self.at {
            At::File(at) => at.changed,
            At::Diff(at) => at.lost,
            At::Plan(_) => false,
        }
    }

    /// Waits to be sent: neither resolved nor sent yet.
    pub fn open(&self) -> bool {
        !self.resolved && self.sent == 0
    }

    /// Where it is, as a person reads it in a list: `orbit.rs:13–15`.
    pub fn place(&self) -> String {
        let name = self.path().rsplit('/').next().unwrap_or_default();
        let name = crate::app::text_field::visible(name);
        match &self.at {
            At::File(at) if at.start == at.end => format!("{name}:{}", at.start + 1),
            At::File(at) => format!("{name}:{}–{}", at.start + 1, at.end + 1),
            // A diff's lines are named by the title it made of them.
            At::Diff(at) => at.title.rsplit('/').next().unwrap_or(&at.title).replace("–#", "–").replace('#', ":"),
            At::Plan(at) => lines_said(at.start, at.end),
        }
    }

    /// The words of a message for it: where, the lines, and what it says.
    fn told(&self) -> String {
        let body = self.body.trim();
        match &self.at {
            At::File(at) => {
                let path = crate::app::text_field::visible(&at.path);
                let lines = if at.start == at.end { format!("{path}#{}", at.start + 1) } else { format!("{path}#{}–#{}", at.start + 1, at.end + 1) };
                let changed = if at.changed { " (these lines have changed since)" } else { "" };
                let quoted: String = at.lines.iter().map(|line| format!("> {line}\n")).collect();
                format!("{lines}{changed}\n{quoted}{body}\n")
            }
            At::Diff(at) => format!("{}{}\n{}\n{body}\n", at.title, at.within, at.quote),
            At::Plan(at) => {
                let quoted: String = at.lines.iter().map(|line| format!("{}\n", format!("> {line}").trim_end())).collect();
                format!("{}\n{quoted}{body}", lines_said(at.start, at.end))
            }
        }
    }

    fn write(&self, w: &mut Writer) {
        match &self.at {
            At::File(at) => {
                w.u32(0).str(&at.path).u64(at.start as u64).u64(at.end as u64).strs(&at.lines).u32(at.changed.into());
            }
            At::Diff(at) => {
                w.u32(1).u32(at.source).bytes(&at.commit).str(&at.path).u32(at.staged.into()).bytes(&at.digest);
                w.u64(at.start as u64).u64(at.end as u64).u32(at.lines.len() as u32);
                for (added, text) in &at.lines {
                    w.u32((*added).into()).str(text);
                }
                w.u32(at.lost.into()).str(&at.title).str(&at.within).str(&at.quote);
            }
            At::Plan(at) => {
                w.u32(2).str(&at.plan).str(&at.ask).u64(at.start as u64).u64(at.end as u64).strs(&at.lines);
            }
        }
        w.str(&self.body).u32(self.resolved.into()).u64(self.sent).u64(self.written).u64(self.id);
    }

    /// Whatever was written is read, of any number of lines: a note on more
    /// of them than one is written on today cost a project all it had. None
    /// only where nobody can tell where it ends.
    fn read(r: &mut Reader<'_>, version: u8) -> Option<Note> {
        let at = match r.u32()? {
            0 => {
                let (path, start, _) = (text(r)?, r.u64()?, r.u64()?);
                let count = r.u32()?;
                let (start, end, lines) = lines_from(start, count, r, text)?;
                At::File(FileAt { path, start, end, lines, changed: flag(r)? })
            }
            1 => {
                let (source, commit, path, staged) = (r.u32()?, r.bytes()?.to_vec(), text(r)?, flag(r)?);
                // Without it the lines are found by what they say.
                let digest = r.bytes()?.try_into().unwrap_or([0; 32]);
                let (start, _, count) = (r.u64()?, r.u64()?, r.u32()?);
                let (start, end, lines) = lines_from(start, count, r, |r| Some((flag(r)?, text(r)?)))?;
                At::Diff(DiffAt { source, commit, path, staged, digest, start, end, lines, lost: flag(r)?, title: text(r)?, within: text(r)?, quote: text(r)? })
            }
            2 => {
                let (plan, ask, start, _) = (text(r)?, text(r)?, r.u64()?, r.u64()?);
                let count = r.u32()?;
                let (start, end, lines) = lines_from(start, count, r, text)?;
                At::Plan(PlanAt { plan, ask, start, end, lines })
            }
            _ => return None,
        };
        let (body, resolved, sent, written) = (text(r)?, flag(r)?, r.u64()?, r.u64()?);
        let id = if version >= 2 { Some(r.u64()?).filter(|id| *id != 0) } else { None };
        Some(Note { id: id.unwrap_or_else(fresh), at, body, resolved, sent, written })
    }
}

/// "Line 4" or "Lines 6–7", for lines counted from 0.
pub fn lines_said(start: usize, end: usize) -> String {
    if start == end { format!("Line {}", start + 1) } else { format!("Lines {}–{}", start + 1, end + 1) }
}

fn flag(r: &mut Reader<'_>) -> Option<bool> {
    Some(r.u32()? != 0)
}

/// Words as they stand there: a byte that is no text costs itself.
fn text(r: &mut Reader<'_>) -> Option<String> {
    Some(String::from_utf8_lossy(r.bytes()?).into_owned())
}

/// The `count` lines of a note that begins at `start`, and where it ends:
/// behind as many as there are, and it has one at least.
fn lines_from<T: Default>(start: u64, count: u32, r: &mut Reader<'_>, line: impl Fn(&mut Reader<'_>) -> Option<T>) -> Option<(usize, usize, Vec<T>)> {
    // Each has four bytes at least: no more are made room for.
    let count = Some(count as usize).filter(|count| *count <= r.0.len() / 4)?;
    let mut lines = (0..count).map(|_| line(r)).collect::<Option<Vec<T>>>()?;
    if lines.is_empty() {
        lines.push(T::default());
    }
    let start = start.min(u64::from(u32::MAX)) as usize;
    Some((start, start + lines.len() - 1, lines))
}

#[derive(Clone, Debug)]
struct Change {
    draft: bool,
    id: u64,
    // The revision before the first pending change, including its lines
    // and words. An id alone survives edits in other windows.
    base: Option<[u8; 32]>,
    typed: bool,
    note: Option<Note>,
}

/// The notes of one project's folder.
#[derive(Debug, Default)]
pub struct Book {
    pub notes: Vec<Note>,
    /// What was typed for lines and left, there again for the same lines.
    pub drafts: Vec<Note>,
    /// The notes the last message took, by id: Undo makes them unsent.
    last_sent: Vec<u64>,
    /// The note deleted last, where it was: there to bring back.
    deleted: Option<(usize, Note)>,
    /// Its file is of a newer Moonship: nothing is written over it.
    pub newer: bool,
    /// Its file is there and could not be read: nothing is written over it.
    pub unreadable: bool,
    /// Something in its file is no note, and what is behind it is not here
    /// either: the file is put aside before one is written without that. And
    /// whether it was, in this run.
    broken: bool,
    aside: bool,
    /// Something changed that its file does not have yet.
    changed: bool,
    /// It only rises: every time there is something else to show.
    pub edition: u64,
    /// The file as it was read or written last, by its length and time:
    /// another process that wrote it since is read again first.
    stamp: Option<(u64, std::time::SystemTime)>,
    /// This process's changes that its file does not have yet, by the id
    /// of the note or draft (none: taken away), and since when they wait:
    /// made again on what the store holds once its lock is had (0.31).
    pending: Vec<Change>,
    /// Those that are on their way to the disk now, with the journals they
    /// stand in.
    going: Option<(Vec<Change>, Vec<PathBuf>)>,
    /// The journals that hold what waits: each goes once its file has that.
    journals: Vec<PathBuf>,
    checked: bool,
    pending_since: Option<Instant>,
}

impl Book {
    /// Something changed, to be written down and shown again.
    pub fn touch(&mut self) {
        self.changed = true;
        self.edition += 1;
    }

    /// The note `id`, by where it is.
    pub fn index(&self, id: u64) -> Option<usize> {
        self.notes.iter().position(|note| note.id == id)
    }

    /// Whether the person has notes here that are not shown.
    pub fn lacks_some(&self) -> bool {
        self.broken || self.aside
    }

    /// Whether it takes no further note: as many as it keeps, or so much in
    /// them that its file would soon be larger than any that is read.
    pub fn full(&self) -> bool {
        let long = |note: &Note| match &note.at {
            At::File(at) => at.lines.iter().map(|line| line.len() + 4).sum(),
            At::Diff(at) => at.quote.len() + at.lines.iter().map(|(_, line)| line.len() + 8).sum::<usize>(),
            At::Plan(at) => at.lines.iter().map(|line| line.len() + 4).sum(),
        };
        self.unresolved() >= MOST || self.notes.iter().chain(&self.drafts).map(|note| note.body.len() + long(note) + 200).sum::<usize>() > kept::MOST as usize / 4 * 3
    }

    /// How many notes are not resolved.
    pub fn unresolved(&self) -> usize {
        self.notes.iter().filter(|note| !note.resolved).count()
    }

    /// Resolved ones past their number go, the oldest first; and of those on
    /// plans the sent ones past theirs, which nobody resolves.
    fn trim(&mut self) {
        let past = |notes: &mut Vec<Note>, most: usize, of: fn(&Note) -> bool| {
            let mut old: Vec<(u64, u64)> = notes.iter().filter(|note| of(note)).map(|note| (note.written, note.id)).collect();
            if old.len() > most {
                old.sort_unstable();
                old.truncate(old.len() - most);
                notes.retain(|note| !old.contains(&(note.written, note.id)));
            }
        };
        past(&mut self.notes, RESOLVED, |note| note.resolved);
        past(&mut self.notes, MOST, |note| note.sent != 0 && matches!(note.at, At::Plan(_)));
        if self.drafts.len() > DRAFTS {
            self.drafts.drain(..self.drafts.len() - DRAFTS);
        }
    }
}

/// What a kept file holds: also of one that is not whole, as far as it reads.
#[derive(Debug, PartialEq, Eq)]
enum Kept {
    Notes { notes: Vec<Note>, drafts: Vec<Note>, whole: bool },
    Newer,
}

fn encode(book: &Book, at: &[String; 2]) -> Vec<u8> {
    if book.notes.is_empty() && book.drafts.is_empty() {
        return Vec::new();
    }
    let mut w = Writer::default();
    w.tag(VERSION).str(&at[0]).str(&at[1]).u32(book.notes.len() as u32);
    book.notes.iter().for_each(|note| note.write(&mut w));
    w.u32(book.drafts.len() as u32);
    book.drafts.iter().for_each(|note| note.write(&mut w));
    w.finish()
}

/// The length first, then the version. Of a file that was cut short, or in
/// which something is no note, those before that are read, and it is said to
/// be not whole.
fn decode(bytes: &[u8]) -> Kept {
    let (head, body) = bytes.split_at(bytes.len().min(4));
    let as_long = <[u8; 4]>::try_from(head).is_ok_and(|head| u32::from_le_bytes(head) as usize == body.len());
    let mut r = Reader(body);
    let version = match r.u8() {
        Some(v) if v > VERSION && as_long => return Kept::Newer,
        Some(v @ 1..=VERSION) => v,
        _ => return Kept::Notes { notes: Vec::new(), drafts: Vec::new(), whole: false },
    };
    let (mut notes, mut drafts) = (Vec::new(), Vec::new());
    let mut read = || {
        let _at = [text(&mut r)?, text(&mut r)?];
        for list in [&mut notes, &mut drafts] {
            for _ in 0..r.u32()? {
                list.push(Note::read(&mut r, version)?);
            }
        }
        r.0.is_empty().then_some(())
    };
    let whole = read().is_some() && as_long;
    Kept::Notes { notes, drafts, whole }
}

/// The books of the projects whose notes were read, by where they are
/// kept: every window of the App has the same.
static BOOKS: Mutex<Vec<(PathBuf, Book)>> = Mutex::new(Vec::new());
/// The computer and folder of the project whose notes are kept at a place.
static WHERE: Mutex<Vec<(PathBuf, [String; 2])>> = Mutex::new(Vec::new());
/// The old files looked at in this run of the App, so each is read once.
static LOOKED: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

/// Where the notes of the project in folder `root` on a computer are kept.
/// The first time in a run, the notes on its files kept before 0.31 come
/// in.
pub fn place(computer: &str, root: &str) -> Option<PathBuf> {
    if root.is_empty() {
        return None;
    }
    let place = kept::path(KIND, &[computer, root])?;
    let new = {
        let mut known = WHERE.lock().unwrap_or_else(PoisonError::into_inner);
        let new = !known.iter().any(|(p, _)| *p == place);
        if new {
            known.push((place.clone(), [computer.to_owned(), root.to_owned()]));
        }
        new
    };
    if new && let Some(old) = kept::path(OLD_FILES, &[computer, root]) {
        bring_in(&place, &old, Old::Files);
    }
    Some(place)
}

/// The same, with the notes of a workspace's diff kept before 0.31 brought
/// in too, the first time in a run.
pub fn place_of_workspace(computer: &str, root: &str, workspace: &str) -> Option<PathBuf> {
    let place = place(computer, root)?;
    if !super::projects::Projects::stands_in(workspace)
        && let Some(old) = kept::path(OLD_DIFF, &[computer, workspace])
    {
        bring_in(&place, &old, Old::Diff);
    }
    Some(place)
}

/// Whose notes are kept at `place`: the folder of a repository, or the
/// workspace a pull request is of.
pub fn whose(place: &Path) -> String {
    let [_, at] = place_of(place);
    match at.strip_prefix(PULLS).and_then(|rest| rest.split('\0').next()) {
        Some(workspace) => workspace.to_owned(),
        None => at,
    }
}

/// Where the notes on the diff of a pull request are kept: by its workspace
/// and what is shown of it, as it has no folder here.
pub fn place_of_pull(computer: &str, workspace: &str, title: &str) -> Option<PathBuf> {
    place(computer, &format!("{PULLS}{workspace}\0{title}"))
}

const PULLS: &str = "pull request\0";

/// Where the notes on the plans of chat `chat` on a computer are kept: in a
/// store of its own, so that one of an older Moonship, which knows of no
/// such notes, still reads every project's.
pub fn place_of_chat(computer: &str, chat: &str) -> Option<PathBuf> {
    (!chat.is_empty()).then(|| place(computer, &format!("{PLANS}{chat}")))?
}

/// How the store of a chat begins, where a project's has its folder.
const PLANS: &str = "plans of\0";

fn place_of(place: &Path) -> [String; 2] {
    let known = WHERE.lock().unwrap_or_else(PoisonError::into_inner);
    known.iter().find(|(p, _)| p == place).map(|(_, at)| at.clone()).unwrap_or_default()
}

fn load(place: &Path) -> Book {
    let stamp = stamp_of(place);
    let book = match kept::read(place).map(|bytes| bytes.map(|bytes| decode(&bytes))) {
        Ok(None) => Book::default(),
        Ok(Some(Kept::Notes { notes, drafts, whole })) => Book { notes, drafts, broken: !whole, ..Book::default() },
        Ok(Some(Kept::Newer)) => Book { newer: true, ..Book::default() },
        Err(_) => Book { unreadable: true, ..Book::default() },
    };
    Book { stamp, ..book }
}

/// As the next window finds them: every book under `at` is written down, and
/// read anew once it is asked for.
#[cfg(test)]
pub fn as_after_a_restart(at: &Path) {
    kept::settle();
    books().retain(|(p, _)| !p.starts_with(at));
    // What still waited has nothing to write now. Until it was asked, another
    // thread may have the store's lock for it.
    kept::settle();
}

/// The store's file by its length and the time it was written.
fn stamp_of(place: &Path) -> Option<(u64, std::time::SystemTime)> {
    let meta = std::fs::metadata(place).ok()?;
    Some((meta.len(), meta.modified().ok()?))
}

/// The store's lock while what is new goes to the disk, so that two
/// processes' changes never cross: tried `TRIES` times over some tens of
/// milliseconds, never waited for. Not had (another process holds it, a disk
/// that does not answer), the change waits with this process and goes at a
/// later turn.
pub enum Held {
    Had(#[allow(dead_code, reason = "held to the change's end: its drop lets the lock go")] std::fs::File),
    /// There is no lock to take (a folder that cannot be made, as a
    /// read-only one): the change goes on, as nothing else can write there.
    Unlocked,
    Busy,
}

fn hold(place: &Path, tries: usize) -> Held {
    // One for all the stores, beside their folder: no file of its own
    // stays among the notes.
    let Some(folder) = place.parent() else { return Held::Unlocked };
    let path = folder.with_extension("lock");
    if let Some(parent) = folder.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let Ok(file) = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(path) else { return Held::Unlocked };
    for turn in 0..tries {
        match file.try_lock() {
            Ok(()) => return Held::Had(file),
            Err(std::fs::TryLockError::WouldBlock) if turn + 1 < tries => std::thread::sleep(std::time::Duration::from_millis(8)),
            Err(std::fs::TryLockError::WouldBlock) => return Held::Busy,
            Err(std::fs::TryLockError::Error(_)) => return Held::Unlocked,
        }
    }
    Held::Busy
}

/// How often the lock is tried, 8 milliseconds apart.
const TRIES: usize = 5;
/// After how long changes that wait for the lock are said to.
const SAID_AFTER: std::time::Duration = std::time::Duration::from_secs(3);
pub const SAVING: &str = "Notes are being saved…";

fn books() -> MutexGuard<'static, Vec<(PathBuf, Book)>> {
    BOOKS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The book of the notes at `place`: read if it was not, and again where
/// another process wrote it since. The first time what a process that ended
/// left beside it comes in, under the store's lock: `locked` where that is
/// had already, else once it is free, as this may be the window's thread.
fn open<'a>(books: &'a mut Vec<(PathBuf, Book)>, place: &Path, locked: bool) -> &'a mut Book {
    let at = books.iter().position(|(p, _)| p == place).unwrap_or_else(|| {
        books.push((place.to_owned(), load(place)));
        books.len() - 1
    });
    let book = &mut books[at].1;
    book.read_again(place);
    if !book.checked && !book.newer && !book.unreadable {
        let lock = (!locked).then(|| hold(place, 1));
        if locked || matches!(lock, Some(Held::Had(_))) {
            book.checked = true;
            book.recover(place);
        }
    }
    book
}

/// Does `f` to the notes kept at `place`. Each call is one change, made to
/// what is there now, and written down after by a thread of its own: what
/// calls this as somebody types waits for no disk.
pub fn with<T>(place: &Path, f: impl FnOnce(&mut Book) -> T) -> T {
    let mut books = books();
    let book = open(&mut books, place, false);
    let out = book.change(f);
    let waits = book.waits();
    drop(books);
    if waits {
        kept::later_of(place, write_down);
    }
    out
}

/// The same under the store's lock, and on the disk as it comes back: for
/// what takes notes from here to another place, which of two processes one
/// may do. None where the lock is not had.
pub fn at_once<T>(place: &Path, f: impl FnOnce(&mut Book) -> T) -> Option<T> {
    kept::settle();
    let lock = hold(place, TRIES);
    if matches!(lock, Held::Busy) {
        return None;
    }
    let mut books = books();
    let book = open(&mut books, place, matches!(lock, Held::Had(_)));
    let out = book.change(f);
    if let Some(bytes) = book.goes(place) {
        let written = put(place, &bytes, book.broken);
        book.went(place, written.is_ok());
    }
    let waits = book.waits();
    drop(books);
    if waits {
        kept::later_of(place, write_down);
    }
    Some(out)
}

/// Writes down what is new at `place`, on the thread that does this: under
/// the store's lock, on what its file holds by then. While the disk is at it
/// the book is anybody's, and what changes meanwhile goes after.
fn write_down(place: &Path) -> std::io::Result<()> {
    let waits = |books: &[(PathBuf, Book)]| books.iter().any(|(p, book)| p == place && book.waits());
    if !waits(&books()) {
        return Ok(());
    }
    let later = || Err(std::io::ErrorKind::WouldBlock.into());
    let lock = hold(place, TRIES);
    if matches!(lock, Held::Busy) {
        return later();
    }
    let mut all = books();
    let Some((_, book)) = all.iter_mut().find(|(p, _)| p == place) else { return Ok(()) };
    book.read_again(place);
    // Kept apart until a file is there that can be read.
    let Some(bytes) = book.goes(place) else { return later() };
    let broken = book.broken;
    drop(all);
    let written = put(place, &bytes, broken);
    let mut all = books();
    if let Some((_, book)) = all.iter_mut().find(|(p, _)| p == place) {
        book.went(place, written.is_ok());
    }
    written
}

/// Writes the file at `place` anew. One that is not whole has another name
/// before that: what nobody could read in it is there for who can.
fn put(place: &Path, bytes: &[u8], broken: bool) -> std::io::Result<()> {
    if broken {
        let aside = kept::store(place).aside().map_err(|trouble| std::io::Error::other(trouble.to_string()))?;
        eprintln!("moonship: some notes could not be read: {} has them", aside.display());
    }
    kept::put(place, bytes)
}

/// What `f` finds in the notes kept at `place`, to be read alone: without the
/// store's lock, as its file is put in its place whole.
pub fn look<T>(place: &Path, f: impl FnOnce(&Book) -> T) -> T {
    let books = books();
    let known = books.iter().find(|(p, book)| p == place && book.checked && !book.is_behind(place));
    if let Some((_, book)) = known {
        return f(book);
    }
    drop(books);
    with(place, |book| f(book))
}

/// Whether changes to the notes at `place` wait for the disk, or for the
/// store's lock, for long enough to say so.
pub fn saving(place: &Path) -> bool {
    books().iter().any(|(p, book)| p == place && book.pending_since.is_some_and(|since| since.elapsed() >= SAID_AFTER))
}

/// Whether any changes are not on the disk yet.
pub fn waiting_to_save() -> bool {
    books().iter().any(|(_, book)| book.waits() || book.going.is_some())
}

/// Before the program ends: comes back once the changes that wait are on the
/// disk. Give a short-lived writer time to leave. If the store is still
/// unavailable, keep a private journal for its next successful open.
pub fn flush_waiting() {
    for _ in 0..4 {
        kept::settle();
        if !waiting_to_save() { return; }
    }
    for (place, book) in books().iter_mut() {
        if !book.pending.is_empty() && let Err(error) = book.journal(place) {
            eprintln!("Moonship could not keep pending notes: {error}");
        }
    }
}

// The journal is separate from the shared notes file. Keep the latter's
// encoding unchanged and leave journals of unknown formats untouched.
const JOURNAL: u8 = 1;

fn revision(note: &Note) -> [u8; 32] {
    let mut w = Writer::default();
    note.write(&mut w);
    crate::sys::sha256(&w.finish())
}

impl Book {
    /// Whether its file does not have all of it yet.
    fn waits(&self) -> bool {
        self.changed || !self.pending.is_empty()
    }

    /// Whether another process wrote its file since. None does while this
    /// one is at it.
    fn is_behind(&self, place: &Path) -> bool {
        self.going.is_none() && (self.unreadable || self.stamp != stamp_of(place))
    }

    /// Takes in what another process wrote, with this one's waiting changes
    /// made again on it.
    fn read_again(&mut self, place: &Path) {
        if !self.is_behind(place) {
            return;
        }
        let now = load(place);
        (self.notes, self.drafts, self.newer, self.unreadable, self.broken, self.stamp) = (now.notes, now.drafts, now.newer, now.unreadable, now.broken, now.stamp);
        if !self.newer && !self.unreadable {
            self.replay();
        }
        self.edition += 1;
    }

    /// Does `f` to it, and remembers what that changed until its file has it.
    fn change<T>(&mut self, f: impl FnOnce(&mut Book) -> T) -> T {
        let (notes, drafts) = (self.notes.clone(), self.drafts.clone());
        let out = f(self);
        self.note_changes(&notes, &drafts);
        if self.newer || self.unreadable {
            // Keep the edits apart until a compatible file can be read.
            self.pending_since = None;
        } else if self.waits() {
            self.pending_since.get_or_insert_with(Instant::now);
        }
        out
    }

    /// What its file is to hold now, for the disk to take: none where
    /// nothing is new, where the disk is at it already, or where nothing may
    /// be written over what it holds.
    fn goes(&mut self, place: &Path) -> Option<Vec<u8>> {
        if self.newer || self.unreadable || self.going.is_some() || !self.waits() {
            return None;
        }
        self.trim();
        self.changed = false;
        self.going = Some((std::mem::take(&mut self.pending), std::mem::take(&mut self.journals)));
        Some(encode(self, &place_of(place)))
    }

    /// Its file has that now; or the disk did not take it, and it waits
    /// again, under what changed since.
    fn went(&mut self, place: &Path, written: bool) {
        let (going, journals) = self.going.take().unwrap_or_default();
        if written {
            self.aside |= std::mem::take(&mut self.broken);
            self.stamp = stamp_of(place);
            self.pending_since = self.waits().then(Instant::now);
            for file in journals {
                let _ = std::fs::remove_file(file);
            }
            return;
        }
        self.changed = true;
        self.journals.extend(journals);
        for change in going.into_iter().rev() {
            match self.pending.iter_mut().find(|c| c.draft == change.draft && c.id == change.id) {
                Some(newer) => (newer.base, newer.typed) = (change.base, newer.typed || change.typed),
                None => self.pending.insert(0, change),
            }
        }
    }

    /// Leaves what waits beside its file for the next opening. Where the
    /// program goes on after all, the next write takes it away again.
    fn journal(&mut self, place: &Path) -> std::io::Result<()> {
        let mut w = Writer::default();
        w.tag(JOURNAL);
        for change in &self.pending {
            w.u32(change.draft.into()).u64(change.id).u32(change.base.is_some().into());
            if let Some(base) = change.base { w.bytes(&base); }
            w.u32(change.typed.into()).u32(change.note.is_some().into());
            if let Some(note) = &change.note { note.write(&mut w); }
        }
        let file = place.with_extension("pending").join(format!("{:016x}", fresh()));
        kept::put(&file, &w.finish())?;
        self.journals.push(file);
        Ok(())
    }

    fn recover(&mut self, place: &Path) {
        fn changes(bytes: &[u8]) -> Option<Vec<Change>> {
            let mut r = Reader(bytes);
            if r.u32()? as usize != r.0.len() || r.u8()? != JOURNAL { return None; }
            let mut out = Vec::new();
            while !r.0.is_empty() {
                let (draft, id) = (flag(&mut r)?, r.u64()?);
                let base = if flag(&mut r)? { Some(r.bytes()?.try_into().ok()?) } else { None };
                let typed = flag(&mut r)?;
                let note = if flag(&mut r)? {
                    Some(Note::read(&mut r, VERSION).filter(|n| n.id == id)?)
                } else { None };
                out.push(Change { draft, id, base, typed, note });
            }
            Some(out)
        }
        let dir = place.with_extension("pending");
        let Ok(entries) = std::fs::read_dir(dir) else { return };
        let local = std::mem::take(&mut self.pending);
        let mut files: Vec<_> = entries.flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_file()) && e.path().extension().is_none()).collect();
        files.sort_by_key(|e| stamp_of(&e.path()).map(|(_, time)| time));
        for file in files {
            if let Ok(Some(bytes)) = kept::read(&file.path()) && let Some(changes) = changes(&bytes) {
                self.pending.extend(changes);
                self.journals.push(file.path());
            }
        }
        self.pending.extend(local);
        self.replay();
    }

    /// What `f` changed of the notes and drafts, by their ids, kept to be
    /// made again on the store as it is when the lock is had.
    fn note_changes(&mut self, notes: &[Note], drafts: &[Note]) {
        for (draft, before, after) in [(false, notes, &self.notes), (true, drafts, &self.drafts)] {
            let mut changes = Vec::new();
            for note in after.iter() {
                if !before.iter().any(|old| old.id == note.id && old == note) {
                    changes.push((draft, note.id, Some(note.clone())));
                }
            }
            for old in before {
                if !after.iter().any(|note| note.id == old.id) {
                    changes.push((draft, old.id, None));
                }
            }
            for (draft, id, note) in changes {
                let old = before.iter().find(|n| n.id == id);
                let pending = self.pending.iter().find(|c| c.draft == draft && c.id == id);
                let base = pending.map_or_else(|| old.map(revision), |c| c.base);
                let typed = pending.is_some_and(|c| c.typed)
                    || note.as_ref().is_some_and(|n| old.is_none_or(|o| o.body != n.body));
                self.pending.retain(|c| c.draft != draft || c.id != id);
                self.pending.push(Change { draft, id, base, typed, note });
            }
        }
    }

    /// This process's waiting changes made again on what was just read.
    fn replay(&mut self) {
        for Change { draft, id, base, typed, note } in self.pending.clone() {
            let list = if draft { &mut self.drafts } else { &mut self.notes };
            let index = list.iter().position(|old| old.id == id);
            if index.map(|at| revision(&list[at])) != base {
                // A different revision won the lock. Never mark it sent,
                // resolve or remove it. Keep competing words off the send list.
                if typed && let Some(mut note) = note
                    && !index.is_some_and(|at| list[at].body == note.body && list[at].at == note.at)
                    && !self.drafts.iter().any(|n| n.body == note.body && n.at == note.at)
                {
                    note.id = fresh();
                    self.drafts.push(note);
                }
                continue;
            }
            match (index, note) {
                (Some(at), Some(note)) => list[at] = note,
                (None, Some(note)) => list.push(note),
                (Some(at), None) => {
                    list.remove(at);
                }
                (None, None) => {}
            }
        }
    }
}

/// The edition of the notes at `place`: it rises with every change.
pub fn edition(place: &Path) -> u64 {
    with(place, |book| book.edition)
}

/// Which old store a file is of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Old {
    Files,
    Diff,
}

/// The notes of an old file come into the store at `place`, those it has
/// already left out; the old file goes only once the store, with them, is
/// on the disk. An old file that cannot be read stays as it is, and so do
/// all where the store is of a newer Moonship or cannot be read.
pub fn bring_in(place: &Path, old: &Path, which: Old) {
    {
        let mut looked = LOOKED.lock().unwrap_or_else(PoisonError::into_inner);
        if looked.iter().any(|p| p == old) {
            return;
        }
        looked.push(old.to_owned());
    }
    let Ok(Some(bytes)) = kept::read(old) else { return };
    let Some((notes, drafts)) = (match which {
        Old::Files => old_files(&bytes),
        Old::Diff => old_diff(&bytes),
    }) else {
        return;
    };
    // The old file goes only once the store, with its notes, is on the
    // disk; where the lock was not had, it is looked at again next time.
    if takes(place, notes, drafts) {
        let _ = kept::put(old, &[]);
    } else {
        LOOKED.lock().unwrap_or_else(PoisonError::into_inner).retain(|p| p != old);
    }
}

/// Puts notes and drafts in the store at `place`, those it has already left
/// out: whether they are on the disk there.
fn takes(place: &Path, notes: Vec<Note>, drafts: Vec<Note>) -> bool {
    let taken = at_once(place, |book| {
        if book.newer || book.unreadable {
            return false;
        }
        for note in notes {
            if !book.notes.iter().any(|n| n.at == note.at && n.body == note.body) {
                book.notes.push(note);
            }
        }
        for draft in drafts {
            if !book.drafts.iter().any(|d| d.at == draft.at) {
                book.drafts.push(draft);
            }
        }
        book.touch();
        true
    });
    taken == Some(true) && look(place, |book| !book.waits())
}

/// The notes on files of a repository that are kept at `around`, with those of
/// a folder around it, go to its own store at `place`: they were written while
/// its files went by that folder. `way` leads there from it.
pub fn part(around: &Path, way: &str, place: &Path) {
    let inside = |note: &Note| match &note.at {
        At::File(at) => at.path.strip_prefix(way)?.strip_prefix('/').map(str::to_owned),
        _ => None,
    };
    let theirs = |notes: &[Note]| -> Vec<Note> {
        let its = |note: &Note| {
            let (path, mut note) = (inside(note)?, note.clone());
            if let At::File(at) = &mut note.at {
                at.path = path;
            }
            Some(note)
        };
        notes.iter().filter_map(its).collect()
    };
    let (notes, drafts) = look(around, |book| (theirs(&book.notes), theirs(&book.drafts)));
    if notes.is_empty() && drafts.is_empty() || !takes(place, notes, drafts) {
        return;
    }
    with(around, |book| {
        book.notes.retain(|note| inside(note).is_none());
        book.drafts.retain(|draft| inside(draft).is_none());
        book.touch();
    });
}

/// The notes of a `file-notes` file of 0.29 or 0.30: version 1, or 2 with
/// the computer and folder.
fn old_files(bytes: &[u8]) -> Option<(Vec<Note>, Vec<Note>)> {
    let head = <[u8; 4]>::try_from(bytes.get(..4)?).ok()?;
    let body = bytes.get(4..)?;
    (u32::from_le_bytes(head) as usize == body.len()).then_some(())?;
    let mut r = Reader(body);
    let version = r.u8()?;
    (1..=2).contains(&version).then_some(())?;
    if version == 2 {
        r.str()?;
        r.str()?;
    }
    let count = r.u32()? as usize;
    (count <= r.0.len() / 40).then_some(())?;
    let notes = (0..count)
        .map(|_| {
            let (path, start, _) = (text(&mut r)?, r.u64()?, r.u64()?);
            let count = r.u32()?;
            let (start, end, lines) = lines_from(start, count, &mut r, text)?;
            let (body, changed) = (text(&mut r)?, flag(&mut r)?);
            Some(Note::new(At::File(FileAt { path, start, end, lines, changed }), body))
        })
        .collect::<Option<Vec<_>>>()?;
    r.end((notes, Vec::new()))
}

/// The notes and what was typed and left of a workspace's diff, as 0.29
/// and 0.30 kept them in `notes`.
fn old_diff(bytes: &[u8]) -> Option<(Vec<Note>, Vec<Note>)> {
    let mut r = Reader(bytes.get(4..)?);
    (r.u8()? == 1).then_some(())?;
    let some = |r: &mut Reader<'_>| {
        let count = r.u32()? as usize;
        (count <= r.0.len() / 32).then_some(())?;
        (0..count)
            .map(|_| {
                let (source, commit) = (r.u32()?, r.bytes()?.to_vec());
                (source <= 2).then_some(())?;
                let (path, staged) = (text(r)?, flag(r)?);
                let digest = r.bytes()?.try_into().ok()?;
                let (start, _, count) = (r.u64()?, r.u64()?, r.u32()?);
                let (start, end, lines) = lines_from(start, count, r, |r| Some((flag(r)?, text(r)?)))?;
                let (lost, title, within, quote, body) = (flag(r)?, text(r)?, text(r)?, text(r)?, text(r)?);
                Some(Note::new(At::Diff(DiffAt { source, commit, path, staged, digest, start, end, lines, lost, title, within, quote }), body))
            })
            .collect::<Option<Vec<_>>>()
    };
    let (notes, drafts) = (some(&mut r)?, some(&mut r)?);
    r.end((notes, drafts))
}

/// Once, as a window opens: in a store nobody came back to for ninety
/// days, the notes on files that are gone go. Notes on a file that is there
/// stay, and so do those of another computer and of a project whose folder
/// is not there (`kept::gone`).
pub fn tidy() {
    let Some(folder) = kept::place(KIND) else { return };
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let file = entry.path();
        if kept::left_partial(&entry) {
            let _ = std::fs::remove_file(&file);
            continue;
        }
        if kept::partial(&entry.file_name()) || !entry.metadata().is_ok_and(|meta| meta.is_file() && kept::old(&meta)) {
            continue;
        }
        // Another window may be at it: then it is no store nobody came back to.
        let Held::Had(_lock) = hold(&file, 1) else { continue };
        let Ok(Some(bytes)) = kept::read(&file) else { continue };
        let Kept::Notes { notes, drafts, whole: true } = decode(&bytes) else { continue };
        let Some(at) = at_of(&bytes) else { continue };
        let [computer, root] = &at;
        let mut book = Book { notes, drafts, ..Book::default() };
        let before = book.notes.len() + book.drafts.len();
        if root.starts_with(PLANS) {
            // What went with an answer is in its conversation.
            book.notes.retain(Note::open);
        } else if computer == "local" && !root.is_empty() {
            book.notes.retain(|note| !kept::gone(root, note.path()));
            book.drafts.retain(|note| !kept::gone(root, note.path()));
        }
        if book.notes.len() + book.drafts.len() != before {
            let _ = kept::put(&file, &encode(&book, &at));
        }
    }
}

/// The computer and folder a store's file says it is of.
fn at_of(bytes: &[u8]) -> Option<[String; 2]> {
    let mut r = Reader(bytes.get(5..)?);
    Some([r.str()?, r.str()?])
}

/// The notes that wait to be sent: not resolved, not sent yet.
pub fn waiting(place: &Path) -> Vec<Note> {
    with(place, |book| book.notes.iter().filter(|note| note.open()).cloned().collect())
}

/// The notes on lines of files a message for an agent holds, as they were
/// when Send was pressed: only these are marked sent once it is in.
#[derive(Clone, Debug)]
pub struct InMessage {
    pub place: PathBuf,
    pub notes: Vec<Note>,
}

impl InMessage {
    /// Those that wait at `place` now, if any do.
    pub fn waiting(place: PathBuf) -> Option<InMessage> {
        let notes = waiting(&place);
        (!notes.is_empty()).then_some(InMessage { place, notes })
    }
}

/// An agent has the notes of `message` in its field or at its prompt:
/// those of them still there as they were are marked sent now, and stay on
/// their lines. A note written or changed since Send was pressed waits.
/// How many: none leaves nothing to bring back but what was there before.
pub fn given(message: &InMessage) -> usize {
    let now = crate::core::seconds().max(1);
    with(&message.place, |book| {
        let mut taken = Vec::new();
        for note in &mut book.notes {
            if note.open() && message.notes.iter().any(|n| n.id == note.id && n.at == note.at && n.body == note.body) {
                note.sent = now;
                taken.push(note.id);
            }
        }
        if !taken.is_empty() {
            book.last_sent = taken;
            book.touch();
        }
        book.last_sent.len().min(message.notes.len())
    })
}

/// The notes the last message took wait to be sent again, as they were
/// (the Undo of "3 notes added to the message"): how many.
pub fn bring_back(place: &Path) -> usize {
    with(place, |book| {
        let ids = std::mem::take(&mut book.last_sent);
        let mut count = 0;
        for note in book.notes.iter_mut().filter(|note| ids.contains(&note.id)) {
            note.sent = 0;
            count += 1;
        }
        if count > 0 {
            book.touch();
        }
        count
    })
}

/// Resolves the note `id`, or takes that back: whether it was there.
pub fn resolve(place: &Path, id: u64, resolved: bool) -> bool {
    with(place, |book| {
        let Some(note) = book.notes.iter_mut().find(|note| note.id == id) else { return false };
        if note.resolved != resolved {
            note.resolved = resolved;
            book.touch();
        }
        true
    })
}

/// Deletes the note `id`; Undo brings it back where it was.
pub fn delete(place: &Path, id: u64) -> bool {
    with(place, |book| {
        let Some(at) = book.index(id) else { return false };
        book.deleted = Some((at, book.notes.remove(at)));
        book.touch();
        true
    })
}

/// Whether a note deleted can still be brought back.
pub fn can_undelete(place: &Path) -> bool {
    with(place, |book| book.deleted.is_some())
}

/// The note deleted last comes back as it was, where it was.
pub fn undelete(place: &Path) -> bool {
    with(place, |book| {
        let Some((at, note)) = book.deleted.take() else { return false };
        book.notes.insert(at.min(book.notes.len()), note);
        book.touch();
        true
    })
}

/// The words for an agent of `notes`, numbered, each with its lines as
/// they were.
pub fn bundle(notes: &[Note]) -> Result<String, &'static str> {
    let mut out = INTRO.to_owned();
    for (i, note) in notes.iter().enumerate() {
        out.push_str(&format!("\n{}. {}", i + 1, note.told()));
        if out.len() > crate::consult::QUESTION - 512 {
            return Err(TOO_LONG);
        }
    }
    Ok(out)
}

/// The words for an agent of what waits in several stores, numbered through,
/// those of each under the line that says where its files are; and what they
/// hold: where all is too much for one message, the last stores wait for the
/// next. None where no two go together.
pub fn bundle_by(mut stores: Vec<(String, InMessage)>) -> Option<(String, Vec<InMessage>)> {
    while stores.len() > 1 {
        let (mut out, mut number) = (INTRO.to_owned(), 0);
        for (over, message) in &stores {
            out.push_str(&format!("\n{over}\n"));
            for note in &message.notes {
                number += 1;
                out.push_str(&format!("\n{number}. {}", note.told()));
            }
        }
        if out.len() <= crate::consult::QUESTION - 512 {
            return Some((out, stores.into_iter().map(|(_, message)| message).collect()));
        }
        stores.pop();
    }
    None
}

/// What the answer to a plan takes along: its notes, those of `notes` that
/// wait, by their lines, and then `words`, what else is said with it.
/// Nothing where there is neither.
pub fn with_answer<'a>(notes: impl IntoIterator<Item = &'a Note>, words: &str) -> Result<String, &'static str> {
    let mut notes: Vec<&Note> = notes.into_iter().filter(|note| note.open()).collect();
    notes.sort_by_key(|note| note.span());
    let mut out = String::new();
    for (i, note) in notes.iter().enumerate() {
        if i == 0 {
            out.push_str(PLAN_INTRO);
        }
        out.push_str(&format!("\n\n{}. {}", i + 1, note.told()));
        if out.len() > crate::consult::QUESTION - 512 {
            return Err(TOO_LONG);
        }
    }
    let words = words.trim();
    if !out.is_empty() && !words.is_empty() {
        out.push_str("\n\n");
    }
    out.push_str(words);
    Ok(out)
}

/// The words of `notes` on a plan as they stand in a chat's field, for an
/// agent that asks about it no more: each with its lines, in their order.
pub fn as_words(notes: &[Note]) -> String {
    let mut notes: Vec<&Note> = notes.iter().collect();
    notes.sort_by_key(|note| note.span());
    notes.iter().map(|note| note.told()).collect::<Vec<_>>().join("\n\n")
}

/// Whether `words`, those of an answer to a plan, have `note` among them:
/// it went with that answer, whichever window or device gave it.
pub fn went_with(note: &Note, words: &str) -> bool {
    let told = format!(". {}", note.told());
    words.match_indices(&told).any(|(at, _)| matches!(&words[at + told.len()..], rest if rest.is_empty() || rest.starts_with("\n\n")))
}

/// Whether one more note, or `notes` as they would be, still go in one
/// message.
pub fn fits(notes: &[Note]) -> Result<(), &'static str> {
    let open: Vec<Note> = notes.iter().filter(|note| note.open()).cloned().collect();
    bundle(&open).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder of its own for what is kept, for this test's thread. It goes
    /// as the test ends, with the lock beside it.
    struct Own(PathBuf);

    fn own(name: &str) -> Own {
        let folder = std::env::temp_dir().join(format!("ms-line-notes-{name}-{}/kept", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        kept::TESTS.with(|t| *t.borrow_mut() = Some(folder.clone()));
        Own(folder)
    }

    impl std::ops::Deref for Own {
        type Target = Path;
        fn deref(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for Own {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(self.0.parent().unwrap());
        }
    }

    /// Lets go of the books under `at`, once what is new in them was written.
    fn forget(at: &Path) {
        as_after_a_restart(at);
    }

    /// The notes and drafts the disk has at `place`, once it has all.
    fn on_disk(place: &Path) -> (Vec<Note>, Vec<Note>) {
        kept::settle();
        let Kept::Notes { notes, drafts, .. } = decode(&std::fs::read(place).unwrap()) else { panic!("not written") };
        (notes, drafts)
    }

    /// Does to the store's file what another process does: under the store's
    /// lock, as the thread that writes here may be at it just now.
    fn as_another(place: &Path, does: impl FnOnce()) {
        let _lock = loop {
            if let Held::Had(lock) = hold(place, TRIES) {
                break lock;
            }
        };
        does();
    }

    /// For the tests that leave a change waiting: what is done at quit goes
    /// through every book of the process, those of a test beside it too.
    fn alone() -> std::sync::MutexGuard<'static, ()> {
        static WAITING: Mutex<()> = Mutex::new(());
        WAITING.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn file_note(start: usize, body: &str) -> Note {
        Note::new(At::File(FileAt { path: "src/a b.rs".into(), start, end: start + 1, lines: vec!["one".into(), "two ✓".into()], changed: false }), body.into())
    }

    /// A `file-notes` file as 0.30 writes it (version 2).
    fn old_files_file(notes: &[(usize, &str)]) -> Vec<u8> {
        let mut w = Writer::default();
        w.tag(2).str("local").str("/tmp/orbit").u32(notes.len() as u32);
        for (start, body) in notes {
            w.str("src/a b.rs").u64(*start as u64).u64(*start as u64 + 1).strs(&["one".into(), "two ✓".into()]).str(body).u32(0);
        }
        w.finish()
    }

    /// A `notes` file of a workspace's diff as 0.30 writes it.
    fn old_diff_file(notes: &[&str], drafts: &[&str]) -> Vec<u8> {
        let mut w = Writer::default();
        w.tag(1);
        for list in [notes, drafts] {
            w.u32(list.len() as u32);
            for body in list {
                w.u32(0).bytes(&[]).str("src/İş.rs").u32(0).bytes(&[7; 32]).u64(3).u64(3).u32(1).u32(1).str("new").u32(0);
                w.str("src/İş.rs#4").str("").str("> +new").str(body);
            }
        }
        w.finish()
    }

    fn plan_note(lines: &[&str], start: usize, body: &str) -> Note {
        let at = PlanAt { plan: "planned-1".into(), ask: "ask-1".into(), start, end: start + lines.len() - 1, lines: lines.iter().map(|&line| line.to_owned()).collect() };
        Note::new(At::Plan(at), body.into())
    }

    /// Every client says a plan's notes alike: the shared cases hold them to
    /// it.
    #[test]
    fn what_goes_with_the_answer_to_a_plan_is_as_the_shared_cases_have_it() {
        use crate::chat::js::J;
        let cases = J::parse(include_str!("../../tests/markdown/cases.json")).unwrap();
        assert!(cases.arr("notes").len() > 3);
        for case in cases.arr("notes") {
            let lines: Vec<&str> = case.str("md").unwrap().split('\n').map(|line| line.strip_suffix('\r').unwrap_or(line)).collect();
            let number = |note: &J, name: &str| note.num(name).unwrap() as usize - 1;
            let notes: Vec<Note> = case.arr("notes").iter().map(|note| plan_note(&lines[number(note, "from")..=number(note, "to")], number(note, "from"), note.str("text").unwrap())).collect();
            let said = with_answer(&notes, case.str("words").unwrap_or_default()).unwrap();
            assert_eq!(said, case.str("message").unwrap(), "{}", case.str("name").unwrap());
            assert!(notes.iter().all(|note| went_with(note, &said)));
        }
    }

    #[test]
    fn an_answer_takes_the_notes_that_wait_and_is_known_to_have_taken_them() {
        let (a, b) = (plan_note(&["- One"], 2, "Why?"), plan_note(&["- One"], 2, "Why? And when?"));
        let sent = Note { sent: 7, ..plan_note(&["- Two"], 3, "Went") };
        assert_eq!(with_answer([&a, &sent], " And this ").unwrap(), "My notes on your plan. The quoted lines are the plan's.\n\n1. Line 3\n> - One\nWhy?\n\nAnd this");
        // Nothing waits: only what else is said.
        assert_eq!((with_answer([&sent], "Go").unwrap(), with_answer([], " ").unwrap()), ("Go".to_owned(), String::new()));
        // One that only begins as another did not go with it.
        let said = with_answer([&b], "").unwrap();
        assert!(went_with(&b, &said) && !went_with(&a, &said) && !went_with(&b, "") && !went_with(&sent, &said));
        // As much as a diff's notes, with not one letter more.
        let room = crate::consult::QUESTION - 512 - with_answer([&plan_note(&["- One"], 2, "")], "").unwrap().len();
        assert!(with_answer([&plan_note(&["- One"], 2, &"a".repeat(room))], &"b".repeat(99_999)).is_ok());
        assert_eq!(with_answer([&plan_note(&["- One"], 2, &"a".repeat(room + 1))], ""), Err(TOO_LONG));
    }

    #[test]
    fn notes_on_a_plan_stand_in_a_field_by_their_lines_and_as_they_were_written() {
        let notes = [plan_note(&["- Two", "- Three"], 3, "Both?"), plan_note(&["- One"], 2, "Why?\n\nNow?")];
        assert_eq!(as_words(&notes), "Line 3\n> - One\nWhy?\n\nNow?\n\nLines 4–5\n> - Two\n> - Three\nBoth?");
        assert_eq!(as_words(&[]), "");
    }

    /// The notes sent with answers stay under their plans, where nobody
    /// resolves them: so many, the newest, and every one that waits.
    #[test]
    fn of_the_notes_sent_with_answers_the_oldest_go() {
        let at = |n: u64, sent: u64| Note { id: n, written: n, sent, ..plan_note(&["- One"], 2, "Why?") };
        let mut book = Book { notes: (1..=MOST as u64 + 3).map(|n| at(n, if n == 2 { 0 } else { 9 })).collect(), ..Book::default() };
        // Those on a file go as they are resolved, and not for having gone.
        book.notes.push(Note { sent: 9, ..file_note(1, "Here") });
        book.trim();
        assert_eq!(book.notes.len(), MOST + 2);
        assert_eq!(book.notes.iter().take(2).map(|note| note.id).collect::<Vec<_>>(), [2, 4]);
    }

    #[test]
    fn the_notes_on_a_plan_are_kept_beside_the_projects_and_read_again() {
        let folder = own("plans");
        let place = place_of_chat("studio", "c0ffee").unwrap();
        assert_ne!(place, super::place("studio", "c0ffee").unwrap());
        assert!(place_of_chat("studio", "").is_none());
        let note = plan_note(&["- One", "", "- Two ✓"], 2, "Both?\n\nBoth.");
        with(&place, |book| {
            book.notes = vec![note.clone()];
            book.drafts = vec![plan_note(&["- One"], 2, "Half")];
            book.touch();
        });
        let (notes, drafts) = on_disk(&place);
        assert_eq!((notes[0].id, &notes[0], drafts.len()), (note.id, &note, 1));
        forget(&folder);
    }

    #[test]
    fn both_old_stores_come_into_one_and_no_note_is_lost_or_doubled() {
        let folder = own("bring-in");
        let (computer, root) = ("local", "/tmp/orbit-bring-in");
        let old_files = kept::path(OLD_FILES, &[computer, root]).unwrap();
        let old_diff = kept::path(OLD_DIFF, &[computer, "orbit"]).unwrap();
        kept::put(&old_files, &old_files_file(&[(0, "Why one?"), (4, "And this ✓")])).unwrap();
        kept::put(&old_diff, &old_diff_file(&["Is this meant?"], &["Half typed"])).unwrap();
        let place = place_of_workspace(computer, root, "orbit").unwrap();
        let bodies = |book: &Book| book.notes.iter().map(|n| n.body.clone()).collect::<Vec<_>>();
        with(&place, |book| {
            assert_eq!(bodies(book), ["Why one?", "And this ✓", "Is this meant?"]);
            assert_eq!(book.drafts.len(), 1);
            assert!(book.notes.iter().all(Note::open));
        });
        // The new store is on the disk with all of them, and only then are
        // the old files gone.
        let Kept::Notes { notes, drafts, .. } = decode(&std::fs::read(&place).unwrap()) else { panic!("not written") };
        assert_eq!((notes.len(), drafts.len()), (3, 1));
        assert!(!old_files.exists() && !old_diff.exists());
        // An older Moonship that writes its old file again meanwhile: the
        // same notes are not taken twice, a new one is.
        kept::put(&old_files, &old_files_file(&[(0, "Why one?"), (9, "Written in 0.30")])).unwrap();
        LOOKED.lock().unwrap().clear();
        bring_in(&place, &old_files, Old::Files);
        with(&place, |book| assert_eq!(bodies(book), ["Why one?", "And this ✓", "Is this meant?", "Written in 0.30"]));
        // An old file that cannot be read stays as it was.
        kept::put(&old_diff, b"not notes").unwrap();
        LOOKED.lock().unwrap().clear();
        bring_in(&place, &old_diff, Old::Diff);
        assert_eq!(std::fs::read(&old_diff).unwrap(), b"not notes");
        forget(&folder);
    }

    #[test]
    fn of_a_store_cut_short_what_is_whole_is_read_and_one_of_a_newer_moonship_is_never_written_over() {
        let folder = own("kept");
        let mut book = Book { notes: vec![file_note(0, "Why?"), file_note(3, "Sent")], ..Book::default() };
        book.notes[1].sent = 1_766_000_000;
        book.notes.push(Note { resolved: true, ..file_note(6, "Done") });
        let at = ["local".to_owned(), "/tmp/orbit".to_owned()];
        let bytes = encode(&book, &at);
        let Kept::Notes { notes, .. } = decode(&bytes) else { panic!() };
        assert_eq!(notes, book.notes);
        let mut before = 0;
        for end in 0..bytes.len() {
            let Kept::Notes { notes, drafts, whole: false } = decode(&bytes[..end]) else { panic!("{end}") };
            assert!(notes.len() >= before && notes == book.notes[..notes.len()] && drafts.is_empty(), "{end}");
            before = notes.len();
        }
        assert_eq!(before, 3);
        let mut newer = bytes.clone();
        newer[4] = VERSION + 1;
        assert_eq!(decode(&newer), Kept::Newer);
        // What is no note is put aside, and a new one is written.
        for (name, bytes, goes) in [("newer", newer, false), ("none", b"not notes".to_vec(), true), ("cut", bytes[..bytes.len() - 9].to_vec(), true)] {
            let file = folder.join(name);
            std::fs::write(&file, &bytes).unwrap();
            let lacks = with(&file, |book| {
                book.notes.push(file_note(7, "Over it?"));
                book.touch();
                book.lacks_some()
            });
            kept::settle();
            let aside = std::fs::read(folder.join(format!("{name}.aside-1"))).ok();
            assert_eq!((lacks, aside), (goes, goes.then(|| bytes.clone())), "{name}");
            if !goes {
                assert_eq!(std::fs::read(&file).unwrap(), bytes, "{name}");
                continue;
            }
            // It is said for as long as this window is there, and the next has
            // no more to say.
            assert!(with(&file, |book| book.lacks_some()));
            forget(&file);
            let bodies = with(&file, |book| (!book.lacks_some()).then(|| book.notes.iter().map(|note| note.body.clone()).collect::<Vec<_>>()).unwrap());
            assert_eq!(bodies, if name == "cut" { &["Why?", "Sent", "Over it?"][..] } else { &["Over it?"] });
            assert!(!folder.join(format!("{name}.aside-2")).exists());
        }
        forget(&folder);
    }

    /// 0.61 took a note on a diff on as many lines as were chosen, and read no
    /// store in which one is on more than 400: with it every note of the
    /// project was gone.
    #[test]
    fn a_note_is_read_however_many_lines_it_is_on_and_whatever_else_is_odd_in_it() {
        let lines = |count: usize| (0..count).map(|n| (n % 2 == 0, format!("row({n})"))).collect::<Vec<_>>();
        let diff = |lines: Vec<(bool, String)>| DiffAt { digest: [7; 32], path: "src/table.rs".into(), start: 3, end: 2 + lines.len(), lines, title: "src/table.rs#4".into(), quote: "> +row(0)".into(), ..DiffAt::default() };
        let long = Note::new(At::Diff(diff(lines(450))), "Should this be made by a program?".into());
        let draft = Note::new(At::File(FileAt { path: "src/table.rs".into(), start: 0, end: 899, lines: vec![String::new(); 900], changed: false }), "Half".into());
        // A file can have any name that the system takes.
        let named = Note::new(At::File(FileAt { path: "src/\u{202e}a\tb.rs".into(), start: 4, end: 4, lines: vec!["one".into()], changed: false }), "Odd".into());
        let book = Book { notes: vec![file_note(0, "Of weeks ago"), long, named, file_note(9, "Behind it")], drafts: vec![draft], ..Book::default() };
        let bytes = encode(&book, &["local".into(), "/tmp/orbit".into()]);
        assert_eq!(decode(&bytes), Kept::Notes { notes: book.notes.clone(), drafts: book.drafts.clone(), whole: true });
        // One that no Moonship writes costs no other, nor itself.
        let odd = Book { notes: vec![Note { at: At::Diff(DiffAt { source: 9, end: usize::MAX, lines: vec![], ..diff(vec![(true, "new".into())]) }), id: 0, ..file_note(0, "Odd") }, file_note(9, "Behind it")], ..Book::default() };
        let Kept::Notes { notes, whole: true, .. } = decode(&encode(&odd, &Default::default())) else { panic!() };
        assert!(notes[0].id != 0 && notes[0].span() == (3, 3) && notes[1] == odd.notes[1], "{notes:?}");
        // A byte that is no text costs itself.
        let mut bytes = bytes;
        let at = bytes.windows(12).position(|bytes| bytes == b"Of weeks ago").unwrap();
        bytes[at] = 0xff;
        let Kept::Notes { notes, whole: true, .. } = decode(&bytes) else { panic!() };
        assert_eq!((notes[0].body.as_str(), notes.len()), ("\u{fffd}f weeks ago", 4));
    }

    /// As many as it keeps, or as much as its file holds: said before a note
    /// is taken that would stay in no file.
    #[test]
    fn a_project_is_full_before_its_file_would_be_larger_than_is_read() {
        let mut book = Book { notes: vec![file_note(0, "One")], ..Book::default() };
        assert!(!book.full());
        book.notes = (0..MOST).map(|n| file_note(n, "One")).collect();
        assert!(book.full());
        book.notes[0].resolved = true;
        assert!(!book.full());
        let long = "x".repeat(15 << 10);
        let mut all = Book::default();
        while !all.full() {
            all.notes.push(Note { sent: 1, resolved: all.notes.len() % 2 == 0, ..Note::new(At::Diff(DiffAt { quote: long.clone(), lines: vec![(true, long.clone())], ..DiffAt::default() }), "Why?".into()) });
        }
        assert!(all.unresolved() < MOST && encode(&all, &Default::default()).len() < kept::MOST as usize);
    }

    /// Notes written on the files of a repository while those went by the
    /// folder around it are at that repository, each once, with what was
    /// typed for one and left; those on other files stay where they are.
    #[test]
    fn notes_on_a_repository_that_were_kept_with_the_folder_around_it_go_to_it() {
        let folder = own("part");
        let (around, place) = (folder.join("around"), folder.join("web"));
        let on = |path: &str, body: &str| {
            let mut note = file_note(3, body);
            let At::File(at) = &mut note.at else { unreachable!() };
            at.path = path.into();
            note
        };
        with(&around, |book| {
            book.notes = vec![on("web/src/a.rs", "Of web"), on("website/a.rs", "Of another"), on("notes.md", "Of the folder")];
            book.drafts = vec![on("web/README.md", "Left")];
            book.touch();
        });
        with(&place, |book| {
            book.notes.push(on("src/b.rs", "There already"));
            book.touch();
        });
        for _ in 0..2 {
            part(&around, "web", &place);
        }
        let says = |notes: &[Note]| notes.iter().map(|note| match &note.at { At::File(at) => format!("{} {}", at.path, note.body), _ => unreachable!() }).collect::<Vec<_>>();
        // What is on the disk, as the next window reads it.
        forget(&folder);
        assert_eq!(look(&place, |book| (says(&book.notes), says(&book.drafts))), (vec!["src/b.rs There already".to_owned(), "src/a.rs Of web".into()], vec!["README.md Left".to_owned()]));
        assert_eq!(look(&around, |book| (says(&book.notes), says(&book.drafts))), (vec!["website/a.rs Of another".to_owned(), "notes.md Of the folder".into()], Vec::new()));
        forget(&folder);
    }

    #[test]
    fn a_change_is_made_to_what_another_process_wrote_since_and_ids_stay_the_same() {
        let folder = own("other-process");
        let place = folder.join("store");
        let first = with(&place, |book| {
            book.notes.push(file_note(0, "Mine"));
            book.touch();
            book.notes[0].id
        });
        // Another process adds one, on the disk, under the lock.
        kept::settle();
        let theirs = Book { notes: vec![Note { id: first, ..file_note(0, "Mine") }, file_note(4, "Theirs")], ..Book::default() };
        std::thread::sleep(std::time::Duration::from_millis(20));
        kept::put(&place, &encode(&theirs, &["local".into(), "/tmp/orbit".into()])).unwrap();
        with(&place, |book| {
            book.notes.push(file_note(8, "Mine too"));
            book.touch();
        });
        let (notes, _) = on_disk(&place);
        assert_eq!(notes.iter().map(|n| n.body.as_str()).collect::<Vec<_>>(), ["Mine", "Theirs", "Mine too"]);
        // Each process knows a note by the same id.
        assert_eq!(notes[0].id, first);
        forget(&folder);
    }

    #[test]
    fn a_change_while_another_process_holds_the_lock_returns_at_once_and_is_saved_once_it_is_let_go() {
        use std::io::BufRead;
        let _alone = alone();
        let folder = own("held");
        let place = folder.join("store");
        let lock = folder.with_extension("lock");
        // Another process takes the stores' lock and keeps it until told.
        let mut other = std::process::Command::new("perl")
            .args(["-e", r#"use Fcntl ":flock"; open(F, ">>", $ARGV[0]) or die; flock(F, LOCK_EX) or die; $| = 1; print "held\n"; <STDIN>;"#])
            .arg(&lock)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let mut said = String::new();
        std::io::BufReader::new(other.stdout.take().unwrap()).read_line(&mut said).unwrap();
        assert_eq!(said, "held\n");
        with(&place, |book| {
            book.notes.push(file_note(0, "Typed while it was held"));
            book.touch();
        });
        // A busy computer holds a go up, and not each.
        assert!(crate::patience::at_once(std::time::Duration::from_millis(500), || with(&place, |_| ())), "it waits for the lock");
        // Kept with this process, not on the disk yet, and not lost.
        assert!(!place.exists());
        assert!(waiting_to_save());
        assert_eq!(waiting(&place).iter().map(|n| n.body.as_str()).collect::<Vec<_>>(), ["Typed while it was held"]);
        // Let go during the quit retries, without another window event.
        let release = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(45));
            drop(other.stdin.take());
            let _ = other.wait();
        });
        flush_waiting();
        release.join().unwrap();
        let Kept::Notes { notes, .. } = decode(&std::fs::read(&place).unwrap()) else { panic!("not written") };
        assert_eq!(notes.iter().map(|n| n.body.as_str()).collect::<Vec<_>>(), ["Typed while it was held"]);
        forget(&folder);
    }

    /// The window calls this with every letter of a note, and stands still
    /// for as long as that takes.
    #[test]
    fn a_note_is_typed_on_while_the_disk_takes_nothing_and_its_newest_words_are_written() {
        let _alone = alone();
        let folder = own("still");
        let place = folder.join("store");
        let says = |notes: &[Note]| notes.iter().map(|n| (n.id, n.body.clone())).collect::<Vec<_>>();
        let id = with(&place, |book| {
            book.drafts.push(file_note(0, "W"));
            book.touch();
            book.drafts[0].id
        });
        let kept = |words: &str| vec![(id, words.to_owned())];
        assert_eq!(says(&on_disk(&place).1), kept("W"));
        let types = |words: &str| {
            with(&place, |book| {
                book.drafts[0].body = words.into();
                book.touch();
            });
        };
        let disk = kept::stands::still(&folder);
        types("Wh");
        let until = crate::patience::patience();
        while !books().iter().any(|(p, book)| *p == place && book.going.is_some()) {
            assert!(Instant::now() < until, "nobody writes it");
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        // More is typed while that is on its way.
        types("Why");
        types("Why?");
        assert_eq!(look(&place, |book| says(&book.drafts)), kept("Why?"));
        assert!(waiting_to_save());
        drop(disk);
        assert_eq!(says(&on_disk(&place).1), kept("Why?"));
        // The file is this process's own, and nothing in it another's.
        assert_eq!(with(&place, |book| (says(&book.drafts), book.waits())), (kept("Why?"), false));
        forget(&folder);
    }

    /// A program that goes on after a quit was begun: what was left beside
    /// the file then is no older word that comes back.
    #[test]
    fn a_note_more_costs_none_that_is_there_wherever_its_writing_ends() {
        one_more(0, &["First", "Last"]);
    }

    #[test]
    fn a_damaged_file_is_put_aside_and_no_note_goes_wherever_that_ends() {
        one_more(9, &["First"]);
    }

    /// A note more in a file from whose end `cut` bytes are gone, and in which
    /// these are `whole`.
    fn one_more(cut: usize, whole: &[&str]) {
        let at = || place("local", "/tmp/orbit").unwrap();
        crate::alone::at_every_step(
            |dir| {
                kept::as_in(&dir.join("state"), || {
                    let (place, book) = (at(), Book { notes: vec![file_note(3, "First"), file_note(9, "Last")], ..Book::default() });
                    let bytes = encode(&book, &place_of(&place));
                    kept::put(&place, &bytes[..bytes.len() - cut]).unwrap();
                });
            },
            |_| {
                with(&at(), |book| book.notes.push(file_note(20, "Another")));
                kept::settle();
                flush_waiting();
            },
            |_, how| {
                let now = with(&at(), |book| book.notes.iter().map(|note| note.body.clone()).collect::<Vec<_>>());
                assert!(now == [whole, &["Another"]].concat() || how.ends_with("end") && now == whole, "{how}: {now:?}");
                // And what nobody could read is there for who can.
                let mut all = std::fs::read_dir(at().parent().unwrap()).unwrap().map(|entry| std::fs::read(entry.unwrap().path()).unwrap_or_default());
                assert!(all.any(|bytes| bytes.windows(4).any(|word| word == b"Last")), "{how}");
            },
        );
    }

    /// A disk may take nothing more for hours, and is asked three times a
    /// second.
    #[test]
    fn a_damaged_file_has_one_other_name_however_often_the_disk_refuses_the_next() {
        let folder = own("one-aside");
        let place = folder.join("store");
        let book = Book { notes: vec![file_note(3, "First"), file_note(9, "Last")], ..Book::default() };
        let whole = encode(&book, &["local".to_owned(), "/tmp/orbit".to_owned()]);
        let cut = &whole[..whole.len() - 9];
        std::fs::write(&place, cut).unwrap();
        // Nothing can be begun under the name that each new one has first.
        let partial = place.with_extension(std::process::id().to_string());
        std::fs::create_dir(&partial).unwrap();
        with(&place, |book| book.notes.push(file_note(20, "Another")));
        std::thread::sleep(std::time::Duration::from_millis(1500));
        let asides = || std::fs::read_dir(&*folder).unwrap().flatten().filter(|file| file.file_name().to_string_lossy().contains(".aside-")).count();
        assert_eq!((asides(), std::fs::read(&place).unwrap() == cut), (1, true));
        std::fs::remove_dir(&partial).unwrap();
        assert_eq!(on_disk(&place).0.iter().map(|note| note.body.as_str()).collect::<Vec<_>>(), ["First", "Another"]);
        assert_eq!((asides(), std::fs::read(folder.join("store.aside-1")).unwrap() == cut), (1, true));
        forget(&folder);
    }

    #[test]
    fn what_was_left_beside_the_file_goes_once_the_file_has_it() {
        let _alone = alone();
        let folder = own("left-beside");
        let place = folder.join("store");
        let left = || std::fs::read_dir(place.with_extension("pending")).map_or(0, |all| all.count());
        with(&place, |_| ());
        let id = {
            let lock = hold(&place, 1);
            assert!(matches!(lock, Held::Had(_)));
            let id = with(&place, |book| {
                book.notes.push(file_note(1, "Taken out again"));
                book.touch();
                book.notes[0].id
            });
            flush_waiting();
            id
        };
        assert_eq!(left(), 1);
        with(&place, |book| {
            book.notes.retain(|note| note.id != id);
            book.touch();
        });
        forget(&folder);
        assert_eq!((left(), look(&place, |book| book.notes.len())), (0, 0));
        forget(&folder);
    }

    #[test]
    fn what_the_disk_did_not_take_is_one_change_with_what_came_since() {
        let folder = own("not-taken");
        let place = folder.join("store");
        let original = file_note(1, "before");
        let mut book = Book { notes: vec![original.clone()], ..Book::default() };
        let types = |book: &mut Book, words: &str| book.change(|book| book.notes[0].body = words.into());
        types(&mut book, "first");
        assert!(book.goes(&place).is_some() && !book.waits());
        types(&mut book, "second");
        book.went(&place, false);
        assert!(book.waits() && book.going.is_none());
        // Made again on what the store has still, it is the same note.
        book.notes = vec![original];
        book.replay();
        assert_eq!(book.notes.iter().map(|n| n.body.as_str()).collect::<Vec<_>>(), ["second"]);
        assert!(book.drafts.is_empty());
    }

    #[test]
    fn journalled_sent_status_must_not_replace_a_later_edit() {
        const CHILD: &str = "MOONSHIP_TEST_SENT_STORE";
        if let Some(name) = std::env::var_os(CHILD) {
            let place = PathBuf::from(name);
            let sent = InMessage::waiting(place.clone()).unwrap();
            assert_eq!(sent.notes[0].body, "first version");
            assert_eq!(given(&sent), 1);
            flush_waiting();
            assert!(waiting_to_save());
            assert_eq!(std::fs::read_dir(place.with_extension("pending")).unwrap().count(), 1);
            return;
        }

        // One process has the project open before the journal exists.
        let folder = own("pending-sent");
        let place = folder.join("store");
        let id = with(&place, |book| {
            book.notes.push(file_note(1, "first version"));
            book.touch();
            book.notes[0].id
        });
        kept::settle();
        // The lock covers every project. A second process marks the original
        // sent and quits while the lock is busy, leaving a journal.
        // A program that another test begins just now has it too until it runs.
        let lock = crate::patience::found(|| Some(hold(&folder.join("unrelated-project"), 1)).filter(|lock| matches!(lock, Held::Had(_))));
        assert!(lock.is_some());
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "app::line_notes::tests::journalled_sent_status_must_not_replace_a_later_edit"])
            .env(CHILD, &place).status().unwrap();
        assert!(status.success());
        drop(lock);

        // After the second process is gone, the first edits and saves the note.
        // Same fields as Files::save_note. Verify the durable bytes before restart.
        with(&place, |book| {
            let n = book.notes.iter_mut().find(|n| n.id == id).unwrap();
            n.body = "later edit still unsent".into();
            n.sent = 0;
            book.touch();
        });
        kept::settle();
        let before = load(&place);
        assert_eq!((before.notes[0].body.as_str(), before.notes[0].sent), ("later edit still unsent", 0));
        assert_eq!(std::fs::read_dir(place.with_extension("pending")).unwrap().count(), 1);
        forget(&place);
        // Reopen for reading. No new edit was requested.
        with(&place, |_| ());
        kept::settle();
        let after = load(&place);
        assert!(after.drafts.is_empty());
        assert_eq!(std::fs::read_dir(place.with_extension("pending")).unwrap().count(), 0);
        assert_eq!((after.notes[0].body.as_str(), after.notes[0].sent), ("later edit still unsent", 0));
        forget(&place);
    }

    #[test]
    fn pending_changes_belong_to_the_revision_that_was_read() {
        let original = file_note(1, "original");
        let changed = Note { body: "later".into(), ..original.clone() };
        let moved = Note { at: file_note(3, "original").at, ..original.clone() };
        let sent = Note { sent: 7, ..original.clone() };
        for pending in [vec![sent.clone()], vec![Note { resolved: true, ..original.clone() }], vec![]] {
            let mut book = Book { notes: pending, ..Book::default() };
            book.note_changes(std::slice::from_ref(&original), &[]);
            for later in [&changed, &moved] {
                book.notes = vec![later.clone()];
                book.replay();
                assert_eq!(book.notes, std::slice::from_ref(later));
                assert!(book.drafts.is_empty());
            }
            book.notes = vec![original.clone()];
            let expected = book.pending[0].note.clone();
            book.replay();
            assert_eq!(book.notes, expected.into_iter().collect::<Vec<_>>());
        }
        let mut book = Book { notes: vec![Note { body: "my edit".into(), ..original.clone() }], ..Book::default() };
        book.note_changes(&[original], &[]);
        let edited = book.notes.clone();
        book.notes[0].sent = 8;
        book.note_changes(&edited, &[]);
        book.notes = vec![changed.clone()];
        book.replay();
        book.replay();
        assert_eq!(book.notes, [changed]);
        assert_eq!(book.drafts.len(), 1);
        assert_eq!(book.drafts[0].body, "my edit");
    }

    #[test]
    fn care_recover_both_edits_of_a_deleted_note() {
        let folder = own("two-edits");
        let place = folder.join("store");
        let original = file_note(1, "before");
        for body in ["first edit", "second edit"] {
            let mut book = Book { notes: vec![original.clone()], ..Book::default() };
            book.notes[0].body = body.into();
            book.note_changes(std::slice::from_ref(&original), &[]);
            book.journal(&place).unwrap();
        }
        with(&place, |_| ());
        let (notes, drafts) = on_disk(&place);
        assert!(notes.is_empty());
        for text in ["first edit", "second edit"] { assert!(drafts.iter().any(|d| d.body == text)); }
        assert_ne!(drafts[0].id, drafts[1].id);
        forget(&place);
    }

    #[test]
    fn a_waiting_edit_survives_quit_and_incompatible_stores_without_undoing_a_deletion() {
        let _alone = alone();
        let folder = own("waiting-edit");
        let place = folder.join("store");
        let original = file_note(1, "before");
        let mut book = Book { notes: vec![original.clone()], ..Book::default() };
        book.notes[0].body = "edited".into();
        book.note_changes(&[original], &[]);
        let before = book.notes.clone();
        book.notes[0].body = "last edit".into();
        book.notes.push(file_note(3, "new note"));
        book.note_changes(&before, &[]);
        books().push((place.clone(), book));
        // Neither a store of a later version is written over, nor one that
        // cannot be read: here a folder stands in its place.
        let newer = vec![1, 0, 0, 0, VERSION + 1];
        for stands in [Some(&newer), None] {
            as_another(&place, || match stands {
                Some(bytes) => kept::put(&place, bytes).unwrap(),
                None => std::fs::remove_file(&place).and_then(|()| std::fs::create_dir(&place)).unwrap(),
            });
            with(&place, |b| {
                assert_eq!((b.newer, b.unreadable), (stands.is_some(), stands.is_none()));
                assert_eq!(b.pending.len(), 2);
            });
            assert_eq!(std::fs::read(&place).ok().as_ref(), stands);
        }
        as_another(&place, || {
            std::fs::remove_dir(&place).unwrap();
            kept::put(&place, &newer).unwrap();
        });
        flush_waiting();
        forget(&place);
        kept::put(&place, &[]).unwrap();
        with(&place, |_| ());
        let (notes, drafts) = on_disk(&place);
        assert_eq!(notes.iter().map(|n| n.body.as_str()).collect::<Vec<_>>(), ["new note"]);
        assert_eq!(drafts.iter().map(|n| n.body.as_str()).collect::<Vec<_>>(), ["last edit"]);
        assert_eq!(std::fs::read_dir(place.with_extension("pending")).unwrap().count(), 0);
        forget(&folder);
    }

    /// Each repository of a workspace has a store of its own. They are counted
    /// together and go in one message, and each marks what it gave; those
    /// that do not fit in it wait for the next.
    #[test]
    fn the_notes_of_two_repositories_go_in_one_message_and_are_marked_each_in_its_store() {
        let at = own("two-stores");
        let [web, server] = ["web", "server"].map(|name| place("local", &format!("/home/dev/{name}")).unwrap());
        let write = |place: &Path, notes: Vec<Note>| {
            with(place, |book| {
                book.notes = notes;
                book.touch();
            });
        };
        write(&web, vec![file_note(3, "Say it in web")]);
        write(&server, vec![Note { resolved: true, ..file_note(0, "Done") }, file_note(8, "Say it in server")]);
        let shown = |book: &[&Path]| {
            let shown = head::Shown::of(book.iter().copied());
            (shown.unresolved, shown.waiting, shown.resolved)
        };
        assert_eq!([shown(&[&web]), shown(&[&web, &server])], [(1, 1, 0), (2, 2, 1)]);
        let waits = || [&web, &server].map(|place| (format!("In {}:", whose(place)), InMessage::waiting(place.clone()).unwrap())).to_vec();
        let (words, messages) = bundle_by(waits()).unwrap();
        let of = |number: usize, lines: &str, body: &str| format!("{number}. src/a b.rs#{lines}\n> one\n> two ✓\n{body}\n");
        assert_eq!(words, format!("{INTRO}\nIn /home/dev/web:\n\n{}\nIn /home/dev/server:\n\n{}", of(1, "4–#5", "Say it in web"), of(2, "9–#10", "Say it in server")));
        assert_eq!(bundle(&messages[0].notes).unwrap(), format!("{INTRO}\n{}", of(1, "4–#5", "Say it in web")));
        assert_eq!((given(&messages[1]), shown(&[&web]), shown(&[&server])), (1, (1, 1, 0), (1, 0, 1)));
        assert_eq!((bring_back(&server), shown(&[&web, &server])), (1, (2, 2, 1)));

        // Another process wrote in one of them: it is read again.
        forget(&at);
        let now = kept::read(&web).unwrap().unwrap();
        write(&web, Vec::new());
        kept::settle();
        assert_eq!(shown(&[&web, &server]), (1, 1, 1));
        std::thread::sleep(std::time::Duration::from_millis(20));
        kept::put(&web, &now).unwrap();
        assert_eq!(shown(&[&web, &server]), (2, 2, 1));

        // Half of what one message takes, in each of three.
        let long = "x".repeat(crate::consult::QUESTION / 2 - 1024);
        write(&web, vec![file_note(3, &long)]);
        write(&server, vec![file_note(8, &long)]);
        let docs = place("local", "/home/dev/docs").unwrap();
        write(&docs, vec![file_note(8, &long)]);
        let three = || waits().into_iter().chain([("In docs:".into(), InMessage::waiting(docs.clone()).unwrap())]).collect::<Vec<_>>();
        let (words, messages) = bundle_by(three()).unwrap();
        assert_eq!((messages.len(), words.contains("In docs:")), (2, false));
        assert!(bundle_by(three().split_off(2)).is_none());
        forget(&at);
    }

    #[test]
    fn a_message_marks_only_its_notes_sent_and_undo_makes_them_wait_again() {
        let folder = own("sent");
        let place = folder.join("store");
        with(&place, |book| {
            book.notes = vec![file_note(0, "One"), file_note(3, "Two")];
            book.touch();
        });
        let message = InMessage::waiting(place.clone()).unwrap();
        // Written after Send was pressed: it waits for the next message.
        with(&place, |book| {
            book.notes.push(file_note(6, "Three"));
            book.notes[1].body = "Two, changed".into();
            book.touch();
        });
        assert_eq!(given(&message), 1);
        let open = |place: &Path| waiting(place).into_iter().map(|n| n.body).collect::<Vec<_>>();
        assert_eq!(open(&place), ["Two, changed", "Three"]);
        assert_eq!(bring_back(&place), 1);
        assert_eq!(open(&place), ["One", "Two, changed", "Three"]);
        forget(&folder);
    }
}
