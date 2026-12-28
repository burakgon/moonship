//! What is in a ZIP that goes with a message (0.53): the names of its files,
//! read from the list at its end. Nothing of it is unpacked.

use super::named::in_time;
use super::text::as_is;
use std::io::{Read, Seek, SeekFrom};

/// So many names are said, and so much of the list is read for them.
const SAID: usize = 12;
const LIST: u64 = 4 << 20;
/// The end of a ZIP, without and with the longest remark behind it.
const END: usize = 22;
const TAIL: u64 = 22 + 0xffff;

/// The files a ZIP says it has: the names of the first, and how many.
#[derive(Debug, PartialEq)]
struct Packed {
    names: Vec<String>,
    count: usize,
}

fn number(bytes: &[u8], at: usize, long: usize) -> Option<u64> {
    let bytes = bytes.get(at..at + long)?;
    Some(bytes.iter().rev().fold(0, |all, byte| all << 8 | u64::from(*byte)))
}

/// Where the list of a ZIP is and how long, by what stands at its end.
fn list_of(tail: &[u8]) -> Option<(u64, u64)> {
    let at = (0..=tail.len().checked_sub(END)?).rev().find(|&at| tail[at..].starts_with(b"PK\x05\x06"))?;
    let (long, from) = (number(tail, at + 12, 4)?, number(tail, at + 16, 4)?);
    (from != 0xffff_ffff).then_some((from, long))
}

/// The names in that list. Folders are none of them.
fn names_in(list: &[u8]) -> Packed {
    let (mut packed, mut at) = (Packed { names: Vec::new(), count: 0 }, 0);
    while list.get(at..).is_some_and(|rest| rest.starts_with(b"PK\x01\x02")) {
        let long = |of: usize| number(list, at + of, 2).unwrap_or(0) as usize;
        let (name, beside) = (long(28), long(30) + long(32));
        let Some(name) = list.get(at + 46..at + 46 + name) else { break };
        at += 46 + name.len() + beside;
        // What the Finder puts beside each file of its own is none of its.
        if name.ends_with(b"/") || name.starts_with(b"__MACOSX/") {
            continue;
        }
        packed.count += 1;
        if packed.names.len() < SAID {
            packed.names.push(as_is(&String::from_utf8_lossy(name)));
        }
    }
    packed
}

fn read(path: &str) -> Option<Packed> {
    let mut file = std::fs::File::open(path).ok()?;
    let size = file.metadata().ok().filter(|meta| meta.is_file())?.len();
    file.seek(SeekFrom::Start(size.saturating_sub(TAIL))).ok()?;
    let mut tail = Vec::new();
    (&mut file).take(TAIL).read_to_end(&mut tail).ok()?;
    let (from, long) = list_of(&tail)?;
    file.seek(SeekFrom::Start(from)).ok()?;
    let mut list = Vec::new();
    file.take(long.min(LIST)).read_to_end(&mut list).ok()?;
    Some(names_in(&list)).filter(|packed| packed.count > 0)
}

/// What is said of the ZIP at `path` to who points at it; none where it is no
/// such file, or cannot be read in a moment.
pub(super) fn says(path: &str) -> Option<String> {
    let kind = path.rsplit_once('.')?.1;
    if !kind.eq_ignore_ascii_case("zip") {
        return None;
    }
    let path = path.to_owned();
    let packed = in_time(move || read(&path))??;
    let left = packed.count - packed.names.len();
    let more = if left > 0 { format!("\nand {left} more") } else { String::new() };
    Some(format!("{} in it:\n{}{more}", if packed.count == 1 { "1 file".to_owned() } else { format!("{} files", packed.count) }, packed.names.join("\n")))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A ZIP of empty files, as its format has them.
    fn zip(names: &[&str], remark: &str) -> Vec<u8> {
        let mut whole = b"what was packed".to_vec();
        let from = whole.len() as u32;
        for name in names {
            whole.extend(b"PK\x01\x02");
            whole.extend([0; 24]);
            whole.extend((name.len() as u16).to_le_bytes());
            whole.extend(3u16.to_le_bytes());
            whole.extend([0; 14]);
            whole.extend(name.as_bytes());
            whole.extend(b"xyz");
        }
        let long = whole.len() as u32 - from;
        whole.extend(b"PK\x05\x06");
        whole.extend([0; 8]);
        whole.extend(long.to_le_bytes());
        whole.extend(from.to_le_bytes());
        whole.extend((remark.len() as u16).to_le_bytes());
        whole.extend(remark.as_bytes());
        whole
    }

    #[test]
    fn a_zip_says_the_names_of_its_files() {
        let folder = std::env::temp_dir().join(format!("moonship-packed-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let at = |name: &str, bytes: &[u8]| {
            let path = folder.join(name);
            std::fs::write(&path, bytes).unwrap();
            path.display().to_string()
        };
        let some = at("orbit.zip", &zip(&["src/", "src/feed.rs", "ölçüm.txt", "__MACOSX/src/._feed.rs"], "a remark"));
        assert_eq!(says(&some).as_deref(), Some("2 files in it:\nsrc/feed.rs\nölçüm.txt"));
        let names: Vec<String> = (0..20).map(|n| format!("{n}.txt")).collect();
        let many = says(&at("many.ZIP", &zip(&names.iter().map(String::as_str).collect::<Vec<_>>(), ""))).unwrap();
        assert!(many.starts_with("20 files in it:\n0.txt\n") && many.ends_with("\n11.txt\nand 8 more"), "{many}");
        for (name, bytes) in [("none.zip", &zip(&[], "")[..]), ("broken.zip", b"PK\x05\x06"), ("empty.zip", b""), ("notes.txt", b"words")] {
            assert_eq!(says(&at(name, bytes)), None, "{name}");
        }
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
