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
//! finds more of them there, it went. A chat that takes it in renames it
//! `<agent>-<session>.<pid>.<n>.taken` and removes that only once it has
//! them kept: a claim of a chat that no longer runs is the next one's to
//! take. So is what a chat that follows holds while it runs ([`Holds`]),
//! however it ended. Beside it, in `chats/draft`, is what stood in the field
//! of such a chat (`Talk::take_draft`).

use super::js::J;
use std::fs::File;
use std::io::Write;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::PathBuf;
use std::sync::mpsc;
use std::time::Duration;

/// Why a message still on its way to the Terminal was not typed there.
pub const NOT_TYPED: &str = "The chat of its Terminal ended before it was typed there.";

/// No more are kept of one conversation: the oldest go.
const MOST: usize = 50;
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
    file.parent().map(std::path::Path::to_path_buf)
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

fn path(agent: &str, session: &str) -> Option<PathBuf> {
    place("unsent", agent, session)
}

/// Makes `folder`, for its owner alone, where it is not there yet.
pub(super) fn folder(folder: &std::path::Path) -> Result<(), String> {
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(folder).map_err(|e| e.to_string())
}

/// As `place_whole`, and lets go of what was kept there for conversations not
/// shown again for thirty days.
pub(super) fn write(path: &std::path::Path, text: &str) -> Result<(), String> {
    let folder = path.parent().ok_or("no folder to keep it in")?;
    self::folder(folder)?;
    forget_old(folder);
    place_whole(path, text)
}

fn beside(path: &std::path::Path, pid: u32) -> PathBuf {
    path.with_extension(format!("{pid}.part"))
}

/// What program `pid` was writing for `path` as it was ended goes.
pub(super) fn none_beside(path: &std::path::Path, pid: u32) {
    let _ = std::fs::remove_file(beside(path, pid));
}

/// Writes `text` at `path`, for its owner alone, whole or not at all:
/// beside it, then put in its place.
pub(super) fn place_whole(path: &std::path::Path, text: &str) -> Result<(), String> {
    let beside = beside(path, std::process::id());
    let written = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&beside)
        .and_then(|mut file| file.write_all(text.as_bytes()).and_then(|()| file.sync_all()))
        // Its name is the folder's, and flushed with it.
        .and_then(|()| std::fs::rename(&beside, path))
        .and_then(|()| flushed(path.parent()));
    if let Err(e) = written {
        let _ = std::fs::remove_file(&beside);
        return Err(e.to_string());
    }
    Ok(())
}

/// What is kept at `path`, by its last whole line: nothing where there is no
/// list.
fn read(path: &std::path::Path) -> Vec<J> {
    let kept = std::fs::read(path).unwrap_or_default();
    let list = |line: &[u8]| match J::parse(std::str::from_utf8(line).ok()?) {
        Some(J::Arr(items)) => Some(items),
        _ => None,
    };
    let items = kept.split(|&byte| byte == b'\n').rev().find_map(list).unwrap_or_default();
    items.into_iter().filter(|item| item.str("id").is_some() && item.str("kind") == Some("user")).collect()
}

/// Keeps `items` for the conversation `session` of `agent`, after what is
/// kept of it already; one of the same id takes the place of the one kept.
pub fn keep(agent: &str, session: &str, items: Vec<J>) -> Result<(), String> {
    if items.is_empty() {
        return Ok(());
    }
    let path = path(agent, session).ok_or("this conversation has no name to keep them by")?;
    let mut kept = read(&path);
    kept.retain(|k| !items.iter().any(|item| item.str("id") == k.str("id")));
    kept.extend(items);
    let kept = kept.split_off(kept.len().saturating_sub(MOST));
    write(&path, &J::Arr(kept).text())
}

/// What a chat that follows has of the person's while it runs, as the next
/// chat of the conversation is to have it if this one ends without a word:
/// a claim of its own on what is kept there. Each change is a line behind the
/// one before, and the last whole line counts.
///
/// So the next chat has it from the moment it is written, whatever ended this
/// program, and no message waits for the disk, which a thread of its own sees
/// to: what the person sends is to reach the agent in the turn it was meant
/// for, however long the disk takes.
#[derive(Debug, Default)]
pub struct Holds(Option<Held>);

#[derive(Debug)]
struct Held {
    /// Where the conversation's are kept, the claim on it, and how long that
    /// has grown.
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
    /// what was kept before; nothing where there are none, or where the
    /// conversation has no name to keep them by.
    pub fn keep(&mut self, agent: &str, session: &str, mut items: Vec<J>) -> Result<(), String> {
        let items = items.split_off(items.len().saturating_sub(MOST));
        let Some(of) = path(agent, session).filter(|_| !items.is_empty()) else {
            self.0.take().map(|held| std::fs::remove_file(held.at));
            return Ok(());
        };
        let line = J::Arr(items).text();
        match self.0.as_mut().filter(|held| held.of == of) {
            Some(held) if held.line == line => {}
            Some(held) => held.goes_on(line)?,
            None => {
                let held = Held::begins(of, line)?;
                if let Some(before) = self.0.replace(held) {
                    self.settle();
                    let _ = std::fs::remove_file(before.at);
                }
            }
        }
        Ok(())
    }

