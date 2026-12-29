//! A copy of a conversation of Pi's up to the end of a turn, for a chat that
//! goes on from it: a fork, a side question. Pi itself makes it, of a file it
//! is given (`pi --fork FILE`) and always of all that is in it. So it is
//! given one that ends there, which waits in the new chat's own folder until
//! Pi has its copy.
//!
//! The conversation's own file is only read. Another Pi may be writing it,
//! and one that is given it closes its last line where that is not finished
//! (`loadEntriesFromFile`, session-manager.js): in the middle of a row.

use super::file;
use crate::chat::drive::back::Fork;
use crate::chat::journal;
use crate::chat::js::J;
use crate::chat::talk::{self, Back, Copied};
use std::collections::HashMap;
use std::fs::File;
use std::io::{BufWriter, Read, Write};
use std::path::{Path, PathBuf};

/// Why a copy of a conversation of Pi's cannot begin where it was asked to.
pub const NO_ANSWER: &str = "Pi has no record of that answer on this computer.";
/// Why Pi cannot go back to before a message.
const NO_MESSAGE: &str = "Pi has no record of that message on this computer, so it cannot go back to it.";

/// How long before its turn, by the clock, a row may be of it.
const BEFORE: f64 = 60_000.0;
/// How long before the next turn began, by the clock, its message may be
/// written: the chat notes a turn once its message has gone.
const SOONER: f64 = 1_000.0;

/// A row of a conversation's file: the place of the one it follows, whether
/// it is a message of the person's, and with which words, or Moonship's own
/// (`Moved`), when it was written, and where its line is.
#[derive(Debug)]
struct Row {
    id: String,
    follows: Option<usize>,
    asks: bool,
    words: String,
    ours: bool,
    when: f64,
    line: (u64, usize),
}

/// The rows of a file, in the order they were written, each after the one it
/// follows; its first line says whose they are.
#[derive(Debug, Default)]
struct Rows {
    head: Option<(u64, usize)>,
    all: Vec<Row>,
    places: HashMap<String, usize>,
}

impl Rows {
    fn read(file: &mut impl Read) -> Rows {
        let mut rows = Rows::default();
        let mut partial = Vec::new();
        file::lines(file, 0, &mut partial, |at, line| {
            let Some(entry) = file::row(line) else { return };
            let line = (at, line.len());
            if entry.str("type") == Some("session") {
                rows.head.get_or_insert(line);
                return;
            }
            let Some(id) = entry.str("id").filter(|id| !id.is_empty()).map(str::to_owned) else { return };
            // As `file::Rows` has it: one that does not say follows the last.
            let follows = match entry.get("parentId") {
                Some(parent) => parent.as_str().and_then(|parent| rows.places.get(parent).copied()),
                None => rows.all.len().checked_sub(1),
            };
            let asks = entry.str("type") == Some("message") && entry.get("message").and_then(|message| message.str("role")) == Some("user");
            let words = entry.get("message").filter(|_| asks).map(|message| plain(&file::words(message.get("content")))).unwrap_or_default();
            let ours = entry.str("type") == Some("custom") && entry.str("customType") == Some("moonship");
            let when = entry.str("timestamp").and_then(super::super::claude::iso_ms).unwrap_or(0.0);
            rows.places.insert(id.clone(), rows.all.len());
            rows.all.push(Row { id, follows, asks, words, ours, when, line });
        });
        rows
    }

    /// The rows on the way to the one at `end`, from the first on.
    fn way(&self, end: usize) -> Vec<usize> {
        // Each follows one before it: the way ends.
        let mut way: Vec<usize> = std::iter::successors(Some(end), |&at| self.all[at].follows.filter(|&before| before < at)).collect();
        way.reverse();
        way
    }

    /// The row an item of the chat's is named by (`file::Said`): a message
    /// of the person's, or the turn it began. None for one the chat named.
    fn named(&self, item: &str) -> Option<usize> {
        item.strip_prefix("t-").or_else(|| item.strip_prefix("u-")).and_then(|id| self.places.get(id).copied())
    }

