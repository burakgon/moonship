//! What is typed in a file and not saved outlives the window: kept beside
//! the restore file, for this user alone, until it is saved or let go. The
//! next time the file opens it is there again, an Undo away from the file
//! as it is on disk; over a file changed since, with the bar that says so.
//!
//! What is kept is one view's own: it names the window's process and the
//! tab that wrote it. A view takes away only what it wrote, and never takes
//! in what another view, of this window or another, still holds unsaved.
//!
//! The file in front is also looked at on its computer every two seconds:
//! when it changed there, it is read again, quietly when nothing was typed
//! in it, with the bar when something was.
use super::{Files, Job};
use crate::app::kept;
use crate::review::files::{self, Act, Answer, Key};
use desktop::window::View;
use std::{
    hash::{Hash, Hasher},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, Weak, mpsc},
    time::{Duration, Instant},
};

const KIND: &str = "edits";
const VERSION: u8 = 3;

/// Who wrote kept edits: the process, and its tab.
type Owner = (u32, u64);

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

/// Whether the process `pid` still runs.
fn alive(pid: u32) -> bool {
    match crate::sys::signal_process(pid as crate::sys::Pid, 0) {
        Ok(()) => true,
        Err(e) => e.raw_os_error() != Some(3),
    }
}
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
}

fn hash(revision: &Key, text: &str) -> u64 {
    let mut hasher = std::hash::DefaultHasher::new();
    revision.hash(&mut hasher);
    text.hash(&mut hasher);
    // Never 0, which is no edits.
    hasher.finish() | 1
}

/// Edits as they are kept: their version, who wrote them, the revision
/// they were typed over, the text.
fn encode(owner: Owner, created: u64, revision: &Key, text: &str) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(21 + revision.len() + text.len());
    bytes.push(VERSION);
    bytes.extend_from_slice(&owner.0.to_le_bytes());
    bytes.extend_from_slice(&owner.1.to_le_bytes());
    bytes.extend_from_slice(&created.to_le_bytes());
    bytes.extend_from_slice(revision);
    bytes.extend_from_slice(text.as_bytes());
    bytes
}

/// What a kept file tells, if it is one this version wrote whole.
fn decode(bytes: &[u8]) -> Option<(Owner, u64, Key, String)> {
    let (&version, rest) = bytes.split_first()?;
    if version != VERSION {
        return None;
    }
    let (pid, rest) = rest.split_first_chunk::<4>()?;
    let (tab, rest) = rest.split_first_chunk::<8>()?;
    let (created, rest) = rest.split_first_chunk::<8>()?;
    let (revision, text) = rest.split_first_chunk::<32>()?;
    let text = std::str::from_utf8(text).ok().filter(|t| t.len() <= files::MAX)?;
    Some(((u32::from_le_bytes(*pid), u64::from_le_bytes(*tab)), u64::from_le_bytes(*created), *revision, text.to_owned()))
}

impl Files {
    fn kept_file(&self, path: &str) -> Option<PathBuf> {
        let root = self.catalog.as_ref().map_or(&self.folder, |c| &c.root);
        kept::path(KIND, &[self.connection.name(), root, path])
    }

    /// Edits kept of the file at `path`, as they were typed over its
    /// revision.
    #[cfg(test)]
    pub(super) fn kept_edits(&self, path: &str) -> Option<(Key, String)> {
        self.kept_whole(path).map(|(_, _, revision, text)| (revision, text))
    }

    fn kept_whole(&self, path: &str) -> Option<(Owner, u64, Key, String)> {
        self.kept_file(path).and_then(|file| kept::get(&file)).and_then(|bytes| decode(&bytes))
    }

    fn owner(&self) -> Owner {
        (std::process::id(), self.tab)
    }

    /// Takes away the edits kept of `path`, where this view wrote them.
    fn let_go(&self, path: &str) {
        let Some(file) = self.kept_file(path) else { return };
        if self.kept_whole(path).is_none_or(|(owner, ..)| owner == self.owner()) {
            let _ = kept::put(&file, &[]);
        }
        hold(&file, &self.holder, false);
    }

