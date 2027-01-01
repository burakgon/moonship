//! What is typed in a file and not saved outlives the window: kept beside
//! the restore file, for this user alone, until it is saved or let go. The
//! next time the file opens it is there again, an Undo away from the file
//! as it is on disk; over a file changed or replaced since, with the bar
//! that says so, for the person to choose.
//!
//! Each view keeps what it typed in a file of its own, named by the run of
//! the App and the tab that wrote it, so that no view ever writes over what
//! another kept. A view takes in only what no living view holds: what a run
//! that ended kept, however it ended, or a closed tab of this run.
//!
//! The file in front is also looked at on its computer every two seconds:
//! when it changed there, it is read again, quietly when nothing was typed
//! in it, with the bar when something was.
use super::{Files, Job};
use crate::app::kept;
use crate::review::files::{self, Act, Answer, Key};
use desktop::window::View;
use std::{
    fs::{self, DirBuilder, File, OpenOptions},
    hash::{Hash, Hasher},
    io,
    os::unix::fs::{DirBuilderExt, OpenOptionsExt},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, Weak, mpsc},
    time::{Duration, Instant},
};

const KIND: &str = "unsaved";
const VERSION: u8 = 4;
/// The folder, among the files' own, that names the runs keeping edits.
const RUNS: &str = "runs";

/// A run of the App, by the name it chose.
type Run = [u8; 16];
/// Who wrote kept edits: a run of the App, and its tab.
type Owner = (Run, u64);

/// This run of the App, by the folder it keeps edits in. A run is named at
/// random and told to be going by a lock it holds on a file of its name:
/// the system lets the lock go however a run ends, and none is held after
/// the computer restarted, so that the number of a process used again by
/// another never passes for a run still going.
static RUNNING: Mutex<Vec<(PathBuf, Run, File)>> = Mutex::new(Vec::new());

