//! What a chat that followed an agent in its Terminal had of the person's
//! and could not type there before it ended: kept on this computer by the
//! agent's conversation, beside the journals, until the next chat of that
//! conversation here takes it in, where every window and phone shows it,
//! not sent, with its words. The follower's own journal goes with it; this
//! does not.
//!
//! `<state>/chats/unsent/<agent>-<session>.json`: a list of `user` items as
//! the journal has them, without `at` and `turn`, each `failed` with its
//! `why`, or `unsure` where it may have gone, with how many messages of the
//! same words the agent's own record had then (`said`): where the next chat
//! finds more of them there, it went. A chat that takes it in has it as
//! `<agent>-<session>.<pid>.<n>.taken` and removes that only once it has
//! them kept ([`Claims`]): a claim of a chat that no longer runs is the next
//! one's to take. So is what a chat that follows holds while it runs
//! ([`Holds`]), however it ended. Beside it, in `chats/draft`, is what stood
//! in the field of such a chat (`Talk::take_draft`).
//!
//! None of it is let go of for want of room, and none that cannot be read is
//! taken for none: it stays where it is, and the chat says so.

use super::js::J;
use crate::store::{New, Store, words};
use std::fs::File;
use std::io::{Read as _, Write as _};
use std::os::unix::fs::{DirBuilderExt as _, MetadataExt as _, OpenOptionsExt as _};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Duration;

/// Why a message still on its way to the Terminal was not typed there.
pub const NOT_TYPED: &str = "The chat of its Terminal ended before it was typed there.";

/// The most that is kept of one conversation, to write as to read, in bytes:
/// far more than anybody has waiting in one.
const MOST: u64 = 256 << 20;
/// How long they are kept for a conversation never shown again, as a
/// journal is after its tab closed.
const KEPT: Duration = Duration::from_secs(30 * 24 * 60 * 60);
/// How long the lines of a claim may grow before those that no longer count go.
const LARGE: usize = 1 << 20;

/// Where what outlives a chat of a Terminal is kept of `session` of `agent`:
/// `<state>/chats/<kind>/<agent>-<session>.json`; nothing for a name that is
/// not one. The person's state folder's, beside the journals of the chats in
/// Terminals, wherever this program keeps its own: a chat in a Terminal is
/// told no `MOONSHIP_RESTORE`, a follower the window started may be. The
/// one keeps it and the other, a chat its conversation is resumed in, takes
/// it: both find it here.
pub(super) fn place(kind: &str, agent: &str, session: &str) -> Option<PathBuf> {
    let named = |s: &str| !s.is_empty() && s.len() <= 128 && !s.starts_with('.') && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
    if !named(agent) || !named(session) {
        return None;
    }
    Some(state()?.join("chats").join(kind).join(format!("{agent}-{session}.json")))
}

#[cfg(not(test))]
pub(crate) fn state() -> Option<PathBuf> {
    let file = crate::restore::path_of(None, std::env::var_os("XDG_STATE_HOME").as_deref(), std::env::var_os("HOME").as_deref())?;
    file.parent().map(Path::to_path_buf)
}

/// One of their own for the tests of this program's parts: none of them
/// reads or writes the person's. It goes as the tests end.
#[cfg(test)]
pub(crate) fn state() -> Option<PathBuf> {
    fn own() -> PathBuf {
        std::env::temp_dir().join(format!("moonship-state-{}", std::process::id()))
    }
    extern "C" fn gone() {
        let _ = std::fs::remove_dir_all(own());
    }
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| crate::sys::at_exit(gone));
    Some(own())
}

pub(super) fn path(agent: &str, session: &str) -> Option<PathBuf> {
    place("unsent", agent, session)
}

/// Makes `folder`, for its owner alone, where it is not there yet.
pub(super) fn folder(folder: &Path) -> Result<(), String> {
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(folder).map_err(|e| e.to_string())
}

