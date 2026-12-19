//! A file too large to edit, read in parts by the window: where its lines
//! are, as marks about 64 KB apart, and where a word is in it. Both read
//! the file once from its start on the Core's own thread, within a time.
//!
//! A mark is the start of a line at least 64 KB after the mark before; a
//! line longer than that has a mark of its own every 64 KB, at the start of
//! a character. A window lays rows out from a mark, so a row never spans
//! one, and from any mark it lays out the same rows.
use super::{Info, Issue, Result};
use crate::wire::{Reader, Writer};
use std::cell::RefCell;
use std::fs::File;
use std::os::unix::fs::FileExt;
use std::sync::{Arc, atomic::{AtomicBool, Ordering}};
use std::time::{Duration, Instant};

thread_local! {
    /// What stops a scan on this thread once a newer one is wanted: given
    /// by a window that reads its own computer's files on the thread.
    static STOP: RefCell<Option<Arc<AtomicBool>>> = const { RefCell::new(None) };
}

/// Does `f` on this thread with scans stopped once `stop` is set.
pub fn stopping<T>(stop: Arc<AtomicBool>, f: impl FnOnce() -> T) -> T {
    STOP.with(|s| *s.borrow_mut() = Some(stop));
    let out = f();
    STOP.with(|s| *s.borrow_mut() = None);
    out
}

fn stopped() -> bool {
    STOP.with(|s| s.borrow().as_ref().is_some_and(|stop| stop.load(Ordering::Relaxed)))
}