fn hex(run: &Run) -> String {
    run.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn this_run(folder: &Path) -> Option<Run> {
    let mut running = RUNNING.lock().ok()?;
    if let Some((_, run, _)) = running.iter().find(|(f, ..)| f == folder) {
        return Some(*run);
    }
    let mut run = [0; 16];
    crate::sys::random(&mut run).ok()?;
    let runs = folder.join(RUNS);
    DirBuilder::new().recursive(true).mode(0o700).create(&runs).ok()?;
    // Locked before it has its name, so that it is never seen unlocked.
    let partial = runs.join(format!(".{}", hex(&run)));
    let file = OpenOptions::new().read(true).write(true).create_new(true).mode(0o600).open(&partial).ok()?;
    let named = crate::sys::try_lock(&file).ok().filter(|&locked| locked).and_then(|_| fs::rename(&partial, runs.join(hex(&run))).ok());
    if named.is_none() {
        let _ = fs::remove_file(&partial);
        return None;
    }
    running.push((folder.to_owned(), run, file));
    Some(run)
}

/// Whether another run of the App still goes. Where that cannot be told it
/// is taken as going, and what it kept is left as it is.
fn going(folder: &Path, run: &Run) -> bool {
    let at = folder.join(RUNS).join(hex(run));
    let file = match File::open(&at) {
        // Nor can one go where there is no folder of them.
        Err(e) if matches!(e.kind(), io::ErrorKind::NotFound | io::ErrorKind::NotADirectory) => return false,
        Err(_) => return true,
        Ok(file) => file,
    };
    match crate::sys::try_lock(&file) {
        Ok(true) => {
            let _ = fs::remove_file(&at);
            false
        }
        _ => true,
    }
}

/// The kept files the views of this process hold edits in, and whether
/// each view is still there.
static HELD: Mutex<Vec<(PathBuf, Weak<()>)>> = Mutex::new(Vec::new());

fn hold(file: &Path, holder: &Arc<()>, on: bool) {
    let Ok(mut held) = HELD.lock() else { return };
    held.retain(|(f, h)| h.strong_count() > 0 && !(f == file && h.ptr_eq(&Arc::downgrade(holder))));
    if on {
        held.push((file.to_owned(), Arc::downgrade(holder)));
    }
}

/// Whether another view of this process holds unsaved edits in `file`.
fn held_elsewhere(file: &Path, holder: &Arc<()>) -> bool {
    HELD.lock().is_ok_and(|held| held.iter().any(|(f, h)| f == file && h.strong_count() > 0 && !h.ptr_eq(&Arc::downgrade(holder))))
}

/// Said as long as what is typed cannot be written down.
pub(super) const UNKEPT: &str = "These edits can’t be kept in case Moonship quits. Save them to keep them.";

/// The most often what is typed is written down.
const EVERY: Duration = Duration::from_secs(1);
/// How often the file in front is looked at on its computer.
const WATCH: Duration = Duration::from_secs(2);
/// A look not answered by then is given up, and the next one waits longer.
const GIVE_UP: Duration = Duration::from_secs(12);
/// The longest wait between looks that were not answered.
const LONGEST: Duration = Duration::from_secs(60);

/// What was last kept of a file's edits.
pub(super) struct Kept {
    hash: u64,
    at: Instant,
    /// What the edits were typed over, as kept, and when that file was
    /// made, by its computer's clock (0: not told).
    revision: Key,
    created: u64,
    /// Where they were kept by a view that is gone: taken away once this
    /// view keeps them.
    from: Option<PathBuf>,
}

impl Kept {
    /// Where a gone view kept them they stay until they are in `file`.
    fn leaves(&self, file: &Path) {
        if let Some(from) = self.from.as_ref().filter(|from| *from != file) {
            kept::later(from, Vec::new(), Some(file));
        }
    }
}

/// A look at the file on its computer, under way or done.
#[derive(Default)]
pub(super) struct Watch {
    reply: Option<mpsc::Receiver<files::Result<Answer>>>,
    at: Option<Instant>,
    /// Looks in a row that could not look: given up, or refused.
    pub missed: u32,
    /// The file's path and how it was on disk at the last look.
    stamp: Option<(String, Key)>,
    /// When the window is woken for the next look, and which one.
    alarm: Option<(View, Instant)>,
}

impl Watch {
    /// Has the window woken once for a look at `at`, however often it asks
    /// for that. Each time it was woken before set another such moment, and
    /// every one of those set the next: they never ended while the file
    /// stayed in front, and there were more with each round.
    fn wake_at(&mut self, view: View, at: Instant) {
        if self.alarm.replace((view, at)) != Some((view, at)) {
            view.waker().wake_after(at.saturating_duration_since(Instant::now()) + Duration::from_millis(20));
        }
    }
}

fn hash(revision: &Key, text: &str) -> u64 {
    let mut hasher = std::hash::DefaultHasher::new();
    revision.hash(&mut hasher);
    text.hash(&mut hasher);
    // Never 0, which is no edits.
    hasher.finish() | 1
}

/// Edits as they are kept.
#[derive(Debug, PartialEq, Eq)]
struct Edits {
    owner: Owner,
    created: u64,
    revision: Key,
    /// The computer, the project's folder and the file's path in it.
    at: [String; 3],
    text: String,
}

#[derive(Debug, PartialEq, Eq)]
enum Read {
    Edits(Edits),
    /// Of a newer Moonship: left as it is.
    Newer,
    Rubbish,
}

/// Edits as they are kept: their version, who wrote them, when the file
/// they were typed over was made and its revision, where it is, the text.
fn encode(owner: Owner, created: u64, revision: &Key, at: [&str; 3], text: &str) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(77 + at.iter().map(|a| a.len()).sum::<usize>() + text.len());
    bytes.push(VERSION);
    bytes.extend_from_slice(&owner.0);
    bytes.extend_from_slice(&owner.1.to_le_bytes());
    bytes.extend_from_slice(&created.to_le_bytes());
    bytes.extend_from_slice(revision);
    for part in at {
        bytes.extend_from_slice(&(part.len() as u32).to_le_bytes());
        bytes.extend_from_slice(part.as_bytes());
    }
    bytes.extend_from_slice(text.as_bytes());
    bytes
}

/// What a kept file tells, if it is one this version wrote whole.
fn decode(bytes: &[u8]) -> Read {
    let Some((&version, rest)) = bytes.split_first() else { return Read::Rubbish };
    if version > VERSION {
        return Read::Newer;
    }
    let edits = |rest: &[u8]| {
        let (run, rest) = rest.split_first_chunk::<16>()?;
        let (tab, rest) = rest.split_first_chunk::<8>()?;
        let (created, rest) = rest.split_first_chunk::<8>()?;
        let (revision, mut rest) = rest.split_first_chunk::<32>()?;
        let mut at: [String; 3] = Default::default();
        for part in &mut at {
            let (len, after) = rest.split_first_chunk::<4>()?;
            let (text, after) = after.split_at_checked(usize::try_from(u32::from_le_bytes(*len)).ok()?)?;
            *part = std::str::from_utf8(text).ok()?.to_owned();
            rest = after;
        }
        let text = std::str::from_utf8(rest).ok().filter(|t| t.len() <= files::MAX)?;
        Some(Edits { owner: (*run, u64::from_le_bytes(*tab)), created: u64::from_le_bytes(*created), revision: *revision, at, text: text.to_owned() })
    };
    match (version == VERSION).then(|| edits(rest)).flatten() {
        Some(edits) => Read::Edits(edits),
        None => Read::Rubbish,
    }
}

/// Whether the file edits were typed in is gone from this computer: its
/// project's folder is there and it is not (`kept::gone`). Of another
/// computer that is never told here.
fn gone([computer, root, path]: &[String; 3]) -> bool {
    computer == "local" && kept::gone(root, path)
}