/// As `place_whole`, and lets go of what was kept there for conversations not
/// shown again for thirty days.
pub(super) fn write(path: &Path, text: &str) -> Result<(), String> {
    let folder = path.parent().ok_or("no folder to keep it in")?;
    self::folder(folder)?;
    forget_old(folder);
    place_whole(path, text)
}

fn beside(path: &Path, pid: u32) -> PathBuf {
    path.with_extension(format!("{pid}.part"))
}

/// What program `pid` was writing for `path` as it was ended goes.
pub(super) fn none_beside(path: &Path, pid: u32) {
    let _ = std::fs::remove_file(beside(path, pid));
}

/// Writes `text` at `path`, for its owner alone, whole or not at all:
/// beside it, then put in its place.
pub(super) fn place_whole(path: &Path, text: &str) -> Result<(), String> {
    let beside = beside(path, std::process::id());
    let written = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&beside)
        .and_then(|mut file| file.write_all(text.as_bytes()).and_then(|()| synced(&file)))
        // Its name is the folder's, and flushed with it.
        .and_then(|()| std::fs::rename(&beside, path))
        .and_then(|()| flushed(path.parent()));
    if let Err(e) = written {
        let _ = std::fs::remove_file(&beside);
        return Err(e.to_string());
    }
    Ok(())
}

/// The messages in what is kept, by its last whole line: none of them where it
/// is empty, and nothing at all where not one line can be read.
fn listed(kept: &[u8]) -> Option<Vec<J>> {
    let list = |line: &[u8]| match J::parse(std::str::from_utf8(line).ok()?) {
        Some(J::Arr(items)) => Some(items),
        _ => None,
    };
    let items = match kept.split(|&byte| byte == b'\n').rev().find_map(list) {
        Some(items) => items,
        None if kept.trim_ascii().is_empty() => Vec::new(),
        None => return None,
    };
    Some(items.into_iter().filter(|item| item.str("id").is_some() && item.str("kind") == Some("user")).collect())
}

/// Keeps `items` for the conversation `session` of `agent`, after what is
/// kept of it already; one of the same id takes the place of the one kept.
pub fn keep(agent: &str, session: &str, items: Vec<J>) -> Result<(), String> {
    if items.is_empty() {
        return Ok(());
    }
    let path = path(agent, session).ok_or("this conversation has no name to keep them by")?;
    path.parent().into_iter().for_each(forget_old);
    let store = Store::new(path).at_most(MOST);
    store.change(
        |bytes| listed(bytes).is_some(),
        |held| {
            let mut kept = match held.map(listed) {
                None => Vec::new(),
                Some(Some(kept)) => kept,
                // Damaged all through: it stays beside what is kept from now on.
                Some(None) => {
                    store.aside()?;
                    Vec::new()
                }
            };
            kept.retain(|k| !items.iter().any(|item| item.str("id") == k.str("id")));
            kept.extend(items.iter().cloned());
            Ok((New::Bytes(J::Arr(kept).text().into_bytes()), ()))
        },
    )
}

/// What a chat that follows has of the person's while it runs, as the next
/// chat of the conversation is to have it if this one ends without a word:
/// a claim of its own on what is kept there. Each change is a line behind the
/// one before, and the last whole line counts.
///
/// So the next chat has it from the moment it is written, whatever ended this
/// program, and no message waits for the disk, which a thread of its own sees
/// to: what the person sends is to reach the agent in the turn it was meant
/// for, however long the disk takes. What waits its turn anyway is on the disk
/// before it is said to wait ([`Holds::settle`]).
#[derive(Debug, Default)]
pub struct Holds {
    held: Option<Held>,
    /// Where one was that is taken away, until that is on the disk, too.
    gone: Option<PathBuf>,
}

#[derive(Debug)]
struct Held {
    /// Where the conversation's are kept, the claim on it, which is open and
    /// locked as long as it is held, and how long that has grown.
    of: PathBuf,
    at: PathBuf,
    file: File,
    size: usize,
    /// The last line there.
    line: String,
    /// Has the file it is given flushed to the disk.
    flushes: mpsc::Sender<File>,
}