    /// The row the turn that `copied` ends with ends at; none where this file
    /// has nothing of it. `end` is where the conversation ends now, if the
    /// chat knows it better than the file.
    fn end_of(&self, copied: &Copied, end: Option<&str>) -> Option<usize> {
        let last = if let Some(next) = copied.after.as_deref().and_then(|next| self.named(next)) {
            self.all[next].follows?
        } else if let Some(began) = self.named(&copied.turn) {
            self.before_the_next(began, end)?
        } else {
            self.written_in(copied)?
        };
        // Where Moonship went back to it, that says nothing of the copy.
        self.way(last).into_iter().rev().find(|&at| !self.all[at].ours)
    }

    /// The last row before the next message of the person's after the turn
    /// row `began` begins: on the way to `end`, else to the last that comes of it.
    fn before_the_next(&self, began: usize, end: Option<&str>) -> Option<usize> {
        let told = end.and_then(|end| self.places.get(end)).map(|&end| self.way(end)).filter(|way| way.contains(&began));
        let way = told.or_else(|| {
            let mut comes = vec![false; self.all.len()];
            comes[began] = true;
            for at in began + 1..self.all.len() {
                comes[at] = self.all[at].follows.is_some_and(|before| before < at && comes[before]);
            }
            comes.iter().rposition(|&comes| comes).map(|end| self.way(end))
        })?;
        let from = way.iter().position(|&at| at == began)?;
        way[from..].iter().take_while(|&&at| at == began || !self.all[at].asks).last().copied()
    }

    /// The last row Pi wrote while the turn ran: a turn of the chat's own has
    /// no name in the file, and its times are of the same clock.
    fn written_in(&self, copied: &Copied) -> Option<usize> {
        let turn = copied.items.iter().find(|item| item.str("id") == Some(copied.turn.as_str()))?;
        let began = turn.num("began")?;
        // One the program lost has no end: until the next began.
        let (over, next) = match (turn.num("ms"), copied.until) {
            (Some(ms), _) => (began + ms, began + ms),
            (None, Some(until)) => (until, until - SOONER),
            (None, None) => (f64::MAX, f64::MAX),
        };
        let mut last = self.all.iter().rposition(|row| (began - BEFORE..=over).contains(&row.when))?;
        // The next message, where it went in the moment the turn ended.
        while self.all[last].asks && self.all[last].when >= next {
            last = self.all[last].follows?;
        }
        Some(last)
    }

    /// The message of the person's that began the turn `copied` ends with:
    /// the first Pi wrote since the turn before it was over.
    fn began(&self, copied: &Copied) -> Option<usize> {
        if let Some(named) = self.named(&copied.turn) {
            return Some(named).filter(|&at| self.all[at].asks);
        }
        let mut turns = copied.items.iter().filter(|item| item.str("kind") == Some("turn")).rev().skip_while(|turn| turn.str("id") != Some(copied.turn.as_str()));
        let began = turns.next()?.num("began")?;
        let before = turns.next().and_then(|turn| Some(turn.num("began")? + turn.num("ms")?)).filter(|over| *over <= began);
        let from = (began - SOONER).max(before.unwrap_or(f64::MIN));
        let last = self.written_in(copied)?;
        let its = |&at: &usize| (from..=self.all[last].when).contains(&self.all[at].when);
        self.way(last).into_iter().rev().take_while(its).filter(|&at| self.all[at].asks).last()
    }

    /// The message `id` of the chat's that was said into the turn which
    /// `copied` ends with (0.55): in the order Pi read them, each by its words.
    /// Behind those Pi may have more, of the files that went with it.
    fn said_into(&self, copied: &Copied, id: &str) -> Option<usize> {
        let began = self.began(copied)?;
        let way = self.way(self.written_in(copied)?);
        let from = way.iter().position(|&at| at == began)? + 1;
        let mut rows = way[from..].iter().copied().filter(|&at| self.all[at].asks);
        let said = copied.items.iter().filter(|item| item.str("kind") == Some("user") && item.str("turn") == Some(copied.turn.as_str()));
        for item in said {
            let words = plain(item.str("text").unwrap_or_default());
            let row = rows.clone().find(|&at| self.all[at].words.starts_with(&words));
            if item.str("id") == Some(id) {
                return row;
            }
            // One that Pi has no row of was not read.
            if let Some(row) = row {
                rows.find(|&at| at == row);
            }
        }
        None
    }
}