/// Once, as a window opens: edits nobody came back to for ninety days go
/// where the file they were typed in is gone, and the names of runs that
/// ended with them. Edits of a file that is there stay.
pub fn tidy() {
    let Some(folder) = kept::place(KIND) else { return };
    for place in fs::read_dir(&folder).into_iter().flatten().flatten() {
        let path = place.path();
        if place.file_name() == RUNS {
            for run in fs::read_dir(&path).into_iter().flatten().flatten() {
                let ended = !run.file_name().to_string_lossy().starts_with('.') && File::open(run.path()).is_ok_and(|file| crate::sys::try_lock(&file).is_ok_and(|got| got));
                if ended {
                    let _ = fs::remove_file(run.path());
                }
            }
            continue;
        }
        for entry in fs::read_dir(&path).into_iter().flatten().flatten() {
            if kept::left_partial(&entry) {
                let _ = fs::remove_file(entry.path());
                continue;
            }
            if kept::partial(&entry.file_name()) || !entry.metadata().is_ok_and(|meta| meta.is_file() && kept::old(&meta)) {
                continue;
            }
            if let Ok(Some(bytes)) = kept::read(&entry.path())
                && let Read::Edits(edits) = decode(&bytes)
                && gone(&edits.at)
            {
                let _ = fs::remove_file(entry.path());
            }
        }
        // Only where nothing is left in it.
        let _ = fs::remove_dir(&path);
    }
}

impl Files {
    /// The folder its path is from.
    pub(super) fn root(&self) -> &str {
        self.catalog.as_ref().map_or(&self.folder, |c| &c.root)
    }

    /// Where the views' edits of the file at `path` are kept.
    fn kept_place(&self, path: &str) -> Option<PathBuf> {
        kept::path(KIND, &[self.connection.name(), self.root(), path])
    }

    /// Where they can be kept from before: by the way to the file from any
    /// folder around it. That of a project it was typed in goes by the
    /// repositories in it by now, or no longer does.
    fn kept_places(&self, path: &str) -> Vec<PathBuf> {
        let whole = format!("{}/{path}", self.root().trim_end_matches('/'));
        let ways = whole.match_indices('/').map(|(at, _)| (&whole[..at], &whole[at + 1..]));
        ways.filter(|(folder, _)| !folder.is_empty()).filter_map(|(folder, path)| kept::path(KIND, &[self.connection.name(), folder, path])).collect()
    }

    fn owner(&self) -> Option<Owner> {
        Some((this_run(&kept::place(KIND)?)?, self.tab))
    }

    /// Where this view keeps its edits of the file at `path`.
    fn kept_file(&self, path: &str) -> Option<PathBuf> {
        let (run, tab) = self.owner()?;
        Some(self.kept_place(path)?.join(format!("{}-{tab}", hex(&run))))
    }

    fn encode_edits(&self, owner: Owner, created: u64, revision: &Key, path: &str, text: &str) -> Vec<u8> {
        encode(owner, created, revision, [self.connection.name(), self.root(), path], text)
    }

    /// Edits this view kept of the file at `path`, as they were typed over
    /// its revision.
    #[cfg(test)]
    pub(super) fn kept_edits(&self, path: &str) -> Option<(Key, String)> {
        match decode(&kept::get(&self.kept_file(path)?)?) {
            Read::Edits(edits) => Some((edits.revision, edits.text)),
            _ => None,
        }
    }

    /// Takes away the edits this view kept of `path`.
    fn let_go(&self, path: &str) {
        let Some(file) = self.kept_file(path) else { return };
        kept::later(&file, Vec::new(), None);
        hold(&file, &self.holder, false);
    }

    /// Has what is typed and not saved written down, at most each second, or
    /// at once when `now`; and what was kept taken away once it is saved or
    /// let go.
    pub(super) fn keep_edits(&mut self, view: Option<View>, now: bool) {
        let Some(e) = self.editor.as_ref().filter(|e| e.doc.editable) else { return };
        // Where edits are kept the disk does not take these, or this run could
        // not be told apart from others. It is tried again by itself.
        let unkept = e.dirty() && kept::place(KIND).is_some() && self.kept_file(&e.doc.path).is_none_or(|file| kept::failed(&file));
        if std::mem::replace(&mut self.unkept, unkept) != unkept
            && let Some(view) = view
        {
            view.request_frame();
        }
        // While the file is changed on disk and nothing is chosen, the
        // edits stay over what they were typed on: after a restart the
        // choice is asked again. Keep Mine takes them over the new one.
        let (revision, created) = match &self.unsaved {
            Some(kept) if self.outside.is_some() => (kept.revision, kept.created),
            _ => (e.doc.revision, e.doc.created),
        };
        let hash = if e.dirty() { hash(&revision, &e.field.value) } else { 0 };
        if self.unsaved.as_ref().map_or(0, |k| k.hash) == hash {
            return;
        }
        if hash != 0
            && !now
            && let Some(left) = self.unsaved.as_ref().and_then(|k| EVERY.checked_sub(k.at.elapsed()))
        {
            if let Some(view) = view {
                view.waker().wake_after(left + Duration::from_millis(20));
            }
            return;
        }
        let (Some(file), Some(owner)) = (self.kept_file(&e.doc.path), self.owner()) else { return };
        if hash == 0 {
            let path = e.doc.path.clone();
            self.let_go(&path);
            self.unsaved = None;
        } else {
            kept::later(&file, self.encode_edits(owner, created, &revision, &e.doc.path, &e.field.value), None);
            hold(&file, &self.holder, true);
            self.unsaved.iter().for_each(|kept| kept.leaves(&file));
            self.unsaved = Some(Kept { hash, at: Instant::now(), revision, created, from: None });
        }
    }