impl Holds {
    /// Keeps `items` for the conversation `session` of `agent` in place of
    /// what was kept before; nothing where there are none. While the
    /// conversation has no name to keep them by, as one that is about to
    /// begin, what was held by the name before stays as it is.
    pub fn keep(&mut self, agent: &str, session: &str, items: Vec<J>) -> Result<(), String> {
        if items.is_empty() {
            if let Some(held) = self.held.take() {
                let _ = std::fs::remove_file(&held.at);
                self.gone = Some(held.at);
            }
            return Ok(());
        }
        let Some(of) = path(agent, session) else { return Ok(()) };
        let line = J::Arr(items).text();
        match self.held.as_mut().filter(|held| held.of == of) {
            Some(held) if held.line == line && held.is_there() => {}
            Some(held) => held.goes_on(line)?,
            None => {
                let held = Held::begins(of, line)?;
                if let Some(before) = self.held.replace(held) {
                    self.settle();
                    let _ = std::fs::remove_file(before.at);
                }
            }
        }
        Ok(())
    }

    /// Waits until what is kept is on the disk, and that what was taken away is
    /// gone from there. Whether it is.
    pub fn settle(&mut self) -> bool {
        let of = self.held.as_ref().map(|held| held.at.clone()).or(self.gone.take());
        let written = self.held.as_ref().map_or(Ok(()), |held| crate::fall::step("flush", &held.at).and_then(|()| synced(&held.file)));
        written.and_then(|()| flushed(of.as_deref().and_then(Path::parent))).is_ok()
    }
}

#[cfg(test)]
impl Holds {
    /// The disk refuses every write to what is held from now on, as a full one
    /// does. What `take_writes` has it take them again with.
    pub fn refuse_writes(&mut self) -> File {
        let held = self.held.as_mut().unwrap();
        std::mem::replace(&mut held.file, File::open(&held.at).unwrap())
    }

    pub fn take_writes(&mut self, file: File) {
        self.held.as_mut().unwrap().file = file;
    }
}

impl Held {
    fn begins(of: PathBuf, line: String) -> Result<Held, String> {
        let at = claim(&of);
        let folder = at.parent().ok_or("no folder to keep it in")?.to_owned();
        self::folder(&folder)?;
        forget_old(&folder);
        let file = own(&at).map_err(|e| e.to_string())?;
        let (flushes, asked) = mpsc::channel::<File>();
        let _ = std::thread::Builder::new().name("unsent".into()).spawn(move || {
            let mut named = false;
            while let Ok(file) = asked.recv() {
                let _ = asked.try_iter().last().unwrap_or(file).sync_all();
                named = named || flushed(Some(&folder)).is_ok();
            }
        });
        let mut held = Held { of, at, file, size: 0, line: String::new(), flushes };
        held.goes_on(line).inspect_err(|_| {
            let _ = std::fs::remove_file(&held.at);
        })?;
        Ok(held)
    }

    /// Whether the file still has its name: an earlier version lets go of one
    /// that was not written in for a month, whoever has it open.
    fn is_there(&self) -> bool {
        self.file.metadata().is_ok_and(|meta| meta.nlink() > 0)
    }

    /// One line more, on a line of its own also behind one that a full disk cut
    /// short. Those before it go once they are too many.
    fn goes_on(&mut self, line: String) -> Result<(), String> {
        if self.size > LARGE || !self.is_there() {
            self.begins_anew(&line).map_err(|e| e.to_string())?;
        } else {
            crate::fall::step("write", &self.at).and_then(|()| self.file.write_all(format!("\n{line}").as_bytes())).map_err(|e| e.to_string())?;
            let _ = self.file.try_clone().map(|file| self.flushes.send(file));
        }
        self.size += line.len();
        self.line = line;
        Ok(())
    }