    /// Writes down what is typed and not saved, at most each second, or at
    /// once when `now`; takes away what was kept once it is saved or let go.
    pub(super) fn keep_edits(&mut self, view: Option<View>, now: bool) {
        let Some(e) = self.editor.as_ref().filter(|e| e.doc.editable) else { return };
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
        let Some(file) = self.kept_file(&e.doc.path) else { return };
        if hash == 0 {
            let path = e.doc.path.clone();
            self.let_go(&path);
            self.unsaved = None;
        } else if kept::put(&file, &encode(self.owner(), created, &revision, &e.field.value)).is_ok() {
            hold(&file, &self.holder, true);
            self.unsaved = Some(Kept { hash, at: Instant::now(), revision, created });
        }
    }

    /// What was kept of the file at `path` is let go: its edits were
    /// thrown away, or it is elsewhere now.
    pub(super) fn forget_edits(&mut self, path: &str) {
        self.let_go(path);
        self.unsaved = None;
    }

    /// Edits kept of the file just read come back into it, an Undo away
    /// from it as it is on disk, unless another view still holds them.
    /// Over a file changed since, the file as it is now comes too, for the
    /// bar that says so. What to keep as this view's is given back, to be
    /// taken once the view is the file's.
    pub(super) fn bring_back_edits(&mut self, e: &mut super::Editor) -> Option<(Kept, Option<super::Editor>)> {
        if !e.doc.editable {
            return None;
        }
        let file = self.kept_file(&e.doc.path)?;
        let (owner, created, revision, text) = self.kept_whole(&e.doc.path)?;
        if owner.0 != std::process::id() && alive(owner.0) || held_elsewhere(&file, &self.holder) {
            return None;
        }
        // Typed over a file that was made before the one now at its path:
        // not laid over this one.
        if created != 0 && e.doc.created > created {
            return None;
        }
        if text == e.field.value {
            let _ = kept::put(&file, &[]);
            return None;
        }
        let line = e.line(e.field.cursor);
        e.field.anchor = 0;
        e.field.cursor = e.field.value.len();
        e.replace(&text).ok()?;
        e.goto(line + 1);
        let kept = Kept { hash: hash(&revision, &text), at: Instant::now(), revision, created };
        Some((kept, (revision != e.doc.revision).then(|| super::Editor::new(e.doc.clone(), line + 1))))
    }

    /// The edits brought back are this view's now.
    pub(super) fn take_edits(&mut self, kept: Kept) {
        let Some(e) = &self.editor else { return };
        let Some(file) = self.kept_file(&e.doc.path) else { return };
        if kept::put(&file, &encode(self.owner(), kept.created, &kept.revision, &e.field.value)).is_ok() {
            hold(&file, &self.holder, true);
        }
        self.unsaved = Some(kept);
    }

    /// Looks at the file in front on its computer, every two seconds while
    /// the window is in front; a change there reads it again.
    pub fn watch(&mut self, view: View, key: bool) {
        self.tend_margin(view, key);
        self.watching(Some(view), key);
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
                    if let Some(path) = path {
                        self.watch.stamp = Some((path, info.stamp));
                    }
                    if before.is_some_and(|b| b != info.stamp) && self.pending.is_none() && self.outside.is_none()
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
        if let Some(left) = self.watch.at.and_then(|at| wait.checked_sub(at.elapsed())) {
            view.waker().wake_after(left + Duration::from_millis(20));
            return;
        }
        self.watch.at = Some(Instant::now());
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
        view.waker().wake_after(WATCH + Duration::from_millis(20));
        view.waker().wake_after(GIVE_UP + Duration::from_millis(20));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kept_edits_come_back_only_whole_and_over_the_revision_they_were_typed_on() {
        let revision = [7; 32];
        let bytes = encode((41, 9), 1_700_000_000, &revision, "draft ✓\n");
        assert_eq!(decode(&bytes), Some(((41, 9), 1_700_000_000, revision, "draft ✓\n".to_owned())));
        // Cut anywhere, or of another version, it is nothing.
        for end in 0..53 {
            assert_eq!(decode(&bytes[..end]), None, "{end}");
        }
        assert_eq!(decode(&bytes[..bytes.len() - 2]), None);
        let mut other = bytes.clone();
        other[0] = 2;
        assert_eq!(decode(&other), None);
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
        file.watching(None, true);
        assert_eq!(file.kept_edits("notes.md"), Some(([3; 32], "saved, and typed since\n".to_owned())));
        let _ = std::fs::remove_dir_all(&folder);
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
