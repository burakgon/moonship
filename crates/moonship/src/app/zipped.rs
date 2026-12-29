//! What a ZIP holds, by the names of its files: read from the list at its end,
//! with nothing unpacked, for who looks at one before it goes to an agent.

use super::text_field::visible;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

/// The end of a ZIP at its longest, with the words it may close with, the
/// list of what is in it, and how many of its files are named.
const END: u64 = 22 + 65_535;
const LIST: u64 = 16 << 20;
const NAMED: usize = 5_000;

const CLOSES: [u8; 4] = [b'P', b'K', 5, 6];
const CLOSES_WIDE: [u8; 4] = [b'P', b'K', 6, 6];
const LEADS_WIDE: [u8; 4] = [b'P', b'K', 6, 7];
const LISTS: [u8; 4] = [b'P', b'K', 1, 2];

fn number(bytes: &[u8], at: usize, long: usize) -> Option<u64> {
    let bytes = bytes.get(at..at + long)?;
    Some(bytes.iter().rev().fold(0, |sum, byte| sum << 8 | u64::from(*byte)))
}

/// Where the list of a ZIP is, how long it is and how many files it says: from
/// `end`, the last of the file, which begins at `from`. None of what is no ZIP.
fn list_at(file: &mut File, end: &[u8], from: u64) -> Option<(u64, u64, u64)> {
    let closes = (0..=end.len().checked_sub(22)?).rev().find(|at| end[*at..].starts_with(&CLOSES) && number(end, at + 20, 2) == Some((end.len() - at - 22) as u64))?;
    let short = (number(end, closes + 16, 4)?, number(end, closes + 12, 4)?, number(end, closes + 10, 2)?);
    if short.0 != u64::from(u32::MAX) && short.1 != u64::from(u32::MAX) && short.2 != u64::from(u16::MAX) {
        return Some(short);
    }
    // One too large for those numbers has them in a part of its own, which the
    // lines before this one lead to.
    let leads = closes.checked_sub(20).filter(|at| end[*at..].starts_with(&LEADS_WIDE)).and_then(|at| number(end, at + 8, 8));
    let Some(at) = leads.filter(|at| *at < from + closes as u64) else { return Some(short) };
    let mut wide = [0; 56];
    file.seek(SeekFrom::Start(at)).ok()?;
    file.read_exact(&mut wide).ok()?;
    wide.starts_with(&CLOSES_WIDE).then_some(())?;
    Some((number(&wide, 48, 8)?, number(&wide, 40, 8)?, number(&wide, 32, 8)?))
}

/// The files of the ZIP at `path`, each with how large it is unpacked, and how
/// many there are in all. None of what is no ZIP, or is a broken one.
fn files_of(path: &Path) -> Option<(Vec<(String, u64)>, u64)> {
    let mut file = File::open(path).ok()?;
    let long = file.metadata().ok()?.len();
    let from = long.saturating_sub(END);
    let mut end = Vec::new();
    file.seek(SeekFrom::Start(from)).ok()?;
    (&mut file).take(END).read_to_end(&mut end).ok()?;
    let (at, size, count) = list_at(&mut file, &end, from)?;
    let mut list = Vec::new();
    file.seek(SeekFrom::Start(at)).ok()?;
    (&mut file).take(size.min(LIST)).read_to_end(&mut list).ok()?;
    let (mut files, mut rest) = (Vec::new(), &list[..]);
    while files.len() < NAMED && rest.starts_with(&LISTS) {
        let parts = [28, 30, 32].map(|at| number(rest, at, 2).unwrap_or(0) as usize);
        let Some(name) = rest.get(46..46 + parts[0]) else { break };
        files.push((visible(&String::from_utf8_lossy(name)), number(rest, 24, 4)?));
        let Some(next) = rest.get(46 + parts.iter().sum::<usize>()..) else { break };
        rest = next;
    }
    (count == 0 || !files.is_empty()).then_some((files, count))
}