    /// Waits until what is kept is on the disk. Whether it is.
    pub fn settle(&self) -> bool {
        self.0.as_ref().is_none_or(|held| held.file.sync_all().and_then(|()| flushed(held.at.parent())).is_ok())
    }
}

impl Held {
    fn begins(of: PathBuf, line: String) -> Result<Held, String> {
        let at = claim(&of);
        let folder = at.parent().ok_or("no folder to keep it in")?.to_owned();
        self::folder(&folder)?;
        forget_old(&folder);
        let file = File::options().append(true).create_new(true).mode(0o600).open(&at).map_err(|e| e.to_string())?;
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

    /// One line more, on a line of its own also behind one that a full disk cut
    /// short. Those before it go once they are too many.
    fn goes_on(&mut self, line: String) -> Result<(), String> {
        if self.size > LARGE {
            write(&self.at, &line)?;
            self.file = File::options().append(true).open(&self.at).map_err(|e| e.to_string())?;
            self.size = 0;
        } else {
            self.file.write_all(format!("\n{line}").as_bytes()).map_err(|e| e.to_string())?;
            let _ = self.file.try_clone().map(|file| self.flushes.send(file));
        }
        self.size += line.len();
        self.line = line;
        Ok(())
    }
}

/// Has the names in `folder` on the disk.
fn flushed(folder: Option<&std::path::Path>) -> std::io::Result<()> {
    folder.map_or(Ok(()), |folder| File::open(folder)?.sync_all())
}

/// A name for a claim of this program on what is kept at `path`: none that
/// is there. One before a restart may have had its number.
fn claim(path: &std::path::Path) -> PathBuf {
    static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    loop {
        let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let claim = path.with_extension(format!("{}.{n}.taken", std::process::id()));
        if !claim.exists() {
            return claim;
        }
    }
}

/// Whether the program `pid` that wrote what is at `path` still runs. After
/// a restart of the computer another may have its number: one that began
/// after it was written, on clocks that differ by a second.
fn runs(pid: i32, path: &std::path::Path) -> bool {
    let written = std::fs::metadata(path).and_then(|m| m.modified()).ok().and_then(|at| at.duration_since(std::time::UNIX_EPOCH).ok());
    crate::sys::process(pid).is_some_and(|process| written.is_none_or(|at| u128::from(process.started) <= at.as_micros() + 2_000_000))
}

/// What is kept for the conversation `session` of `agent`, and what chats
/// that ended before they kept again what they took of it had claimed:
/// each claimed under a name of this program's own, so that of two chats
/// that start together one takes it whole and the other none. The items,
/// and the claims, for [`let_go`] once the chat has them kept.
pub fn take(agent: &str, session: &str) -> (Vec<J>, Vec<PathBuf>) {
    let (mut items, mut claims) = (Vec::new(), Vec::new());
    let Some(path) = path(agent, session) else { return (items, claims) };
    let (Some(folder), Some(name)) = (path.parent(), path.file_stem().and_then(|n| n.to_str())) else { return (items, claims) };
    let mut found = vec![path.clone()];
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        // `<name>.<pid>.<n>.taken`, of a program that no longer runs.
        let file = entry.file_name();
        let middle = file.to_str().and_then(|f| f.strip_prefix(name)?.strip_prefix('.')?.strip_suffix(".taken"));
        let pid = middle.and_then(|m| m.split_once('.').filter(|(_, n)| n.parse::<u32>().is_ok())).and_then(|(pid, _)| pid.parse::<i32>().ok());
        if pid.is_some_and(|pid| !runs(pid, &entry.path())) {
            found.push(entry.path());
        }
    }
    for from in found {
        let claim = claim(&path);
        // Claimed now, whenever it was written: that is what `runs` goes by.
        let touched = std::fs::File::options().write(true).open(&from).and_then(|file| file.set_modified(std::time::SystemTime::now()));
        if touched.and_then(|()| std::fs::rename(&from, &claim)).is_ok() {
            items.extend(read(&claim));
            claims.push(claim);
        }
    }
    (items, claims)
}

/// The chat has kept what it took, in its journal or anew for the next:
/// its claims go.
pub fn let_go(claims: Vec<PathBuf>) {
    for claim in claims {
        let _ = std::fs::remove_file(claim);
    }
}

/// Lets go of what was kept for conversations not shown again for 30 days.
fn forget_old(folder: &std::path::Path) {
    let now = std::time::SystemTime::now();
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let old = entry.metadata().and_then(|m| m.modified()).is_ok_and(|at| now.duration_since(at).is_ok_and(|age| age > KEPT));
        if old {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