    /// `line` alone, in a file of its own that is locked before it takes the
    /// place of the one before: each line has all that is held.
    fn begins_anew(&mut self, line: &str) -> std::io::Result<()> {
        let partial = beside(&self.at, std::process::id());
        let _ = std::fs::remove_file(&partial);
        let made = own(&partial).and_then(|mut file| {
            file.write_all(line.as_bytes())?;
            synced(&file)?;
            crate::fall::step("rename", &self.at)?;
            std::fs::rename(&partial, &self.at)?;
            flushed(self.at.parent()).map(|()| file)
        });
        self.file = made.inspect_err(|_| {
            let _ = std::fs::remove_file(&partial);
        })?;
        self.size = 0;
        Ok(())
    }
}

/// A new file at `path` that is this program's for as long as it is open: no
/// sweep of another takes it away, and no other chat takes it up. On a drive
/// without locks that is known by the number in its name alone, as it was of
/// every version before.
fn own(path: &Path) -> std::io::Result<File> {
    let file = File::options().append(true).create_new(true).mode(0o600).open(path)?;
    let _ = crate::sys::try_lock(&file);
    Ok(file)
}

/// Has `file` on the disk, as far as that flushes at a word.
fn synced(file: &File) -> std::io::Result<()> {
    crate::restore::flushed(file.sync_all())
}

/// The same for the names in `folder`.
fn flushed(folder: Option<&Path>) -> std::io::Result<()> {
    folder.map_or(Ok(()), |folder| synced(&File::open(folder)?))
}

/// The number of no program, by which a claim is the next one's to take, also
/// for an earlier version: no system gives one so high.
const NOBODY: u32 = i32::MAX as u32;

/// A name for a claim of this program on what is kept at `path`: none that
/// is there. One before a restart may have had its number.
fn claim(path: &Path) -> PathBuf {
    free(path, std::process::id(), |n| n)
}

/// The same for what this program gives up: nobody's, and no other program's
/// that gives up one at the same time.
fn given_up(path: &Path) -> PathBuf {
    free(path, NOBODY, |n| std::process::id().wrapping_mul(1000).wrapping_add(n % 1000))
}