    /// What was kept of the file at `path` is let go: its edits were
    /// thrown away, or it is elsewhere now.
    pub(super) fn forget_edits(&mut self, path: &str) {
        self.let_go(path);
        self.unsaved = None;
    }

    /// Edits kept of the file just read come back into it, an Undo away
    /// from it as it is on disk, unless a living view still holds them.
    /// Over a file changed or replaced since, the file as it is now comes
    /// too, for the bar that says so and lets the person choose. Kept edits
    /// are never refused without a word: what is not brought back is said.
    /// What to keep as this view's is given back, to be taken once the view
    /// is the file's.
    pub(super) fn bring_back_edits(&mut self, e: &mut super::Editor) -> Option<(Kept, Option<super::Editor>)> {
        if !e.doc.editable {
            return None;
        }
        let folder = kept::place(KIND)?;
        // One that has no name of its own keeps nothing, and reads what
        // others left all the same.
        let run = this_run(&folder);
        let mut found = Vec::new();
        let places = self.kept_places(&e.doc.path);
        let (mut elsewhere, mut newer) = (false, false);
        let mut unread = places.iter().any(|place| fs::read_dir(place).is_err_and(|e| e.kind() != io::ErrorKind::NotFound));
        for (file, when) in places.iter().flat_map(|place| kept::inside(place)) {
            let edits = match kept::read(&file).map(|bytes| bytes.map(|bytes| decode(&bytes))) {
                Ok(Some(Read::Edits(edits))) => edits,
                Ok(Some(Read::Newer)) => {
                    newer = true;
                    continue;
                }
                Ok(Some(Read::Rubbish)) | Err(_) => {
                    unread = true;
                    continue;
                }
                Ok(None) => continue,
            };
            let held = if Some(edits.owner.0) == run { held_elsewhere(&file, &self.holder) } else { going(&folder, &edits.owner.0) };
            if held {
                elsewhere = true;
            } else if edits.text == e.field.value {
                // As the file is: nothing to bring back.
                kept::later(&file, Vec::new(), None);
            } else {
                found.push((when, file, edits));
            }
        }
        // The newest comes back; the others wait for the next time the
        // file opens.
        found.sort_by_key(|(when, ..)| *when);
        let Some((_, file, edits)) = found.pop() else {
            self.kept_words = if elsewhere {
                Some("This file has unsaved edits open in another window.")
            } else if newer {
                Some("Edits of this file kept by a newer Moonship are left for it.")
            } else {
                unread.then_some("Edits kept of this file could not be read. They stay as they are.")
            };
            return None;
        };
        let line = e.line(e.field.cursor);
        e.field.anchor = 0;
        e.field.cursor = e.field.value.len();
        if e.replace(&edits.text).is_err() {
            self.kept_words = Some("Edits kept of this file are too large to bring back here.");
            return None;
        }
        e.goto(line + 1);
        self.kept_words = match (found.is_empty(), unread) {
            (false, _) => Some("Your edits are back. Edits of another tab were kept too: they come back the next time this file opens."),
            (true, true) => Some("Your edits are back. Others kept of this file could not be read, and stay as they are."),
            (true, false) => None,
        };
        // Another file is under them than the one they were typed on.
        let replaced = edits.revision != e.doc.revision || edits.created != 0 && e.doc.created != 0 && edits.created != e.doc.created;
        let kept = Kept { hash: hash(&edits.revision, &edits.text), at: Instant::now(), revision: edits.revision, created: edits.created, from: Some(file) };
        Some((kept, replaced.then(|| super::Editor::new(e.doc.clone(), line + 1))))
    }

    /// The edits brought back are this view's now, and only this view's.
    pub(super) fn take_edits(&mut self, kept: Kept) {
        let Some(e) = &self.editor else { return };
        let (Some(file), Some(owner)) = (self.kept_file(&e.doc.path), self.owner()) else {
            // As soon as this run can keep any.
            self.unsaved = Some(Kept { hash: 0, ..kept });
            return;
        };
        kept::later(&file, self.encode_edits(owner, kept.created, &kept.revision, &e.doc.path, &e.field.value), None);
        hold(&file, &self.holder, true);
        kept.leaves(&file);
        self.unsaved = Some(Kept { from: None, ..kept });
    }

