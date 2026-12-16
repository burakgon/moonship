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
use std::io::{self, Read, Seek, Write};
use std::os::unix::fs::{FileExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

/// Where conversations are kept: beside the restore file, which tests
/// move with `MOONSHIP_RESTORE`.
pub fn folder() -> Option<PathBuf> {
    Some(crate::restore::path()?.parent()?.join("chats"))
}

pub fn path(chat: &str) -> Option<PathBuf> {
    Some(folder()?.join(format!("{chat}.jsonl")))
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
}

impl Journal {
    /// A new journal whose first line is `head`.
    pub fn create(path: &Path, head: &J) -> io::Result<Journal> {
        if let Some(parent) = path.parent() {
            use std::os::unix::fs::DirBuilderExt;
            std::fs::DirBuilder::new().recursive(true).mode(0o700).create(parent)?;
        }
        let file = OpenOptions::new().create_new(true).read(true).append(true).mode(0o600).open(path)?;
        let mut journal = Journal { file, end: 0 };
        journal.append(&head.text(), true)?;
        Ok(journal)
    }

    /// The journal at `path`, its head with every later change to it, and
    /// where each item's last line is, in the order the file has them.
    pub fn open(path: &Path) -> io::Result<(Journal, J, Vec<Seen>)> {
        let mut file = OpenOptions::new().read(true).append(true).open(path)?;
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes)?;
        // A line the last program did not finish writing is no line.
        let whole = bytes.iter().rposition(|&b| b == b'\n').map_or(0, |at| at + 1);
        if whole < bytes.len() {
            file.set_len(whole as u64)?;
            file.seek(io::SeekFrom::End(0))?;
        }
        let mut head = None;
        let mut seen: Vec<Seen> = Vec::new();
        let mut places = std::collections::HashMap::new();
        let mut at = 0;
        for line in bytes[..whole].split(|&b| b == b'\n') {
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
        let head = head.ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "a chat's journal begins with its head"))?;
        Ok((Journal { file, end: whole as u64 }, head, seen))
    }

    /// Adds a line, and with `sync` makes sure it is on the disk before
    /// going on: where it starts and how long it is.
    pub fn append(&mut self, line: &str, sync: bool) -> io::Result<(u64, u32)> {
        let mut bytes = Vec::with_capacity(line.len() + 1);
        bytes.extend_from_slice(line.as_bytes());
        bytes.push(b'\n');
        self.file.write_all(&bytes)?;
        if sync {
            self.file.sync_data()?;
        }
        let place = (self.end, line.len() as u32);
        self.end += bytes.len() as u64;
        Ok(place)
    }

    /// The item whose line is at `place`.
    pub fn read(&self, place: (u64, u32)) -> Option<J> {
        let mut bytes = vec![0; place.1 as usize];
        self.file.read_exact_at(&mut bytes, place.0).ok()?;
        J::parse(std::str::from_utf8(&bytes).ok()?)
    }
}

enum Line {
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