/// Words as two programs write them alike.
fn plain(words: &str) -> String {
    words.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The message that chat `chat` goes `back` to, by its name in Pi's file of
/// `session`, the conversation the chat goes on in: the one that began its
/// turn, or one that was said into it.
pub fn message(chat: &str, session: &str, back: &Back) -> Result<String, String> {
    let id = back.message.str("id").unwrap_or_default();
    let into = back.message.str("turn").is_some();
    let turn = if into { &back.previous } else { &back.turn };
    let copied = talk::up_to(chat, turn.as_deref().ok_or(NO_MESSAGE)?)?;
    // One Pi has yet to make its copy of is what waits for that.
    let path = waiting(chat).or_else(|| file_for(&copied.head, session));
    let rows = path.and_then(|path| File::open(path).ok()).map(|mut file| Rows::read(&mut file)).unwrap_or_default();
    let named = rows.named(id).filter(|&at| rows.all[at].asks);
    let found = named.or_else(|| if into { rows.said_into(&copied, id) } else { rows.began(&copied) });
    found.map(|at| rows.all[at].id.clone()).ok_or_else(|| NO_MESSAGE.into())
}

/// Pi's file of conversation `session`, by what the chat with `head` knows:
/// the file itself or one beside it (`file`, which the program told that has
/// the conversation), else where Pi keeps its own.
fn file_for(head: &J, session: &str) -> Option<PathBuf> {
    let told = head.get("file");
    let path = told.and_then(|told| told.str("path")).filter(|path| path.starts_with('/')).map(PathBuf::from);
    if told.and_then(|told| told.str("session")) == Some(session)
        && let Some(path) = path.as_ref().filter(|path| path.is_file())
    {
        return Some(path.clone());
    }
    path.and_then(|path| file::file_in(path.parent()?.to_owned(), session)).or_else(|| file::file_of(session, head.str("folder").unwrap_or_default()))
}

/// Where a copy ends: the conversation that has its last turn, the file that
/// is kept in, its rows, and the last of them that is the copy's.
struct Found {
    session: String,
    file: File,
    rows: Rows,
    end: usize,
}

impl Found {
    fn fork(&self) -> Fork {
        Fork { from: self.session.clone(), at: Some(self.rows.all[self.end].id.clone()), whole: false }
    }

    /// Writes what the copy is made of to `to`, for this user alone.
    fn write(&self, to: &Path) -> std::io::Result<()> {
        use std::os::unix::fs::{DirBuilderExt, FileExt, OpenOptionsExt};
        if let Some(folder) = to.parent() {
            std::fs::DirBuilder::new().recursive(true).mode(0o700).create(folder)?;
        }
        let mut copy = BufWriter::new(std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(to)?);
        let rows = self.rows.way(self.end).into_iter().map(|at| self.rows.all[at].line);
        let mut line = Vec::new();
        for (at, len) in self.rows.head.into_iter().chain(rows) {
            line.resize(len, 0);
            self.file.read_exact_at(&mut line, at)?;
            line.push(b'\n');
            copy.write_all(&line)?;
        }
        copy.flush()
    }
}

/// Looks for the last turn of `copied` where it was told, then in the other
/// conversations its chat named: a row keeps its name in each copy of it.
fn find(copied: &Copied) -> Result<Found, String> {
    let head = &copied.head;
    // A copy Pi has not made yet itself is what waits for that.
    let waits = Fork::of(head.get("fork")).and_then(|fork| Some((fork.from, waiting(head.str("chat")?)?)));
    let named = copied.within.as_deref().into_iter().chain(head.str("session")).chain(copied.sessions.iter().rev().map(String::as_str));
    let mut tried: Vec<&str> = Vec::new();
    for session in named.filter(|session| crate::resume::uuid(session)) {
        if !tried.contains(&session) {
            tried.push(session);
        }
    }
    for (session, path) in waits.into_iter().chain(tried.into_iter().filter_map(|session| Some((session.to_owned(), file_for(head, session)?)))) {
        let Ok(mut file) = File::open(&path) else { continue };
        let rows = Rows::read(&mut file);
        let told = head.get("file").filter(|told| told.str("session") == Some(session.as_str())).and_then(|told| told.str("end"));
        if let Some(end) = rows.end_of(copied, told).filter(|_| rows.head.is_some()) {
            return Ok(Found { session, file, rows, end });
        }
    }
    Err(NO_ANSWER.into())
}

/// Where Pi goes on from for a copy of `copied`.
pub fn place(copied: &Copied) -> Result<Fork, String> {
    find(copied).map(|found| found.fork())
}

/// Keeps for new chat `chat` what Pi makes its copy of `copied` of, as the
/// conversation is now: it may go on before Pi begins.
pub fn keep(copied: &Copied, chat: &str) -> Result<Fork, String> {
    let found = find(copied)?;
    let to = place_of(chat).ok_or("no state folder")?;
    found.write(&to).map_err(|e| {
        let _ = std::fs::remove_file(&to);
        format!("That conversation could not be copied ({e}).")
    })?;
    Ok(found.fork())
}

/// Keeps for chat `head` is of what Pi makes its copy of all its own
/// conversation of, as the chat goes on in another folder: up to where it
/// ends, or that of the copy it still has to make.
pub fn whole(head: &J) -> Result<Fork, String> {
    let (chat, session) = (head.str("chat").unwrap_or_default(), head.str("session").unwrap_or_default());
    let gone = || "Pi has no record of this conversation on this computer.".to_owned();
    let mut file = file_for(head, session).and_then(|path| File::open(path).ok()).ok_or_else(gone)?;
    let rows = Rows::read(&mut file);
    let told = head.get("file").filter(|told| told.str("session") == Some(session)).and_then(|told| told.str("end"));
    let end = told.and_then(|end| rows.places.get(end).copied()).or(rows.all.len().checked_sub(1)).filter(|_| rows.head.is_some()).ok_or_else(gone)?;
    let found = Found { session: session.to_owned(), file, rows, end };
    let to = place_of(chat).ok_or("no state folder")?;
    found.write(&to).map_err(|e| {
        let _ = std::fs::remove_file(&to);
        format!("That conversation could not be copied ({e}).")
    })?;
    Ok(found.fork())
}

/// How many messages of the person's Pi's conversation `session` has, begun
/// in `folder`; none where there is no such one.
pub fn asked(session: &str, folder: &str) -> Option<usize> {
    let mut file = File::open(file::file_of(session, folder)?).ok()?;
    Some(Rows::read(&mut file).all.iter().filter(|row| row.asks).count())
}

/// Chat `chat` does not go on in `folder` after all: the copy `session` that
/// Pi made there goes, where it has no more than the `had` messages it was
/// made with, and what it was made of.
pub fn unmade(chat: &str, session: &str, folder: &str, had: Option<usize>) {
    if let Some(copy) = file::file_of(session, folder).filter(|_| asked(session, folder) == had) {
        let _ = std::fs::remove_file(copy);
    }
    made(chat);
}

/// The copy `session` that Pi made in `folder` of the conversation `of`, which
/// goes on in `from`, is none any more: it goes, where nothing more was said in
/// it.
pub fn undone(session: &str, folder: &str, of: &str, from: &str) {
    let had = asked(of, from);
    if had.is_some() && asked(session, folder) == had && let Some(copy) = file::file_of(session, folder) {
        let _ = std::fs::remove_file(copy);
    }
}

fn place_of(chat: &str) -> Option<PathBuf> {
    journal::valid(chat).then(journal::folder)?.map(|folder| folder.join(chat).join("pi.jsonl"))
}

/// What chat `chat` begins with, where Pi has not made its copy of it yet.
pub fn waiting(chat: &str) -> Option<PathBuf> {
    place_of(chat).filter(|path| path.is_file())
}

/// Pi has its copy: what it was made of goes.
pub fn made(chat: &str) {
    if let Some(path) = place_of(chat) {
        let _ = std::fs::remove_file(path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OLD: &str = "0197a4c2-5b1e-7c3d-8e4f-a0b1c2d3e4f5";
    /// 2026-12-23T10:00:00Z.
    const TEN: f64 = 1_798_020_000_000.0;

    /// A row of Pi's: `id` after `follows`, `ms` past ten, the rest as `what`
    /// says: `user:…`, `said:…`, else a row of that type.
    fn row(id: &str, follows: &str, ms: u32, what: &str) -> String {
        let follows = if follows.is_empty() { "null".to_owned() } else { format!("\"{follows}\"") };
        let rest = match what.split_once(':') {
            Some(("user", words)) => format!(r#""type":"message","message":{{"role":"user","content":[{{"type":"text","text":"{words}"}}]}}"#),
            Some(("said", words)) => format!(r#""type":"message","message":{{"role":"assistant","content":[{{"type":"text","text":"{words}"}}],"stopReason":"stop"}}"#),
            Some(("ours", did)) => format!(r#""type":"custom","customType":"moonship","data":{{"did":"{did}"}}"#),
            _ => format!(r#""type":"{what}""#),
        };
        format!(r#"{{{rest},"id":"{id}","parentId":{follows},"timestamp":"2026-12-23T10:{:02}:{:02}.{:03}Z"}}"#, ms / 60_000, ms / 1000 % 60, ms % 1000)
    }

    fn folder(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("ms-pi-copy-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    /// The row a copy of `journal` up to `at` ends at, in a file with `rows`.
    fn ends(rows: &[String], journal: &[String], at: &str, end: Option<&str>) -> Option<String> {
        let file = format!("{{\"type\":\"session\",\"id\":\"{OLD}\"}}\n{}\n", rows.join("\n"));
        let rows = Rows::read(&mut file.as_bytes());
        let copied = talk::copied(journal.join("\n").as_bytes(), at).unwrap();
        rows.end_of(&copied, end).map(|at| rows.all[at].id.clone())
    }

    fn head() -> String {
        format!(r#"{{"chat":"9589f30a032635c2f587d6c0f2866404","agent":"pi","name":"Pi","folder":"/tmp/orbit","session":"{OLD}","version":"0.38.0","created":1}}"#)
    }

    /// A turn of a Terminal's, as `file::Said` names it by its rows, and one
    /// of a chat's own.
    fn there(n: u32, asked: &str, said: &str) -> [String; 3] {
        [
            format!(r#"{{"id":"u-{asked}","kind":"user","at":{},"text":"…","state":"sent","by":"Terminal"}}"#, n * 10),
            format!(r#"{{"id":"t-{asked}","kind":"turn","at":{},"began":1,"end":"done","ms":5}}"#, n * 10 + 1),
            format!(r#"{{"id":"r-{said}.0","kind":"text","at":{},"turn":"t-{asked}","text":"…"}}"#, n * 10 + 2),
        ]
    }

    fn own(n: u32, began: u32, ms: Option<u32>) -> [String; 3] {
        let (began, ended) = (TEN + f64::from(began), ms.map_or(r#""end":"unknown""#.to_owned(), |ms| format!(r#""end":"done","ms":{ms}"#)));
        [
            format!(r#"{{"id":"i{n}","kind":"user","at":{},"text":"…","key":"k{n}","state":"sent"}}"#, n * 10),
            format!(r#"{{"id":"i{n}t","kind":"turn","at":{},"began":{began},{ended}}}"#, n * 10 + 1),
            format!(r#"{{"id":"tx-ab12-{n}-0","kind":"text","at":{},"turn":"i{n}t","text":"…"}}"#, n * 10 + 2),
        ]
    }

    fn journal(turns: &[[String; 3]]) -> Vec<String> {
        std::iter::once(head()).chain(turns.concat()).collect()
    }

    #[test]
    fn a_copy_of_a_terminals_conversation_ends_before_the_message_after_its_answer() {
        let mut rows = vec![row("m0", "", 0, "model_change"), row("u1", "m0", 1, "user:one"), row("a1", "u1", 2, "said:One."), row("c1", "a1", 3, "compaction"), row("u2", "c1", 4, "user:two"), row("a2", "u2", 5, "said:Two."), row("s2", "a2", 6, "session_info")];
        let said = journal(&[there(1, "u1", "a1"), there(2, "u2", "a2")]);
        // What Pi did after the answer, up to the next message, is in it too.
        assert_eq!(ends(&rows, &said, "r-a1.0", None).as_deref(), Some("c1"));
        assert_eq!(ends(&rows, &said, "r-a2.0", None).as_deref(), Some("s2"));
        assert_eq!(ends(&rows, &said, "r-a2.0", Some("s2")).as_deref(), Some("s2"));
        // Asked while the next is written, which the chat has not read yet.
        rows.push(row("u3", "s2", 7, "user:three"));
        assert_eq!(ends(&rows, &said, "r-a2.0", Some("s2")).as_deref(), Some("s2"));
        assert_eq!(ends(&rows, &said, "r-a2.0", None).as_deref(), Some("s2"));
        // An answer Pi began by itself after it is none of it.
        rows.truncate(6);
        rows.push(row("a9", "a2", 9, "said:And this."));
        let mut woke = said.clone();
        woke.extend([r#"{"id":"t-a9","kind":"turn","at":40,"began":9,"end":"done","ms":1}"#.to_owned(), r#"{"id":"r-a9.0","kind":"text","at":41,"turn":"t-a9","text":"And this."}"#.to_owned()]);
        assert_eq!(ends(&rows, &woke, "r-a2.0", Some("a9")).as_deref(), Some("a2"));
    }

    /// Gone back in, a file has both ways: the copy has the one the chat
    /// shows, whichever was written last.
    #[test]
    fn a_copy_is_of_the_way_the_chat_shows_after_a_going_back() {
        let rows = [
            row("u1", "", 1, "user:one"),
            row("a1", "u1", 2, "said:One."),
            row("u2", "a1", 3, "user:two"),
            row("a2", "u2", 4, "said:Two."),
            row("b1", "a1", 5, "ours:back"),
            row("u3", "b1", 6, "user:other"),
            row("a3", "u3", 7, "said:Other."),
        ];
        // As Moonship went back, before anything was said, and after.
        assert_eq!(ends(&rows[..5], &journal(&[there(1, "u1", "a1")]), "r-a1.0", Some("b1")).as_deref(), Some("a1"));
        let on = journal(&[there(1, "u1", "a1"), there(2, "u3", "a3")]);
        assert_eq!(ends(&rows, &on, "r-a1.0", None).as_deref(), Some("a1"));
        assert_eq!(ends(&rows, &on, "r-a3.0", Some("a3")).as_deref(), Some("a3"));
        // With Pi's own /tree, of which the file has nothing yet: to the end
        // of the other way, to an earlier answer, into the middle of a turn.
        let was = journal(&[there(1, "u1", "a1"), there(2, "u2", "a2")]);
        for end in [Some("a2"), None] {
            assert_eq!(ends(&rows, &was, "r-a2.0", end).as_deref(), Some("a2"));
        }
        assert_eq!(ends(&rows[..4], &journal(&[there(1, "u1", "a1")]), "r-a1.0", Some("a1")).as_deref(), Some("a1"));
        assert_eq!(ends(&rows[..4], &journal(&[there(1, "u1", "a1")]), "r-a1.0", None).as_deref(), Some("a1"));
        let steps = [row("u1", "", 1, "user:one"), row("a1", "u1", 2, "said:First."), row("a2", "a1", 3, "said:Then.")];
        assert_eq!(ends(&steps, &journal(&[there(1, "u1", "a1")]), "r-a1.0", Some("a1")).as_deref(), Some("a1"));
    }

    /// A chat of Moonship's own has no names of Pi's for what it sent: what
    /// was written while a turn ran is the turn's.
    #[test]
    fn a_copy_of_a_chat_of_its_own_ends_with_what_was_written_while_its_turn_ran() {
        let rows = [
            row("u1", "", 1_005, "user:one"),
            row("a1", "u1", 3_000, "said:One."),
            row("m1", "a1", 5_000, "model_change"),
            row("u2", "m1", 9_004, "user:two"),
            // A message sent into the turn is no next one.
            row("u3", "u2", 9_500, "user:this too"),
            row("a2", "u3", 12_000, "said:Two."),
            row("u4", "a2", 12_010, "user:three"),
            row("a4", "u4", 13_000, "said:Three."),
        ];
        let said = journal(&[own(1, 1_000, Some(2_001)), own(2, 9_000, Some(3_010)), own(3, 12_010, Some(995))]);
        assert_eq!(ends(&rows, &said, "tx-ab12-1-0", None).as_deref(), Some("a1"));
        // The next went in the moment this one ended.
        assert_eq!(ends(&rows, &said, "tx-ab12-2-0", None).as_deref(), Some("a2"));
        assert_eq!(ends(&rows, &said, "i3t", None).as_deref(), Some("a4"));
        // One the program lost ends as the next begins, else with the file.
        let lost = journal(&[own(1, 1_000, None), own(2, 9_010, None)]);
        assert_eq!(ends(&rows[..5], &lost, "tx-ab12-1-0", None).as_deref(), Some("m1"));
        assert_eq!(ends(&rows, &lost, "tx-ab12-2-0", None).as_deref(), Some("a4"));
        // Nothing of it is there: none is guessed.
        assert_eq!(ends(&rows, &journal(&[own(1, 3_600_000, Some(5))]), "tx-ab12-1-0", None), None);
        // The clock was set back by an hour after the first.
        let back = [row("u1", "", 3_500_000, "user:one"), row("a1", "u1", 3_501_000, "said:One."), row("u2", "a1", 2_000, "user:two"), row("a2", "u2", 3_000, "said:Two.")];
        assert_eq!(ends(&back, &journal(&[own(1, 3_500_000, Some(1_000)), own(2, 2_000, Some(1_000))]), "tx-ab12-1-0", None).as_deref(), Some("a1"));
    }

    /// Going back stands before the message that began the turn: known by
    /// its name, or as the first Pi wrote since the turn before was over.
    #[test]
    fn a_turn_is_known_by_the_message_that_began_it() {
        let began = |rows: &[String], journal: &[String], turn: &str| {
            let rows = Rows::read(&mut rows.join("\n").as_bytes());
            rows.began(&talk::copied(journal.join("\n").as_bytes(), turn).unwrap()).map(|at| rows.all[at].id.clone())
        };
        let mut rows = vec![
            row("u1", "", 1_005, "user:one"),
            row("a1", "u1", 3_000, "said:One."),
            row("m1", "a1", 8_990, "model_change"),
            row("u2", "m1", 9_004, "user:two"),
            // One sent into the turn began none.
            row("u3", "u2", 9_500, "user:this too"),
            row("a2", "u3", 12_000, "said:Two."),
            // The next went in the moment this one ended.
            row("u4", "a2", 12_010, "user:three"),
            row("a4", "u4", 13_000, "said:Three."),
        ];
        let said = journal(&[own(1, 1_000, Some(2_001)), own(2, 9_000, Some(3_010)), own(3, 12_010, Some(995))]);
        for (turn, message) in [("i1t", "u1"), ("i2t", "u2"), ("i3t", "u4")] {
            assert_eq!(began(&rows, &said, turn).as_deref(), Some(message), "{turn}");
        }
        // One that failed before Pi wrote it has none, though others are near.
        assert_eq!(began(&rows, &journal(&[own(1, 3_600_000, Some(5))]), "i1t"), None);
        assert_eq!(began(&rows, &journal(&[own(1, 1_000, Some(2_001)), own(2, 5_000, Some(10))]), "i2t"), None);
        // On the way the chat shows: what was gone back from is none of it.
        rows.extend([row("u5", "m1", 15_005, "user:other"), row("a5", "u5", 16_000, "said:Other.")]);
        assert_eq!(began(&rows, &journal(&[own(1, 1_000, Some(2_001)), own(2, 15_000, Some(1_005))]), "i2t").as_deref(), Some("u5"));
        // One said into a turn is the first of those left whose words it has:
        // behind them Pi may write more, and another program sent one too.
        let mut into = journal(&[own(1, 1_000, Some(2_001)), own(2, 9_000, Some(3_010))]);
        let words = |id: &str, at: u32, text: &str| format!(r#"{{"id":"{id}","kind":"user","at":{at},"turn":"i2t","text":"{text}","key":"{id}","state":"sent"}}"#);
        into.extend([words("m1", 23, "and this"), words("m2", 24, "never read"), words("m3", 25, "and  this")]);
        let more = [row("u2", "", 9_004, "user:two"), row("p1", "u2", 9_100, "user:from an extension"), row("p2", "p1", 9_200, r"user:and this\n[picture]"), row("a2", "p2", 9_300, "said:Hm."), row("p3", "a2", 9_400, "user:and this"), row("a3", "p3", 12_000, "said:Two.")];
        let read = Rows::read(&mut more.join("\n").as_bytes());
        let copied = talk::copied(into.join("\n").as_bytes(), "i2t").unwrap();
        assert_eq!(["m1", "m2", "m3", "i2"].map(|id| read.said_into(&copied, id).map(|at| read.all[at].id.as_str())), [Some("p2"), None, Some("p3"), None]);
        // Typed in its Terminal. What Pi said by itself has no message.
        assert_eq!(began(&rows, &journal(&[there(1, "u1", "a1"), there(2, "u2", "a2")]), "t-u2").as_deref(), Some("u2"));
        assert_eq!(began(&rows, &journal(&[there(1, "a1", "a1")]), "t-a1"), None);
    }

    #[test]
    fn what_pi_copies_has_the_way_to_the_answer_alone_and_the_file_it_comes_from_stays_as_it_is() {
        let folder = folder("files");
        // Whoever runs that Pi keeps its files elsewhere, and it writes one now.
        let path = folder.join(format!("2026-12-23T10-00-00-000Z_{OLD}.jsonl"));
        let head_row = format!(r#"{{"type":"session","version":3,"id":"{OLD}","cwd":"/tmp/orbit"}}"#);
        let rows = [row("u1", "", 1, "user:şekil"), row("a1", "u1", 2, "said:One."), row("u2", "a1", 3, "user:two"), row("a2", "u2", 4, "said:Two."), row("u3", "a1", 5, "user:three"), row("a3", "u3", 6, "said:Three.")];
        let whole = format!("{head_row}\n{}\n{{\"type\":\"message\",\"id\":\"half", rows.join("\n"));
        std::fs::write(&path, &whole).unwrap();
        let mut said = journal(&[there(1, "u1", "a1"), there(2, "u3", "a3")]);
        said.push(format!(r#"{{"file":{{"session":"{OLD}","path":"{}","end":"a3"}}}}"#, path.display()));
        let copied = talk::copied(said.join("\n").as_bytes(), "r-a3.0").unwrap();
        let found = find(&copied).unwrap();
        assert_eq!(found.fork(), Fork { from: OLD.into(), at: Some("a3".into()), whole: false });
        let to = folder.join("new/pi.jsonl");
        found.write(&to).unwrap();
        assert_eq!(std::fs::read_to_string(&to).unwrap(), [&head_row, &rows[0], &rows[1], &rows[4], &rows[5]].map(|line| format!("{line}\n")).concat());
        assert_eq!(std::os::unix::fs::PermissionsExt::mode(&std::fs::metadata(&to).unwrap().permissions()) & 0o777, 0o600);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), whole);
        // One of before, beside it, and none anywhere.
        let gone = |session: &str| talk::copied(said.join("\n").replace(OLD, session).as_bytes(), "r-a3.0").and_then(|copied| place(&copied));
        assert!(gone(OLD).is_ok());
        assert_eq!(gone("0197a4c2-5b1e-7c3d-8e4f-000000000000").unwrap_err(), NO_ANSWER);
        std::fs::write(&path, format!("{head_row}\n{}\n", rows[0])).unwrap();
        assert_eq!(gone(OLD).unwrap_err(), NO_ANSWER);
        let _ = std::fs::remove_dir_all(folder);
    }
}