    /// Looks at the file in front on its computer, every two seconds while
    /// the window keeps up; a change there reads it again.
    pub fn watch(&mut self, view: View, keeps_up: bool) {
        self.tend_margin(view, keeps_up);
        self.watching(Some(view), keeps_up);
    }

    fn watching(&mut self, view: Option<View>, key: bool) {
        // What is typed is kept first, whatever a look does.
        self.keep_edits(view, false);
        if let Some(reply) = &self.watch.reply {
            let answer = match reply.try_recv() {
                Err(mpsc::TryRecvError::Empty) if self.watch.at.is_some_and(|at| at.elapsed() < GIVE_UP) => return,
                Err(mpsc::TryRecvError::Empty) => {
                    // The next look waits from now.
                    self.watch.at = Some(Instant::now());
                    Err(files::Issue::Busy)
                }
                Ok(answer) => answer,
                Err(mpsc::TryRecvError::Disconnected) => Err(files::Issue::Offline),
            };
            self.watch.reply = None;
            let missed = matches!(answer, Err(files::Issue::Busy | files::Issue::Offline | files::Issue::Update));
            if missed != (self.watch.missed > 0)
                && let Some(view) = view
            {
                view.request_frame();
            }
            self.watch.missed = if missed { self.watch.missed.saturating_add(1) } else { 0 };
            let path = self.editor.as_ref().map(|e| e.doc.path.clone());
            let before = self.watch.stamp.take().filter(|(p, _)| Some(p) == path.as_ref()).map(|(_, stamp)| stamp);
            match answer {
                Ok(Answer::Info(info)) => {
                    // The first look has none before it: only its size tells
                    // that a file changed since it was read, as while the
                    // window was out of sight.
                    let other = match before {
                        Some(before) => before != info.stamp,
                        None => self.editor.as_ref().is_some_and(|e| !e.doc.may_be(info.size)),
                    };
                    if let Some(path) = path {
                        self.watch.stamp = Some((path, info.stamp));
                    }
                    if other && self.pending.is_none() && self.outside.is_none()
                        && let Some(view) = view
                    {
                        self.quiet_check = true;
                        self.request(view, Job::Check);
                    }
                }
                // Gone or out of reach: reading it again says which.
                Err(files::Issue::Gone | files::Issue::Changed | files::Issue::Access)
                    if before.is_some() && self.pending.is_none()
                        && let Some(view) = view =>
                {
                    self.quiet_check = true;
                    self.request(view, Job::Check);
                }
                _ => {}
            }
        }
        let Some(view) = view else { return };
        let Some(c) = self.catalog.as_ref().filter(|c| c.whole) else { return };
        let Some(path) = self.editor.as_ref().map(|e| e.doc.path.clone()) else { return };
        if !key || self.pending.is_some() || self.opening.is_some() || !self.attached || self.question.is_some() {
            return;
        }
        // Longer each time it could not look, up to a minute.
        let wait = WATCH.saturating_mul(1 << self.watch.missed.min(5)).min(LONGEST);
        let now = Instant::now();
        if let Some(next) = self.watch.at.map(|at| at + wait).filter(|next| *next > now) {
            self.watch.wake_at(view, next);
            return;
        }
        self.watch.at = Some(now);
        let (tx, rx) = mpsc::channel();
        let (conn, call) = (self.connection.clone(), self.call.clone().act(c.project, Act::Look { path }));
        let waker = view.waker();
        let looking = std::thread::Builder::new().name("file-watch".into()).spawn(move || {
            let answer = if conn.retired() || conn.stale() {
                Err(files::Issue::Offline)
            } else {
                conn.stream(false).map_err(|_| files::Issue::Offline).and_then(|stream| files::run(stream, conn.remote(), call))
            };
            if tx.send(answer).is_ok() {
                waker.wake();
            }
        });
        if looking.is_ok() {
            self.watch.reply = Some(rx);
        }
        self.watch.wake_at(view, now + WATCH);
        view.waker().wake_after(GIVE_UP + Duration::from_millis(20));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kept_edits_come_back_only_whole_and_over_the_revision_they_were_typed_on() {
        let revision = [7; 32];
        let at = ["local", "/tmp/orbit", "notes.md"];
        let bytes = encode(([4; 16], 9), 1_700_000_000, &revision, at, "draft ✓\n");
        let edits = Edits { owner: ([4; 16], 9), created: 1_700_000_000, revision, at: at.map(str::to_owned), text: "draft ✓\n".to_owned() };
        assert_eq!(decode(&bytes), Read::Edits(edits));
        // Cut anywhere, or of an older version, it is nothing; of a newer
        // one, it is left for that one.
        let head = bytes.len() - "draft ✓\n".len();
        for end in 0..head {
            assert_eq!(decode(&bytes[..end]), Read::Rubbish, "{end}");
        }
        assert_eq!(decode(&bytes[..bytes.len() - 2]), Read::Rubbish);
        let mut other = bytes.clone();
        other[0] = 3;
        assert_eq!(decode(&other), Read::Rubbish);
        other[0] = 5;
        assert_eq!(decode(&other), Read::Newer);
    }

    /// What is typed is kept each second, by the window, which stands still
    /// for as long as that takes. Another view has it as if it were there.
    #[test]
    fn a_file_is_typed_in_while_the_disk_takes_nothing() {
        use crate::{app::{connection::Connection, files::editor::Editor}, review::files::Document};
        let folder = std::env::temp_dir().join(format!("ms-still-{}", std::process::id()));
        kept::TESTS.with(|t| *t.borrow_mut() = Some(folder.clone()));
        let doc = || Document { path: "notes.md".into(), text: "saved\n".into(), revision: [3; 32], crlf: false, editable: true, created: 0 };
        let view = |tab: u64, text: &str| {
            let mut file = Files::empty(1, "/tmp/orbit".into(), Connection::new(None, false));
            file.tab = tab;
            let mut editor = Editor::new(doc(), 1);
            editor.field.value = text.into();
            file.editor = Some(editor);
            file
        };
        let disk = kept::stands::still(&folder);
        let mut file = view(1, "saved, and typed\n");
        file.keep_edits(None, true);
        file.editor.as_mut().unwrap().field.value = "saved, and typed since\n".into();
        file.keep_edits(None, true);
        assert_eq!(file.kept_edits("notes.md").unwrap().1, "saved, and typed since\n");
        let place = file.kept_place("notes.md").unwrap();
        // Its view goes, and the file opens in the next: they are its now.
        drop(file);
        let mut next = view(2, "saved\n");
        let mut editor = next.editor.take().unwrap();
        let (kept, _) = next.bring_back_edits(&mut editor).expect("the edits come back");
        assert_eq!(editor.field.value, "saved, and typed since\n");
        next.editor = Some(editor);
        next.take_edits(kept);
        assert!(!place.exists() && kept::inside(&place).len() == 2);
        drop(disk);
        kept::settle();
        let there: Vec<PathBuf> = kept::inside(&place).into_iter().map(|(file, _)| file).collect();
        assert_eq!(there, [next.kept_file("notes.md").unwrap()]);
        // Saved, nothing is left of them.
        next.forget_edits("notes.md");
        kept::settle();
        assert_eq!(kept::inside(&place).len(), 0);
        // Where the disk does not take them it is said for as long as that is
        // so, and tried again.
        fs::remove_dir(&place).unwrap();
        fs::write(&place, "").unwrap();
        for said in [false, true, true] {
            next.keep_edits(None, true);
            assert_eq!(next.unkept, said);
            kept::settle();
        }
        fs::remove_file(&place).unwrap();
        kept::settle();
        next.keep_edits(None, false);
        assert!(!next.unkept);
        let there = kept::inside(&place).len();
        let _ = fs::remove_dir_all(&folder);
        assert_eq!(there, 1);
    }

    /// Nothing stands in the way of reading what was kept but what the run
    /// needs for itself to keep more: the edits come back all the same, and
    /// what cannot be kept or read is said.
    #[test]
    fn edits_come_back_where_this_run_can_keep_none_and_those_that_do_not_read_are_said() {
        use crate::{app::{connection::Connection, files::editor::Editor}, review::files::Document};
        let folder = std::env::temp_dir().join(format!("ms-edits-no-run-{}", std::process::id()));
        kept::TESTS.with(|t| *t.borrow_mut() = Some(folder.clone()));
        let mut file = Files::empty(1, "/repo".into(), Connection::new(None, false));
        let place = file.kept_place("notes").unwrap();
        kept::put(&place.join("old"), &encode(([1; 16], 1), 0, &[3; 32], ["local", "/repo", "notes"], "unfinished")).unwrap();
        let runs = folder.join(KIND).join(RUNS);
        fs::write(&runs, "no room for a run").unwrap();
        let editor = || Editor::new(Document { path: "notes".into(), text: "saved".into(), revision: [3; 32], crlf: false, editable: true, created: 0 }, 1);
        let mut back = editor();
        let (kept, _) = file.bring_back_edits(&mut back).expect("they can be read");
        assert!(back.field.value == "unfinished" && file.kept_words.is_none());
        file.editor = Some(back);
        file.take_edits(kept);
        file.keep_edits(None, true);
        assert!(file.unkept && place.join("old").exists(), "they stay where they were");
        fs::remove_file(&runs).unwrap();
        file.keep_edits(None, true);
        file.keep_edits(None, true);
        std::thread::sleep(EVERY);
        file.keep_edits(None, false);
        kept::settle();
        assert!(!file.unkept && file.kept_edits("notes").unwrap().1 == "unfinished" && !place.join("old").exists());
        // One that does not read costs no other, and is said.
        let mut next = Files::empty(1, "/repo".into(), Connection::new(None, false));
        fs::write(place.join("odd"), [VERSION, 0]).unwrap();
        drop(file);
        assert!(next.bring_back_edits(&mut editor()).is_some() && next.kept_words.unwrap().contains("Others kept of this file could not be read"));
        fs::remove_dir_all(&place).unwrap();
        fs::create_dir(&place).unwrap();
        fs::write(place.join("odd"), [VERSION, 0]).unwrap();
        assert!(next.bring_back_edits(&mut editor()).is_none() && next.kept_words == Some("Edits kept of this file could not be read. They stay as they are."));
        kept::TESTS.with(|t| *t.borrow_mut() = None);
        fs::remove_dir_all(&folder).unwrap();
    }

    /// Edits of a run that is gone come back, are kept by this one, typed on
    /// and saved: they are on the disk until they are in the file.
    #[test]
    fn edits_are_on_the_disk_wherever_the_keeping_of_them_ends() {
        use crate::{app::{connection::Connection, files::editor::Editor}, review::files::Document};
        let editor = || Editor::new(Document { path: "notes".into(), text: "saved".into(), revision: [3; 32], crlf: false, editable: true, created: 0 }, 1);
        let files = || Files::empty(1, "/repo".into(), Connection::new(None, false));
        crate::alone::at_every_step(
            |dir| {
                let bytes = encode(([1; 16], 1), 0, &[3; 32], ["local", "/repo", "notes"], "unfinished");
                kept::as_in(&dir.join("state"), || kept::put(&files().kept_place("notes").unwrap().join("old"), &bytes).unwrap());
            },
            |_| {
                let settles = || (0..2).for_each(|_| kept::settle());
                let (mut file, mut back) = (files(), editor());
                let (kept, _) = file.bring_back_edits(&mut back).unwrap();
                file.editor = Some(back);
                file.take_edits(kept);
                settles();
                file.editor.as_mut().unwrap().field.value = "unfinished, and more".into();
                file.keep_edits(None, true);
                settles();
            },
            |_, how| {
                let mut back = editor();
                assert!(files().bring_back_edits(&mut back).is_some(), "{how}: they are gone");
                let now = back.field.value.as_str();
                assert!(now == "unfinished, and more" || how.ends_with("end") && now == "unfinished", "{how}: {now}");
            },
        );
    }

    #[test]
    fn what_is_typed_is_kept_while_a_look_at_the_disk_has_not_answered() {
        use crate::{app::{connection::Connection, files::editor::Editor}, review::files::Document};
        let folder = std::env::temp_dir().join(format!("ms-kept-{}", std::process::id()));
        crate::app::kept::TESTS.with(|t| *t.borrow_mut() = Some(folder.clone()));
        let mut file = Files::empty(1, "/tmp/orbit".into(), Connection::new(None, false));
        let mut editor = Editor::new(Document { path: "notes.md".into(), text: "saved\n".into(), revision: [3; 32], crlf: false, editable: true, created: 0 }, 1);
        editor.field.value = "saved, and typed since\n".into();
        file.editor = Some(editor);
        // A look out on a computer, or on a mount, that does not answer.
        let (_held, reply) = mpsc::channel();
        file.watch.reply = Some(reply);
        file.watch.at = Some(Instant::now());
        file.watching(None, true);
        // Still under way, not given up.
        assert!(file.watch.reply.is_some());
        assert_eq!(file.kept_edits("notes.md"), Some(([3; 32], "saved, and typed since\n".to_owned())));
        kept::settle();
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn edits_typed_over_a_file_since_replaced_by_a_rename_are_offered_after_a_restart() {
        use crate::{app::{connection::Connection, files::editor::Editor}, review::files::Document};
        use std::process::{Command, Stdio};
        const NAME: &str = "app::files::unsaved::tests::edits_typed_over_a_file_since_replaced_by_a_rename_are_offered_after_a_restart";
        let doc = |created| Document { path: "notes.md".into(), text: "saved\n".into(), revision: [1; 32], crlf: false, editable: true, created };
        // The run of the App before: another process, which keeps what was
        // typed and not saved, and goes on until it is told to end.
        if let Some(folder) = std::env::var_os("MS_KEPT_RUN_BEFORE") {
            crate::app::kept::TESTS.with(|t| *t.borrow_mut() = Some(PathBuf::from(folder)));
            let mut before = Files::empty(1, "/tmp/orbit".into(), Connection::new(None, false));
            let mut editor = Editor::new(doc(100), 1);
            editor.field.value = "saved, and a paragraph typed since\n".into();
            before.editor = Some(editor);
            before.keep_edits(None, true);
            let mut line = String::new();
            let _ = std::io::stdin().read_line(&mut line);
            return;
        }
        let folder = std::env::temp_dir().join(format!("ms-restart-{}", std::process::id()));
        crate::app::kept::TESTS.with(|t| *t.borrow_mut() = Some(folder.clone()));
        let mut before = Command::new(std::env::current_exe().unwrap())
            .args([NAME, "--exact", "--test-threads=1"])
            .env("MS_KEPT_RUN_BEFORE", &folder)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        // Whole, and not under the name it has while it is written.
        let kept = || fs::read_dir(folder.join(KIND)).into_iter().flatten().flatten().filter(|e| e.file_name() != RUNS).flat_map(|e| fs::read_dir(e.path()).into_iter().flatten().flatten()).filter(|e| e.path().extension().is_none()).count();
        let deadline = crate::patience::patience();
        while kept() == 0 {
            assert!(Instant::now() < deadline, "the run before kept nothing");
            std::thread::sleep(Duration::from_millis(20));
        }
        // While it goes, its edits are its own: not brought back here.
        let mut after = Files::empty(1, "/tmp/orbit".into(), Connection::new(None, false));
        let mut next = Editor::new(doc(200), 1);
        assert!(after.bring_back_edits(&mut next).is_none());
        assert_eq!(after.kept_words, Some("This file has unsaved edits open in another window."));
        assert_eq!(next.field.value, "saved\n");
        // It ends, as a quit or a crash ends it, and its lock with it; a tool
        // that saves by renaming put another file of the same words in place.
        drop(before.stdin.take());
        assert!(before.wait().unwrap().success());
        let back = after.bring_back_edits(&mut next);
        let _ = fs::remove_dir_all(&folder);
        let (_, disk) = back.expect("the edits are offered");
        assert_eq!(next.field.value, "saved, and a paragraph typed since\n");
        // With the bar that says the file is another now.
        assert!(disk.is_some());
    }

    #[test]
    fn what_was_written_on_a_project_whose_folder_is_not_there_is_never_tidied() {
        use crate::{app::{connection::Connection, files::{editor::Editor, notes::Writing}, multiline}, review::files::Document};
        let folder = std::env::temp_dir().join(format!("ms-away-{}", std::process::id()));
        crate::app::kept::TESTS.with(|t| *t.borrow_mut() = Some(folder.clone()));
        // A project on a disk that is away now, as one unplugged is.
        let root = folder.join("Volumes/Away/orbit");
        let mut file = Files::empty(1, root.to_string_lossy().into_owned(), Connection::new(None, false));
        let mut editor = Editor::new(Document { path: "notes.md".into(), text: "saved\n".into(), revision: [3; 32], crlf: false, editable: true, created: 0 }, 1);
        editor.field.value = "saved, and typed since\n".into();
        file.editor = Some(editor);
        file.keep_edits(None, true);
        file.writing = Some(Writing { start: 0, end: 0, body: multiline::Editor::new("Why?".into()), id: None, problem: None });
        file.save_note();
        // Nobody came back to either for a hundred days.
        let kept = || {
            let mut all = Vec::new();
            for kind in [KIND, crate::app::line_notes::KIND] {
                for entry in fs::read_dir(folder.join(kind)).into_iter().flatten().flatten().filter(|e| e.file_name() != RUNS) {
                    match fs::read_dir(entry.path()) {
                        Ok(inside) => all.extend(inside.flatten().map(|e| e.path())),
                        Err(_) => all.push(entry.path()),
                    }
                }
            }
            all
        };
        let long_ago = std::time::SystemTime::now() - Duration::from_secs(100 * 24 * 60 * 60);
        let age = |all: &[PathBuf]| all.iter().for_each(|path| File::options().write(true).open(path).unwrap().set_modified(long_ago).unwrap());
        crate::app::kept::settle();
        let written = kept();
        assert_eq!(written.len(), 2, "{written:?}");
        age(&written);
        super::super::tidy_kept();
        assert_eq!(kept(), written);
        // Once its disk is back without the file, they go.
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("other.md"), "").unwrap();
        age(&written);
        super::super::tidy_kept();
        let left = kept();
        let _ = fs::remove_dir_all(&folder);
        assert_eq!(left, Vec::<PathBuf>::new());
    }

    #[test]
    fn a_file_brought_up_to_date_from_disk_gives_back_what_the_tab_had_with_undo() {
        use crate::{app::{connection::Connection, files::{editor::Editor, search::Recent}}, review::files::Document};
        let mut file = Files::empty(1, "/tmp/orbit".into(), Connection::new(None, false));
        let doc = |text: &str, n: u8| Document { path: "notes.md".into(), text: text.into(), revision: [n; 32], crlf: false, editable: true, created: 0 };
        file.editor = Some(Editor::new(doc("the person's saved words\n", 1), 1));
        // An agent checks out an older copy: the tab follows it quietly.
        file.received(Job::Check, doc("an older copy\n", 2), &mut Recent::default());
        let e = file.editor.as_mut().unwrap();
        assert_eq!((e.field.value.as_str(), e.dirty()), ("an older copy\n", false));
        e.history(false);
        assert_eq!((e.field.value.as_str(), e.dirty()), ("the person's saved words\n", true));
    }
}