fn free(path: &Path, whose: u32, number: impl Fn(u32) -> u32) -> PathBuf {
    static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    loop {
        let n = number(NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
        let claim = path.with_extension(format!("{whose}.{n}.taken"));
        if claim.symlink_metadata().is_err() {
            return claim;
        }
    }
}

/// Whether the program `pid` that wrote what is at `path` still runs. After
/// a restart of the computer another may have its number: one that began
/// after it was written, on clocks that differ by a second.
fn runs(pid: i32, path: &Path) -> bool {
    let written = std::fs::metadata(path).and_then(|m| m.modified()).ok().and_then(|at| at.duration_since(std::time::UNIX_EPOCH).ok());
    crate::sys::process(pid).is_some_and(|process| written.is_none_or(|at| u128::from(process.started) <= at.as_micros() + 2_000_000))
}

/// The program that the claim `file` on what is kept as `name` names:
/// `<name>.<pid>.<n>.taken`.
fn claimed_by(name: &str, file: &str) -> Option<i32> {
    let middle = file.strip_prefix(name)?.strip_prefix('.')?.strip_suffix(".taken")?;
    middle.split_once('.').filter(|(_, n)| n.parse::<u32>().is_ok())?.0.parse().ok()
}

/// The files of what a chat took, each this program's alone. They go once the
/// chat has it kept ([`Claims::let_go`]). Where it ends before, or the disk
/// does not take it, they are the next chat's to take.
#[derive(Debug, Default)]
pub struct Claims(Vec<Claim>);

#[derive(Debug)]
struct Claim {
    /// What it is a claim on, and the claim: open, and so locked.
    of: PathBuf,
    at: PathBuf,
    _file: File,
}

impl Claims {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn and(mut self, mut others: Claims) -> Claims {
        self.0.append(&mut others.0);
        self
    }

    /// The chat has kept what it took, in its journal or anew for the next.
    pub fn let_go(mut self) {
        for claim in self.0.drain(..) {
            let _ = std::fs::remove_file(claim.at);
        }
    }
}

impl Drop for Claims {
    fn drop(&mut self) {
        for claim in self.0.drain(..) {
            let _ = std::fs::rename(&claim.at, given_up(&claim.of));
        }
    }
}

/// What was kept of a conversation, for the chat that takes it in.
#[derive(Debug, Default)]
pub struct Taken {
    pub items: Vec<J>,
    pub claims: Claims,
    /// What stands in the way of reading more that is kept, in the system's
    /// words: it stays where it is, to be asked for again.
    pub unread: Option<String>,
    /// Where something lies that is damaged all through: that is told once.
    pub damaged: Option<PathBuf>,
}

impl Taken {
    /// What was taken of both.
    pub fn with(mut self, other: Taken) -> Taken {
        self.items.extend(other.items);
        self.claims = self.claims.and(other.claims);
        self.unread = self.unread.or(other.unread);
        self.damaged = self.damaged.or(other.damaged);
        self
    }

    /// The file `from`, a claim on `of` that no program has, becomes this one's.
    fn take_up(&mut self, of: &Path, from: &Path) -> std::io::Result<()> {
        let file = crate::sys::open_regular(from)?;
        // Another chat has it, or takes it up now. Where the drive has no locks
        // the one that gives it its name first has it.
        if super::journal::lock(&file).is_err_and(|e| e.kind() == std::io::ErrorKind::WouldBlock) {
            return Ok(());
        }
        let mut kept = Vec::new();
        (&file).take(MOST + 1).read_to_end(&mut kept)?;
        if kept.len() as u64 > MOST {
            return Err(std::io::Error::other("it is too large"));
        }
        let Some(items) = listed(&kept) else {
            self.damaged = Some(Store::new(from).aside().map_err(|trouble| std::io::Error::other(String::from(trouble)))?);
            return std::fs::remove_file(from);
        };
        // Claimed now, whenever it was written: that is what `runs` goes by.
        file.set_modified(std::time::SystemTime::now())?;
        let at = claim(of);
        std::fs::rename(from, &at)?;
        self.items.extend(items);
        self.claims.0.push(Claim { of: of.to_owned(), at, _file: file });
        Ok(())
    }

    /// What is kept at `path` becomes a claim of this program's: that is on the
    /// disk before the other goes.
    fn take_from(&mut self, path: &Path) -> Result<(), String> {
        let store = Store::new(path).at_most(MOST);
        let mut made: Option<Claim> = None;
        let taken = store.change(
            |_| true,
            |held| {
                // It was another one by the time it was to go.
                if let Some(before) = made.take() {
                    let _ = std::fs::remove_file(before.at);
                }
                let Some(kept) = held else { return Ok((New::Same, None)) };
                let Some(items) = listed(kept) else { return Ok((New::Gone, Some(Err(store.aside()?)))) };
                let at = claim(path);
                let written = own(&at).and_then(|mut file| {
                    file.write_all(kept)?;
                    synced(&file)?;
                    flushed(at.parent()).map(|()| file)
                });
                let file = written.map_err(|e| {
                    let _ = std::fs::remove_file(&at);
                    e.to_string()
                })?;
                made = Some(Claim { of: path.to_owned(), at, _file: file });
                Ok((New::Gone, Some(Ok(items))))
            },
        );
        match taken {
            Ok(Some(Ok(items))) => {
                self.items.extend(items);
                self.claims.0.extend(made);
            }
            Ok(Some(Err(aside))) => self.damaged = Some(aside),
            Ok(None) => {}
            Err(why) => {
                // It is there as it was.
                if let Some(claim) = made {
                    let _ = std::fs::remove_file(claim.at);
                }
                return Err(why);
            }
        }
        Ok(())
    }
}

/// What is kept for the conversation `session` of `agent`, and what chats
/// that ended before they kept again what they took of it had claimed:
/// each claimed under a name of this program's own, so that of two chats
/// that start together one takes it whole and the other none.
pub fn take(agent: &str, session: &str) -> Taken {
    let mut taken = Taken::default();
    let Some(path) = path(agent, session) else { return taken };
    let (Some(folder), Some(name)) = (path.parent(), path.file_stem().and_then(|n| n.to_str())) else { return taken };
    if path.symlink_metadata().is_ok()
        && let Err(why) = taken.take_from(&path)
    {
        taken.unread = Some(Store::new(&path).at_most(MOST).read().err().map_or(why, |trouble| trouble.reason()));
    }
    let files = match std::fs::read_dir(folder) {
        Ok(files) => files,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return taken,
        Err(e) => {
            taken.unread = Some(words(&e));
            return taken;
        }
    };
    for file in files.flatten() {
        let from = file.path();
        if !file.file_name().to_str().and_then(|file| claimed_by(name, file)).is_some_and(|pid| !runs(pid, &from)) {
            continue;
        }
        match taken.take_up(&path, &from) {
            // Another chat was first.
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => taken.unread = Some(words(&e)),
            _ => {}
        }
    }
    taken
}

/// Lets go of what was kept for conversations not shown again for 30 days:
/// never of what a program has open, however long ago it was written, nor of
/// what is locked while something there changes (`store`), as long as that is
/// there.
pub(super) fn forget_old(folder: &Path) {
    let now = std::time::SystemTime::now();
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let old = entry.metadata().and_then(|m| m.modified()).is_ok_and(|at| now.duration_since(at).is_ok_and(|age| age > KEPT));
        if !old {
            continue;
        }
        // An earlier version locks none of those it has.
        let named = entry.file_name();
        if named.to_str().and_then(|file| file.strip_suffix(".lock")).is_some_and(|of| folder.join(of).symlink_metadata().is_ok()) {
            continue;
        }
        let pid = named.to_str().and_then(|file| file.strip_suffix(".taken")?.rsplit('.').nth(1)?.parse::<i32>().ok());
        let free = File::open(entry.path()).is_ok_and(|file| crate::sys::try_lock(&file).unwrap_or(false));
        if free && !pid.is_some_and(|pid| runs(pid, &entry.path())) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sweep_leaves_in_place_what_a_chat_has_open_however_old_it_is() {
        let message = |text: &str| vec![J::obj().with("kind", "user").with("id", "i1").with("text", text)];
        let mut live = Holds::default();
        live.keep("pi", "open-a-month", message("before")).unwrap();
        assert!(live.settle());
        let held = live.held.as_ref().unwrap();
        let at = held.at.clone();
        held.file.set_modified(std::time::SystemTime::now() - KEPT - Duration::from_secs(10)).unwrap();
        // Another follower keeping its first message sweeps this folder.
        let mut other = Holds::default();
        other.keep("pi", "begins-now", message("another")).unwrap();
        live.keep("pi", "open-a-month", message("after")).unwrap();
        assert!(live.settle());
        drop(live);
        assert_eq!(read(&at), message("after"));
    }

    /// What the last whole line at `path` says.
    fn read(path: &Path) -> Vec<J> {
        listed(&std::fs::read(path).unwrap()).unwrap()
    }

    fn message(id: &str, text: &str) -> J {
        J::obj().with("kind", "user").with("id", id).with("text", text)
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn what_cannot_be_read_now_stays_and_is_taken_once_it_can() {
        use std::os::unix::fs::PermissionsExt;
        let shut = |path: &Path, mode: u32| std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
        // What a chat left as it ended, and what one held that was ended.
        for (session, held) in [("unread-kept", false), ("unread-held", true)] {
            let message = message("i1", "Recover");
            let saved = path("claude", session).unwrap();
            let saved = if held {
                folder(saved.parent().unwrap()).unwrap();
                let held = given_up(&saved);
                std::fs::write(&held, format!("\n{}", J::Arr(vec![message.clone()]).text())).unwrap();
                held
            } else {
                keep("claude", session, vec![message.clone()]).unwrap();
                saved
            };
            shut(&saved, 0o200);
            assert!(File::open(&saved).is_err(), "these tests run as a user who may be refused");
            let Taken { items, claims, unread, damaged } = take("claude", session);
            assert_eq!((items, unread.as_deref(), damaged), (Vec::new(), Some("Permission denied"), None));
            claims.let_go();
            assert!(saved.exists());
            shut(&saved, 0o600);
            let taken = take("claude", session);
            assert_eq!((taken.items, taken.unread), (vec![message], None));
            taken.claims.let_go();
            assert_eq!(take("claude", session).items, []);
        }
    }

    /// As NFS is without its lock service: with a home there what was typed was
    /// kept before anything was locked.
    #[cfg(target_os = "linux")]
    #[test]
    fn what_was_typed_is_kept_on_a_drive_without_locks() {
        let typed = || {
            crate::sys::has_no_locks();
            let mut live = Holds::default();
            live.keep("pi", "no-locks", vec![message("i1", "One")])?;
            live.keep("pi", "no-locks", vec![message("i1", "One"), message("i2", "Two")])?;
            let held = live.held.as_ref().map(|held| read(&held.at));
            drop(live);
            keep("claude", "no-locks", vec![message("i3", "Three")])?;
            Ok::<_, String>((held, take("claude", "no-locks").items))
        };
        assert_eq!(std::thread::spawn(typed).join().unwrap(), Ok((Some(vec![message("i1", "One"), message("i2", "Two")]), vec![message("i3", "Three")])));
    }

    /// As a home on NFS is without its lock service, or one on a drive that
    /// flushes nothing at a word: what waits was kept there before any of that
    /// was asked for, and the next chat had it.
    #[cfg(target_os = "linux")]
    #[test]
    fn what_waits_is_kept_and_taken_on_a_drive_without_locks_or_one_that_flushes_nothing() {
        for (session, drive) in [("without-locks", crate::sys::has_no_locks as fn()), ("without-flush", crate::sys::flushes_nothing)] {
            let told = std::thread::spawn(move || {
                drive();
                kept_and_taken(session)
            });
            assert_eq!(told.join().unwrap(), (Ok(true), Ok(()), vec![message("i1", "Held"), message("i2", "Kept")], None), "{session}");
        }
    }

    /// Whether a chat could hold, whether the one before could keep, and what
    /// the next has of both, with what was in its way.
    #[cfg(target_os = "linux")]
    type KeptAndTaken = (Result<bool, String>, Result<(), String>, Vec<J>, Option<String>);

    /// What a chat held whose program ended, what the one before had kept, and
    /// what the next has of both, with what was in its way.
    #[cfg(target_os = "linux")]
    fn kept_and_taken(session: &str) -> KeptAndTaken {
        let mut holds = Holds::default();
        let held = holds.keep("claude", session, vec![message("i1", "Held")]).map(|()| holds.settle());
        if let Some(held) = holds.held.take() {
            std::fs::rename(&held.at, given_up(&held.of)).unwrap();
        }
        let kept = keep("claude", session, vec![message("i2", "Kept")]);
        let mut taken = take("claude", session);
        taken.items.sort_by_key(|item| item.str("id").map(str::to_owned));
        (held, kept, std::mem::take(&mut taken.items), taken.unread.take())
    }

    /// What a chat took and did not keep is the next one's, which may begin in
    /// the same program, and so it is as often as that happens.
    #[test]
    fn what_was_taken_and_not_kept_is_the_next_ones() {
        let kept = [message("i1", "One"), message("i2", "Two")];
        keep("claude", "given-back", kept.to_vec()).unwrap();
        for _ in 0..3 {
            let taken = take("claude", "given-back");
            assert_eq!(taken.items, kept);
            // While it has them nobody else does, and what comes since is kept
            // beside them.
            assert_eq!(take("claude", "given-back").items, []);
        }
        keep("claude", "given-back", vec![message("i3", "Three")]).unwrap();
        let mut taken = take("claude", "given-back");
        taken.items.sort_by_key(|item| item.str("id").map(str::to_owned));
        assert_eq!(taken.items, [&kept[..], &[message("i3", "Three")]].concat());
        taken.claims.let_go();
        assert_eq!(take("claude", "given-back").items, []);
    }

    /// A file in which not one line can be read is neither none nor in the way
    /// of what is kept from then on.
    #[test]
    fn what_is_damaged_stays_beside_what_is_kept_since() {
        let path = path("claude", "damaged").unwrap();
        folder(path.parent().unwrap()).unwrap();
        std::fs::write(&path, b"[{\"id\":\"i1\",\0\0\0").unwrap();
        keep("claude", "damaged", vec![message("i2", "Since")]).unwrap();
        assert_eq!(read(&path), [message("i2", "Since")]);
        let aside = PathBuf::from(format!("{}.aside-1", path.display()));
        assert!(std::fs::read(&aside).unwrap().starts_with(b"[{\"id\":\"i1\""));
        let claims = take("claude", "damaged").claims;
        claims.let_go();
        // Found as it is taken it goes aside as well, and is told once.
        std::fs::write(&path, b"[{\"id\":\"i3\",").unwrap();
        let taken = take("claude", "damaged");
        assert_eq!((taken.items.len(), taken.unread, taken.damaged.as_deref()), (0, None, Some(Path::new(&format!("{}.aside-2", path.display())))));
        assert!(take("claude", "damaged").damaged.is_none());
    }

    /// An earlier version lets go of what was not written in for a month,
    /// whoever has it open: all of it is written again with the next change.
    #[test]
    fn what_was_taken_away_under_a_chat_is_written_again_whole() {
        let mut holds = Holds::default();
        holds.keep("claude", "taken-away", vec![message("i1", "One")]).unwrap();
        let at = holds.held.as_ref().unwrap().at.clone();
        std::fs::remove_file(&at).unwrap();
        holds.keep("claude", "taken-away", vec![message("i1", "One"), message("i2", "Two")]).unwrap();
        assert_eq!(read(&at), [message("i1", "One"), message("i2", "Two")]);
        std::fs::remove_file(&at).unwrap();
        // Also where nothing else changed.
        holds.keep("claude", "taken-away", vec![message("i1", "One"), message("i2", "Two")]).unwrap();
        assert_eq!(read(&at).len(), 2);
        // Without a name to keep them by they stay under the one they have.
        holds.keep("claude", "", vec![message("i1", "One")]).unwrap();
        assert_eq!(read(&at).len(), 2);
    }

    /// Whatever cut one behind it short, a full disk or the power, the last
    /// whole line counts. Those that no longer do go once they are too many.
    #[test]
    fn the_last_whole_line_of_a_claim_counts() {
        let mut holds = Holds::default();
        let mut keeps = |words: &str| holds.keep("claude", "lines", vec![J::obj().with("id", "i1").with("kind", "user").with("text", words)]).unwrap();
        let folder = state().unwrap().join("chats/unsent");
        let at = || std::fs::read_dir(&folder).unwrap().flatten().map(|file| file.path()).find(|path| path.file_name().unwrap().to_str().unwrap().starts_with("claude-lines."));
        let kept = || read(&at().unwrap()).iter().map(|item| item.str("text").unwrap().to_owned()).collect::<Vec<_>>();
        keeps("one");
        assert_eq!(kept(), ["one"]);
        keeps("two");
        assert_eq!(kept(), ["two"]);
        File::options().append(true).open(at().unwrap()).unwrap().write_all(b"\n[{\"id\":\"i1\",\"kind\":\"us").unwrap();
        assert_eq!(kept(), ["two"]);
        keeps("three");
        assert_eq!(kept(), ["three"]);
        keeps(&"long ".repeat(LARGE / 5));
        for words in ["four", "five"] {
            keeps(words);
            assert_eq!(kept(), [words]);
            assert!(std::fs::metadata(at().unwrap()).unwrap().len() < 1000);
        }
        assert!(holds.settle());
        holds.keep("claude", "lines", Vec::new()).unwrap();
        assert!(at().is_none());
    }
}