/// What the ZIP at `path` holds, as a text: how many files, and each by its
/// name with its size. None of what is no ZIP.
pub fn told(path: &Path) -> Option<String> {
    let (files, count) = files_of(path)?;
    let own = files.iter().filter(|(name, _)| !name.ends_with('/'));
    let (many, size) = own.clone().fold((0u64, 0u64), |(many, size), (_, bytes)| (many + 1, size.saturating_add(*bytes)));
    let name = path.file_name().map(|name| visible(&name.to_string_lossy())).unwrap_or_default();
    let more = count.saturating_sub(files.len() as u64);
    let many = many + more;
    let mut text = format!("{name}: {}, {} unpacked\n\n", if many == 1 { "1 file".to_owned() } else { format!("{many} files") }, super::attached::bytes(size));
    for (name, bytes) in own {
        text.push_str(&format!("{name}  ({})\n", super::attached::bytes(*bytes)));
    }
    if more > 0 {
        text.push_str(&format!("\nand {more} more\n"));
    }
    Some(text)
}

/// The list of the ZIP at `path` in a file of its own, to be read as any text:
/// where that is. None of what is no ZIP.
pub fn listed(path: &Path) -> Option<String> {
    let text = told(path)?;
    let name = path.file_name()?.to_string_lossy();
    let place = super::talk::chips::kept_folder("listed")?.join(format!("{name}.txt"));
    std::fs::write(&place, text).ok()?;
    Some(place.display().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A ZIP of these, as a program writes one: nothing packed, and the list at
    /// its end.
    fn zip(files: &[(&str, &[u8])], says: &str) -> Vec<u8> {
        let (mut out, mut list) = (Vec::new(), Vec::new());
        let two = |n: usize| (n as u16).to_le_bytes();
        let four = |n: usize| (n as u32).to_le_bytes();
        for (name, body) in files {
            let at = out.len();
            out.extend([b"PK\x03\x04".as_slice(), &[20, 0], &[0; 8], &four(0), &four(body.len()), &four(body.len()), &two(name.len()), &two(0), name.as_bytes(), body].concat());
            list.extend([b"PK\x01\x02".as_slice(), &[20, 0, 20, 0], &[0; 8], &four(0), &four(body.len()), &four(body.len()), &two(name.len()), &two(4), &two(2), &[0; 8], &four(at), name.as_bytes(), &[9; 4], b"ok"].concat());
        }
        let at = out.len();
        out.extend(&list);
        out.extend([b"PK\x05\x06".as_slice(), &[0; 4], &two(files.len()), &two(files.len()), &four(list.len()), &four(at), &two(says.len()), says.as_bytes()].concat());
        out
    }

    #[test]
    fn a_zip_says_what_is_in_it_and_nothing_else_does() {
        let folder = std::env::temp_dir().join(format!("ms-zipped-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let told_of = |name: &str, bytes: &[u8]| {
            std::fs::write(folder.join(name), bytes).unwrap();
            told(&folder.join(name))
        };
        let all = zip(&[("src/", b""), ("src/main.rs", &[b'a'; 1995]), ("ölçüm\u{202e}.txt", b"12 ms")], "Packed by orbit PK\x05\x06");
        assert_eq!(told_of("orbit.zip", &all).as_deref(), Some("orbit.zip: 2 files, 2 KB unpacked\n\nsrc/main.rs  (2 KB)\nölçüm\\u{202e}.txt  (5 bytes)\n"));
        assert_eq!(told_of("empty.zip", &zip(&[], "")).as_deref(), Some("empty.zip: 0 files, 0 bytes unpacked\n\n"));
        for (name, bytes) in [("cut.zip", &all[..all.len() / 2]), ("notes.zip", b"not one".as_slice()), ("nothing.zip", b""), ("lies.zip", b"PK\x05\x06\0\0\0\0\x01\0\x01\0\xff\0\0\0\xff\xff\0\0\0\0")] {
            assert_eq!(told_of(name, bytes), None, "{name}");
        }
        std::fs::remove_dir_all(folder).unwrap();
    }
}