/// The largest file read this way.
pub const MOST_SIZE: u64 = 2 << 30;
/// How far apart marks are, at the least.
pub const SPAN: u64 = 64 << 10;
/// The most marks a file of `MOST_SIZE` has, and some to spare.
const MOST_MARKS: usize = (MOST_SIZE / SPAN) as usize + 16;
/// The most matches one look for a word gives.
pub const FIND_MOST: u32 = 10_000;
/// The longest word looked for.
pub const FIND_LONGEST: usize = 1024;
const CHUNK: usize = 1 << 20;
const LINES_TIME: Duration = Duration::from_secs(30);
const FIND_TIME: Duration = Duration::from_secs(8);

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Mark {
    /// Its byte in the file.
    pub at: u64,
    /// The line it is in, from 0.
    pub line: u64,
    /// It is where its line starts.
    pub start: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Lines {
    pub info: Info,
    /// How many lines: one more than the line ends.
    pub count: u64,
    pub marks: Vec<Mark>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Found {
    pub info: Info,
    /// Where each match starts, in order.
    pub hits: Vec<u64>,
    /// How far it looked.
    pub reached: u64,
    /// It looked to the end: there are no more.
    pub done: bool,
}

/// Reads `want` bytes at `at`, fewer at the end of the file.
fn read(file: &File, at: u64, buffer: &mut [u8]) -> Result<usize> {
    let mut got = 0;
    while got < buffer.len() {
        match file.read_at(&mut buffer[got..], at + got as u64) {
            Ok(0) => break,
            Ok(n) => got += n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) => return Err(Issue::Access),
        }
    }
    Ok(got)
}

/// The lines of `file`, as `info` says it is, from mark `from`: its start,
/// or the last mark of a file that only grew since. From a mark, the marks
/// after it are those a count from the start finds.
pub fn lines(file: &File, info: Info, from: Mark) -> Result<Lines> {
    lines_within(file, info, from, LINES_TIME)
}

/// Whether `from` can be a mark of `file`: where a line starts, or within
/// one at the start of a character.
fn a_mark(file: &File, info: &Info, from: Mark) -> Result<bool> {
    if from.at == 0 {
        return Ok(from.line == 0 && from.start);
    }
    if from.at >= info.size {
        return Ok(false);
    }
    let mut two = [0u8; 2];
    let got = read(file, from.at - 1, &mut two)?;
    Ok(got == 2 && (two[0] == b'\n') == from.start && two[1] & 0xc0 != 0x80)
}

fn lines_within(file: &File, info: Info, from: Mark, time: Duration) -> Result<Lines> {
    if info.size > MOST_SIZE {
        return Err(Issue::Large);
    }
    // Not a mark of this file as it is: it is another than it was.
    if !a_mark(file, &info, from)? {
        return Err(Issue::Changed);
    }
    let began = Instant::now();
    let mut marks = vec![from];
    let (mut line, mut last) = (from.line, from.at);
    let mut next_mid = from.at + SPAN;
    let mut buffer = vec![0u8; CHUNK];
    let mut base = from.at;
    while base < info.size {
        if began.elapsed() > time {
            return Err(Issue::Slow);
        }
        // Stopped for a newer one: asked again later, if still wanted.
        if stopped() {
            return Err(Issue::Busy);
        }
        let got = read(file, base, &mut buffer[..CHUNK.min((info.size - base) as usize)])?;
        if got == 0 {
            break;
        }
        let chunk = &buffer[..got];
        let mut i = 0;
        while i < got {
            let end = chunk[i..].iter().position(|&b| b == b'\n').map_or(got, |n| i + n);
            // Within a long line, a mark every 64 KB at a character's start.
            while next_mid < base + end as u64 && next_mid >= base + i as u64 {
                let mut p = (next_mid - base) as usize;
                while p < end && chunk[p] & 0xc0 == 0x80 {
                    p += 1;
                }
                if p >= end {
                    next_mid = base + end as u64;
                    break;
                }
                let at = base + p as u64;
                marks.push(Mark { at, line, start: false });
                last = at;
                next_mid = at + SPAN;
            }
            if end == got {
                break;
            }
            line += 1;
            let line_start = base + end as u64 + 1;
            next_mid = line_start + SPAN;
            if line_start - last >= SPAN && line_start < info.size {
                marks.push(Mark { at: line_start, line, start: true });
                last = line_start;
            }
            i = end + 1;
        }
        base += got as u64;
    }
    if marks.len() > MOST_MARKS {
        return Err(Issue::Large);
    }
    Ok(Lines { info, count: line + 1, marks })
}

/// Where `query` is in `file` from `from`, letters of either case alike,
/// up to `most` matches.
pub fn find(file: &File, info: Info, query: &str, from: u64, most: u32) -> Result<Found> {
    find_within(file, info, query, from, most, FIND_TIME)
}

fn find_within(file: &File, info: Info, query: &str, from: u64, most: u32, time: Duration) -> Result<Found> {
    let q: Vec<u8> = query.bytes().map(|b| b.to_ascii_lowercase()).collect();
    if q.is_empty() || q.len() > FIND_LONGEST || info.size > MOST_SIZE {
        return Err(Issue::Changed);
    }
    let began = Instant::now();
    let mut hits = vec![];
    let mut buffer = vec![0u8; CHUNK + q.len()];
    let mut base = from.min(info.size);
    // Matches never overlap, also across chunks.
    let mut after = base;
    while base < info.size {
        if began.elapsed() > time || stopped() {
            return Ok(Found { info, hits, reached: base, done: false });
        }
        let want = (CHUNK + q.len() - 1).min((info.size - base) as usize);
        let got = read(file, base, &mut buffer[..want])?;
        if got < q.len() {
            break;
        }
        let chunk = &buffer[..got];
        // A match starts within this chunk's own part; the bytes after it
        // are there for a match that runs over.
        let own = if base + got as u64 >= info.size { got - q.len() + 1 } else { got.min(CHUNK) };
        let mut i = after.saturating_sub(base) as usize;
        while i < own {
            let Some(n) = chunk[i..own].iter().position(|b| b.to_ascii_lowercase() == q[0]) else { break };
            let at = i + n;
            if chunk.get(at..at + q.len()).is_some_and(|s| s.iter().zip(&q).all(|(a, b)| a.to_ascii_lowercase() == *b)) {
                hits.push(base + at as u64);
                after = base + (at + q.len()) as u64;
                if hits.len() >= most as usize {
                    return Ok(Found { info, hits, reached: base + at as u64 + 1, done: false });
                }
                i = at + q.len();
            } else {
                i = at + 1;
            }
        }
        if got < want {
            break;
        }
        base += own as u64;
    }
    Ok(Found { reached: info.size, info, hits, done: true })
}

impl Lines {
    pub(super) fn write(&self, w: &mut Writer) {
        w.u64(self.count).u32(self.marks.len() as u32);
        for m in &self.marks {
            w.u64(m.at).u64(m.line).u32(u32::from(m.start));
        }
    }
    /// What a Core sent, if it holds together: marks in order, within the
    /// file, the first the one asked from.
    pub(super) fn read(r: &mut Reader<'_>, info: Info, from: Mark) -> Option<Lines> {
        let count = r.u64()?;
        let n = r.u32()? as usize;
        if n == 0 || n > MOST_MARKS || n > r.0.len() / 20 || info.size > MOST_SIZE {
            return None;
        }
        let mut marks: Vec<Mark> = Vec::with_capacity(n);
        for _ in 0..n {
            let m = Mark { at: r.u64()?, line: r.u64()?, start: match r.u32()? {
                0 => false,
                1 => true,
                _ => return None,
            } };
            let fits = match marks.last() {
                None => m == from,
                Some(p) => m.at > p.at && m.at < info.size && m.line >= p.line && m.line < count && (m.line > p.line || !m.start),
            };
            if !fits {
                return None;
            }
            marks.push(m);
        }
        (count >= 1).then_some(Lines { info, count, marks })
    }
}

impl Found {
    pub(super) fn write(&self, w: &mut Writer) {
        w.u64(self.reached).u32(u32::from(self.done)).u32(self.hits.len() as u32);
        for h in &self.hits {
            w.u64(*h);
        }
    }
    pub(super) fn read(r: &mut Reader<'_>, info: Info, from: u64, most: u32) -> Option<Found> {
        let reached = r.u64()?;
        let done = match r.u32()? {
            0 => false,
            1 => true,
            _ => return None,
        };
        let n = r.u32()? as usize;
        if n > most as usize || n > r.0.len() / 8 || reached > info.size {
            return None;
        }
        let mut hits: Vec<u64> = Vec::with_capacity(n);
        for _ in 0..n {
            let h = r.u64()?;
            if h < from || h >= info.size || hits.last().is_some_and(|&p| h <= p) {
                return None;
            }
            hits.push(h);
        }
        Some(Found { info, hits, reached, done })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn info(file: &File) -> Info {
        Info::of(&file.metadata().unwrap())
    }

    #[test]
    fn marks_find_every_line_and_split_a_long_one_at_characters() {
        let dir = std::env::temp_dir().join(format!("ms-large-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("big.log");
        let mut text = String::new();
        for n in 0..20_000 {
            text.push_str(&format!("line {n} of the log\n"));
        }
        // A line of 300 KB of two-byte letters: its marks fall on letters.
        text.push_str(&"ğ".repeat(150_000));
        text.push('\n');
        text.push_str("last");
        std::fs::write(&path, &text).unwrap();
        let file = File::open(&path).unwrap();
        let start = Mark { at: 0, line: 0, start: true };
        let lines = lines(&file, info(&file), start).unwrap();
        assert_eq!(lines.count, text.split('\n').count() as u64);
        for w in lines.marks.windows(2) {
            assert!(w[1].at - w[0].at >= SPAN && w[1].at - w[0].at < 2 * SPAN + 8, "{w:?}");
        }
        for m in &lines.marks {
            let before = &text.as_bytes()[..m.at as usize];
            assert!(text.is_char_boundary(m.at as usize));
            assert_eq!(m.line, before.iter().filter(|&&b| b == b'\n').count() as u64);
            assert_eq!(m.start, m.at == 0 || before.last() == Some(&b'\n'));
        }
        assert!(lines.marks.iter().any(|m| !m.start));
        let mut w = Writer::default();
        lines.write(w.tag(0));
        let bytes = w.finish();
        // After the length and tag a writer puts first.
        assert_eq!(Lines::read(&mut Reader(&bytes[5..]), info(&file), start), Some(lines.clone()));
        // Rubbish, and marks out of order, are refused.
        assert_eq!(Lines::read(&mut Reader(&bytes[5..bytes.len() / 2]), info(&file), start), None);
        let mut swapped = lines.clone();
        swapped.marks.swap(1, 2);
        let mut w = Writer::default();
        swapped.write(w.tag(0));
        assert_eq!(Lines::read(&mut Reader(&w.finish()[5..]), info(&file), start), None);
        // From any mark, the marks after it are those counted from the start.
        for from in [lines.marks[3], *lines.marks.iter().rfind(|m| !m.start).unwrap(), *lines.marks.last().unwrap()] {
            let on = super::lines(&file, info(&file), from).unwrap();
            assert_eq!((on.count, on.marks.as_slice()), (lines.count, &lines.marks[lines.marks.iter().position(|m| *m == from).unwrap()..]));
        }
        // A mark that is not one of this file says the file is another.
        let wrong = Mark { at: lines.marks[3].at + 1, ..lines.marks[3] };
        assert_eq!(super::lines(&file, info(&file), wrong), Err(Issue::Changed));

        // A word is found in each chunk and across chunks, of either case.
        let found = find(&file, info(&file), "OF THE log\nline 19999", 0, FIND_MOST).unwrap();
        assert_eq!(found.hits, [text.find("of the log\nline 19999").unwrap() as u64]);
        assert!(found.done);
        let some = find(&file, info(&file), "line", 0, 7).unwrap();
        assert_eq!((some.hits.len(), some.done), (7, false));
        let later = find(&file, info(&file), "line", some.reached, FIND_MOST).unwrap();
        let rest = find(&file, info(&file), "line", later.reached, FIND_MOST).unwrap();
        assert_eq!((later.hits.len(), later.done, rest.done), (FIND_MOST as usize, false, true));
        assert_eq!(some.hits.len() + later.hits.len() + rest.hits.len(), 20_000);
        assert!(later.hits[0] > some.hits[6] && rest.hits[0] > later.hits[9_999]);
        let slow = find_within(&file, info(&file), "nowhere", 0, FIND_MOST, Duration::ZERO).unwrap();
        assert!(!slow.done && slow.hits.is_empty());
        assert_eq!(lines_within(&file, info(&file), start, Duration::ZERO).map(|_| ()), Err(Issue::Slow));

        // The file shrinks under the window: what was told stays as it was,
        // and the file says what it is now.
        let before = info(&file);
        let short = std::fs::OpenOptions::new().write(true).truncate(true).open(&path).unwrap();
        drop(short);
        let mut f = std::fs::OpenOptions::new().append(true).open(&path).unwrap();
        f.write_all(b"one\ntwo").unwrap();
        let file = File::open(&path).unwrap();
        assert_ne!(info(&file).stamp, before.stamp);
        assert_eq!(super::lines(&file, info(&file), start).unwrap().count, 2);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
