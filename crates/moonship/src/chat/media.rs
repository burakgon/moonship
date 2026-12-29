//! Films and sound that a conversation has (0.54): the files an answer names,
//! what a message went with and what a turn recorded. A client plays them
//! where they stand: it asks for a stretch of the file at a time, from
//! wherever its player is, and asks no more once that is gone.

use super::js::J;
use std::fs::File;
use std::os::unix::fs::{FileExt, MetadataExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// How many are told of one item.
const MOST: usize = 20;
/// The most of a file that goes in one answer, and what goes where nobody says.
const PART_MOST: usize = 384 << 10;
const PART: usize = 256 << 10;
/// How much of a file's beginning and end is read for what it is.
const HEAD: usize = 64 << 10;
/// How long a picture of a film may take.
const STILL: Duration = Duration::from_secs(12);
const STILL_MOST: u64 = 4 << 20;
pub const GONE: &str = "This file is gone.";

const KINDS: [(&str, &str, &str); 15] = [
    ("mp4", "video/mp4", "film"),
    ("m4v", "video/x-m4v", "film"),
    ("mov", "video/quicktime", "film"),
    ("webm", "video/webm", "film"),
    ("mkv", "video/x-matroska", "film"),
    ("mp3", "audio/mpeg", "sound"),
    ("m4a", "audio/mp4", "sound"),
    ("aac", "audio/aac", "sound"),
    ("wav", "audio/wav", "sound"),
    ("ogg", "audio/ogg", "sound"),
    ("oga", "audio/ogg", "sound"),
    ("opus", "audio/ogg", "sound"),
    ("flac", "audio/flac", "sound"),
    ("aif", "audio/aiff", "sound"),
    ("aiff", "audio/aiff", "sound"),
];

/// What a file of this name is: its type, and whether it is a film or sound.
fn kind(path: &str) -> Option<(&'static str, &'static str)> {
    let end = path.rsplit('/').next()?.rsplit_once('.')?.1.to_ascii_lowercase();
    KINDS.iter().find(|(name, ..)| *name == end).map(|(_, kind, play)| (*kind, *play))
}

/// Whether the file at `path` is one, by its name.
pub fn is(path: &str) -> bool {
    kind(path).is_some()
}

/// Whether `text` may name one.
pub fn may(text: &str) -> bool {
    let text = text.as_bytes();
    text.iter().enumerate().any(|(at, byte)| *byte == b'.' && KINDS.iter().any(|(name, ..)| text.get(at + 1..at + 1 + name.len()).is_some_and(|end| end.eq_ignore_ascii_case(name.as_bytes()))))
}

/// The films and sounds that `text` names, each with how it stands there, in
/// their order: in a link or by its whole path, and by its path from `folder`
/// or its name alone, spaces and all in backticks, but for what is code.
fn named(text: &str, folder: &str, home: Option<&str>) -> Vec<(String, PathBuf)> {
    let mut found = super::pictures::paths_in(text, folder, home, &|path| kind(path).is_some());
    let mut add = |raw: &str| {
        let raw = raw.trim().trim_start_matches('*').trim_end_matches(['.', ',', ';', ':', '!', '?', '*']);
        if raw.is_empty() || raw.contains("://") || kind(raw).is_none() || raw.split('/').any(|part| part == "..") || raw.contains('\0') {
            return;
        }
        let path = match (raw.strip_prefix("~/"), home.filter(|home| !home.is_empty())) {
            (Some(rest), Some(home)) => format!("{}/{rest}", home.trim_end_matches('/')),
            (Some(_), None) => return,
            _ if raw.starts_with('/') => raw.to_owned(),
            _ if folder.is_empty() => return,
            _ => format!("{}/{}", folder.trim_end_matches('/'), raw.trim_start_matches("./")),
        };
        let path = PathBuf::from(path);
        if !found.iter().any(|(_, known)| *known == path) {
            found.push((raw.to_owned(), path));
        }
    };
    let mut code = false;
    for line in text.lines() {
        if line.trim_start().starts_with("```") || line.trim_start().starts_with("~~~") {
            code = !code;
        } else if !code && may(line) {
            for (n, part) in line.split('`').enumerate() {
                if n % 2 == 1 {
                    add(part);
                } else {
                    part.split(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | '(' | ')' | '[' | ']' | '<' | '>' | '“' | '”')).for_each(&mut add);
                }
            }
        }
    }
    found.sort_by_key(|(raw, _)| text.find(raw.as_str()));
    found
}

/// What is told of the files at `paths`, each once: those that are there. They
/// are looked at on a thread of its own, for a moment at most.
fn told(paths: Vec<(Option<String>, PathBuf)>) -> Vec<J> {
    if paths.is_empty() {
        return Vec::new();
    }
    let (tell, heard) = std::sync::mpsc::channel();
    let looks = move || {
        let mut all: Vec<J> = Vec::new();
        for (written, path) in paths {
            let whole = path.display().to_string();
            // An agent may have named it: one that leads to no film is none.
            let leads = std::fs::canonicalize(&path).ok().and_then(|real| Some(kind(real.to_str()?)?.1));
            let Some((kind, play)) = kind(&whole).filter(|(_, play)| leads == Some(*play)).filter(|_| all.len() < MOST && !all.iter().any(|one| one.str("file") == Some(&whole))) else { continue };
            let Some((file, bytes)) = open(&path).map(|file| (file.0, file.1)) else { continue };
            let facts = Facts::of(&file, bytes, kind);
            let mut one = J::obj().with("n", all.len() as u64).with("file", whole.as_str()).with("name", whole.rsplit('/').next().unwrap_or_default()).with("type", kind).with("play", play).with("bytes", bytes);
            for (key, value) in [("ms", facts.ms), ("w", facts.w), ("h", facts.h)] {
                if value > 0 {
                    one.set(key, value);
                }
            }
            if let Some(written) = written {
                one.set("as", written);
            }
            all.push(one);
        }
        let _ = tell.send(all);
    };
    let looks = std::thread::Builder::new().name("chat-media".into()).spawn(looks);
    looks.ok().and_then(|_| heard.recv_timeout(Duration::from_millis(400)).ok()).unwrap_or_default()
}

/// Gives `item` what plays of it: what an answer names, or a message went with.
/// `folder` is where the chat works.
pub fn give(item: &mut J, folder: &str) {
    if item.get("media").is_some() || item.flag("open") {
        return;
    }
    let paths: Vec<(Option<String>, PathBuf)> = match item.str("kind") {
        Some("text") => {
            let Some(text) = item.str("text").filter(|text| may(text)) else { return };
            named(text, folder, std::env::var("HOME").ok().as_deref()).into_iter().map(|(written, path)| (Some(written), path)).collect()
        }
        Some("user") => item.arr("files").iter().filter_map(|file| file.str("path")).filter(|path| kind(path).is_some()).map(|path| (None, PathBuf::from(path))).collect(),
        _ => return,
    };
    let told = told(paths);
    if !told.is_empty() {
        item.set("media", J::Arr(told));
    }
}

/// The same of what a turn recorded, for its `ran`.
pub fn of_clips(clips: &[J]) -> Vec<J> {
    told(clips.iter().filter_map(|clip| clip.str("path")).map(|path| (None, PathBuf::from(path))).collect())
}

/// The file at `path`, how long it is and what it is known by: never a device,
/// a pipe or a folder.
fn open(path: &Path) -> Option<(File, u64, String)> {
    std::fs::metadata(path).ok().filter(std::fs::Metadata::is_file)?;
    let file = File::open(path).ok()?;
    let meta = file.metadata().ok().filter(std::fs::Metadata::is_file)?;
    let stamp = format!("{:x}-{:x}-{:x}", meta.ino(), meta.len(), meta.mtime() as i128 * 1_000_000_000 + i128::from(meta.mtime_nsec()));
    Some((file, meta.len(), stamp))
}

/// What reads the disk for an answer, on a thread of its own.
pub type Reading = Box<dyn FnOnce() -> Result<J, String> + Send>;

/// `{"do":"media"}`: a stretch of the file that `item` tells of as number `n`,
/// or a picture of it (true).
pub fn asked(item: &J, request: &J) -> Result<(bool, Reading), String> {
    let n = request.num("n").unwrap_or(0.0).max(0.0) as usize;
    let own = item.arr("media");
    let all = if own.is_empty() { item.get("ran").map_or(&[][..], |ran| ran.arr("media")) } else { own };
    let one = all.get(n).ok_or(GONE)?;
    let (path, kind) = (PathBuf::from(one.str("file").unwrap_or_default()), one.str("type").unwrap_or_default().to_owned());
    if request.flag("still") {
        if one.str("play") != Some("film") {
            return Err("Sound has no picture.".into());
        }
        return Ok((true, Box::new(move || still(&path))));
    }
    let from = request.num("from").unwrap_or(0.0).max(0.0) as u64;
    let most = request.num("most").map_or(PART, |most| (most.max(1.0) as usize).min(PART_MOST));
    Ok((false, Box::new(move || part(&path, &kind, from, most))))
}

fn part(path: &Path, kind: &str, from: u64, most: usize) -> Result<J, String> {
    let (file, bytes, stamp) = open(path).ok_or(GONE)?;
    let mut part = vec![0; most.min(usize::try_from(bytes.saturating_sub(from)).unwrap_or(most))];
    let mut got = 0;
    while got < part.len() {
        match file.read_at(&mut part[got..], from + got as u64) {
            Ok(0) => break,
            Ok(more) => got += more,
            Err(error) => return Err(format!("This file could not be read ({error}).")),
        }
    }
    part.truncate(got);
    Ok(J::obj().with("type", kind).with("bytes", bytes).with("from", from).with("stamp", stamp).with("data", crate::resume::encoded(&part)))
}

/// A picture of the film at `path`, by what this computer has for that.
fn still(path: &Path) -> Result<J, String> {
    const NONE: &str = "This computer has no picture of it.";
    open(path).ok_or(GONE)?;
    let folder = std::env::temp_dir().join(format!("moonship-still-{}", super::journal_id()));
    std::os::unix::fs::DirBuilderExt::mode(&mut std::fs::DirBuilder::new(), 0o700).create(&folder).map_err(|error| error.to_string())?;
    let made = made(path, &folder);
    let _ = std::fs::remove_dir_all(&folder);
    let bytes = made.ok_or(NONE)?;
    let kind = super::pictures::facts(&bytes).ok_or(NONE)?.kind;
    Ok(J::obj().with("type", kind).with("bytes", bytes.len()).with("data", crate::resume::encoded(&bytes)))
}

fn made(path: &Path, folder: &Path) -> Option<Vec<u8>> {
    let runs = |command: &mut Command| {
        let mut child = crate::sys::detached(command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).current_dir(folder)).ok()?;
        let until = Instant::now() + STILL;
        loop {
            match child.try_wait() {
                Ok(Some(_)) => break,
                Ok(None) if Instant::now() < until => std::thread::sleep(Duration::from_millis(40)),
                _ => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return None;
                }
            }
        }
        let made = std::fs::read_dir(folder).ok()?.flatten().map(|entry| entry.path()).find(|path| path.metadata().is_ok_and(|meta| meta.is_file() && (1..=STILL_MOST).contains(&meta.len())))?;
        std::fs::read(made).ok()
    };
    if cfg!(target_os = "macos") {
        return runs(Command::new("/usr/bin/qlmanage").args(["-t", "-s", "960", "-o"]).arg(folder).arg(path));
    }
    let ffmpeg = crate::directory::program("ffmpeg").and_then(|program| runs(Command::new(program).args(["-v", "error", "-nostdin", "-i"]).arg(path).args(["-frames:v", "1", "-vf", "scale='min(960,iw)':-2", "still.jpg"])));
    ffmpeg.or_else(|| runs(Command::new(crate::directory::program("ffmpegthumbnailer")?).args(["-s", "960", "-o", "still.png", "-i"]).arg(path)))
}

/// How long a film or a sound is, and how large.
#[derive(Debug, Default, PartialEq)]
struct Facts {
    ms: u64,
    w: u64,
    h: u64,
}

fn be(bytes: &[u8], at: usize, len: usize) -> Option<u64> {
    Some(bytes.get(at..at + len)?.iter().fold(0, |all, byte| all << 8 | u64::from(*byte)))
}

fn le(bytes: &[u8], at: usize, len: usize) -> Option<u64> {
    Some(bytes.get(at..at + len)?.iter().rev().fold(0, |all, byte| all << 8 | u64::from(*byte)))
}

fn ms(units: u64, per_second: u64) -> u64 {
    if per_second == 0 { 0 } else { u64::try_from(u128::from(units) * 1000 / u128::from(per_second)).unwrap_or(0) }
}

impl Facts {
    /// As the file itself says it; what it does not say is not told.
    fn of(file: &File, bytes: u64, kind: &str) -> Facts {
        let read = |at: u64, len: usize| {
            let mut part = vec![0; len.min(usize::try_from(bytes.saturating_sub(at)).unwrap_or(len))];
            file.read_exact_at(&mut part, at).ok().map(|()| part)
        };
        let head = read(0, HEAD).unwrap_or_default();
        match kind {
            "video/mp4" | "video/x-m4v" | "video/quicktime" | "audio/mp4" => Self::boxes(&read, bytes),
            "video/webm" | "video/x-matroska" => Self::matroska(&head),
            "audio/wav" => Self::wav(&head, bytes),
            "audio/aiff" => Self::aiff(&head),
            "audio/flac" => Self::flac(&head),
            "audio/mpeg" => Self::mp3(&head, bytes),
            "audio/ogg" => Self::ogg(&head, &read(bytes.saturating_sub(HEAD as u64), HEAD).unwrap_or_default()),
            _ => None,
        }
        .unwrap_or_default()
    }

    /// The boxes of an MP4: its index, wherever in the file it stands.
    fn boxes(read: &dyn Fn(u64, usize) -> Option<Vec<u8>>, bytes: u64) -> Option<Facts> {
        let mut at = 0;
        for _ in 0..64 {
            let head = read(at, 16)?;
            let (size, name) = (be(&head, 0, 4)?, head.get(4..8)?);
            let (size, begins) = match size {
                0 => (bytes - at, 8),
                1 => (be(&head, 8, 8)?, 16),
                size => (size, 8),
            };
            if name == b"moov" {
                let moov = read(at + begins, usize::try_from(size.min(8 << 20)).ok()?)?;
                let mut facts = Facts::default();
                facts.index(&moov, 0);
                return Some(facts);
            }
            at = at.checked_add(size.max(8)).filter(|at| *at < bytes)?;
        }
        None
    }

    fn index(&mut self, mut rest: &[u8], deep: usize) {
        while let (Some(size), Some(name)) = (be(rest, 0, 4), rest.get(4..8)) {
            let size = usize::try_from(size).unwrap_or(0).min(rest.len());
            if size < 8 {
                return;
            }
            let within = &rest[8..size];
            let long = within.first() == Some(&1);
            match name {
                b"mvhd" => {
                    let (scale, units) = if long { (be(within, 20, 4), be(within, 24, 8)) } else { (be(within, 12, 4), be(within, 16, 4)) };
                    self.ms = scale.zip(units).map_or(0, |(scale, units)| ms(units, scale));
                }
                b"tkhd" => {
                    let at = if long { 88 } else { 76 };
                    let (w, h) = (be(within, at, 4).unwrap_or(0) >> 16, be(within, at + 4, 4).unwrap_or(0) >> 16);
                    // One that was held on its side is shown upright.
                    let turned = be(within, at - 36, 4) == Some(0);
                    if w > 0 && h > 0 && self.w == 0 {
                        (self.w, self.h) = if turned { (h, w) } else { (w, h) };
                    }
                }
                b"trak" if deep < 2 => self.index(within, deep + 1),
                _ => {}
            }
            rest = &rest[size..];
        }
    }

    fn matroska(head: &[u8]) -> Option<Facts> {
        // The numbers that matter stand at the beginning, each by its own id.
        let value = |id: &[u8], at: usize| -> Option<&[u8]> {
            let after = head[at..].windows(id.len()).position(|one| one == id)? + at + id.len();
            let size = usize::from(*head.get(after)? & 0x7f);
            head.get(after + 1..after + 1 + size).filter(|value| (1..=8).contains(&value.len()))
        };
        let number = |id: &[u8], at: usize| value(id, at).and_then(|value| be(value, 0, value.len()));
        let info = head.windows(4).position(|one| one == [0x15, 0x49, 0xa9, 0x66])?;
        let scale = number(&[0x2a, 0xd7, 0xb1], info).unwrap_or(1_000_000) as f64;
        let length = value(&[0x44, 0x89], info).and_then(|value| match value.len() {
            4 => Some(f64::from(f32::from_be_bytes(value.try_into().ok()?))),
            8 => Some(f64::from_be_bytes(value.try_into().ok()?)),
            _ => None,
        });
        let tracks = head.windows(4).position(|one| one == [0x16, 0x54, 0xae, 0x6b]);
        let side = |id: u8| tracks.and_then(|at| number(&[id], head[at..].windows(1).position(|one| one == [0xe0])? + at)).filter(|side| (16..=16384).contains(side)).unwrap_or(0);
        let (w, h) = (side(0xb0), side(0xba));
        Some(Facts { ms: length.filter(|length| length.is_finite() && *length > 0.0).map_or(0, |length| (length * scale / 1e6) as u64), w: if h > 0 { w } else { 0 }, h: if w > 0 { h } else { 0 } })
    }

    fn wav(head: &[u8], bytes: u64) -> Option<Facts> {
        let mut at = 12;
        let mut rate = 0;
        while let (Some(name), Some(size)) = (head.get(at..at + 4), le(head, at + 4, 4)) {
            match name {
                b"fmt " => rate = le(head, at + 16, 4)?,
                // One still written, or cut off, says too much.
                b"data" => return Some(Facts { ms: ms(size.min(bytes.saturating_sub(at as u64 + 8)), rate), ..Facts::default() }),
                _ => {}
            }
            at += 8 + usize::try_from(size + (size & 1)).ok()?;
        }
        None
    }

    fn aiff(head: &[u8]) -> Option<Facts> {
        let at = head.windows(4).position(|one| one == b"COMM")? + 8;
        let frames = be(head, at + 2, 4)?;
        // The rate is a float of 80 bits.
        let (power, value) = (i32::try_from(be(head, at + 8, 2)? & 0x7fff).ok()? - 16383 - 63, be(head, at + 10, 8)?);
        Some(Facts { ms: ms(frames, (value as f64 * 2f64.powi(power)) as u64), ..Facts::default() })
    }

    fn flac(head: &[u8]) -> Option<Facts> {
        let at = head.starts_with(b"fLaC").then_some(8 + 10)?;
        let all = be(head, at, 8)?;
        Some(Facts { ms: ms(all & ((1 << 36) - 1), all >> 44), ..Facts::default() })
    }

    fn mp3(head: &[u8], bytes: u64) -> Option<Facts> {
        const KBITS: [u64; 15] = [0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320];
        const KBITS_LOW: [u64; 15] = [0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160];
        let tag = if head.starts_with(b"ID3") { head.get(6..10)?.iter().fold(0usize, |all, byte| all << 7 | usize::from(*byte & 0x7f)) + 10 } else { 0 };
        let at = (tag..head.len().saturating_sub(3)).find(|&at| head[at] == 0xff && head[at + 1] & 0xe6 == 0xe2)?;
        let (version, rates) = (head[at + 1] >> 3 & 3, head[at + 2]);
        let first = version == 3;
        let rate = [44100, 48000, 32000].get(usize::from(rates >> 2 & 3)).copied()? / if first { 1 } else if version == 2 { 2 } else { 4 };
        let kbits = *if first { KBITS } else { KBITS_LOW }.get(usize::from(rates >> 4))?;
        let samples = if first { 1152 } else { 576 };
        // One whose frames differ says how many there are.
        let within = &head[at..(at + 200).min(head.len())];
        let counted = within.windows(4).position(|one| one == b"Xing" || one == b"Info").filter(|at| be(within, at + 4, 4).is_some_and(|says| says & 1 == 1)).and_then(|at| be(within, at + 8, 4));
        let ms = match counted {
            Some(frames) => ms(frames * samples, rate),
            None => ms(bytes.saturating_sub(at as u64) * 8, kbits * 1000),
        };
        Some(Facts { ms, ..Facts::default() })
    }

    fn ogg(head: &[u8], end: &[u8]) -> Option<Facts> {
        let last = end.windows(4).rposition(|one| one == b"OggS").and_then(|at| le(end, at + 6, 8))?;
        if let Some(at) = head.windows(8).position(|one| one == b"OpusHead") {
            return Some(Facts { ms: ms(last.saturating_sub(le(head, at + 10, 2)?), 48000), ..Facts::default() });
        }
        let at = head.windows(7).position(|one| one == b"\x01vorbis")?;
        Some(Facts { ms: ms(last, le(head, at + 12, 4)?), ..Facts::default() })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wav(seconds: u32) -> Vec<u8> {
        let data = seconds * 16000;
        let mut all = b"RIFF\0\0\0\0WAVEfmt ".to_vec();
        for part in [&16u32.to_le_bytes()[..], &1u16.to_le_bytes(), &1u16.to_le_bytes(), &8000u32.to_le_bytes(), &16000u32.to_le_bytes(), &2u16.to_le_bytes(), &16u16.to_le_bytes(), b"data", &data.to_le_bytes()] {
            all.extend_from_slice(part);
        }
        all.resize(all.len() + data as usize, 7);
        all
    }

    fn boxed(name: &[u8; 4], within: &[u8]) -> Vec<u8> {
        [&(within.len() as u32 + 8).to_be_bytes()[..], name, within].concat()
    }

    #[test]
    fn an_answer_has_the_films_and_sounds_it_names_and_they_go_in_stretches() {
        let folder = std::env::temp_dir().join(format!("moonship-media-{}", std::process::id()));
        std::fs::create_dir_all(folder.join("out")).unwrap();
        std::fs::write(folder.join("out/say.wav"), wav(3)).unwrap();
        // An index behind the film, one that is held on its side.
        let mut mvhd = vec![0; 100];
        mvhd[12..16].copy_from_slice(&600u32.to_be_bytes());
        mvhd[16..20].copy_from_slice(&3000u32.to_be_bytes());
        let mut tkhd = vec![0; 84];
        tkhd[44..48].copy_from_slice(&0x1_0000u32.to_be_bytes());
        tkhd[76..80].copy_from_slice(&(1920u32 << 16).to_be_bytes());
        tkhd[80..84].copy_from_slice(&(1080u32 << 16).to_be_bytes());
        let film = [boxed(b"ftyp", b"isom"), boxed(b"mdat", &[1; 5000]), boxed(b"moov", &[boxed(b"mvhd", &mvhd), boxed(b"trak", &boxed(b"tkhd", &tkhd))].concat())].concat();
        std::fs::write(folder.join("out/demo.MP4"), &film).unwrap();
        let folder_name = folder.display().to_string();
        let mut item = J::obj().with("kind", "text").with("text", "![The orbit](out/demo.MP4) and [sound](out/say.wav); `out/none.mp3` is not there.");
        give(&mut item, &folder_name);
        let all = item.arr("media");
        let facts = |one: &J| (one.str("as").unwrap().to_owned(), one.str("play").unwrap().to_owned(), one.num("ms"), one.num("w"), one.num("h"));
        assert_eq!(all.iter().map(facts).collect::<Vec<_>>(), [("out/demo.MP4".into(), "film".into(), Some(5000.0), Some(1080.0), Some(1920.0)), ("out/say.wav".into(), "sound".into(), Some(3000.0), None, None)]);
        // Named by its path from where the chat works, or by its name with
        // spaces, in the order of the words; what is code names nothing.
        std::fs::write(folder.join("A call of 10.12.wav"), wav(1)).unwrap();
        let names = |text: &str| {
            let mut item = J::obj().with("kind", "text").with("text", text);
            give(&mut item, &folder_name);
            item.arr("media").iter().map(|one| one.str("as").unwrap_or_default().to_owned()).collect::<Vec<_>>()
        };
        assert_eq!(names("It is `A call of 10.12.wav`, and the film:\n\nout/demo.MP4\n\n- **./out/say.wav**."), ["A call of 10.12.wav", "out/demo.MP4", "./out/say.wav"]);
        assert_eq!(names(&format!("`{folder_name}/A call of 10.12.wav` and [the film](out/demo.MP4), out/demo.MP4.")), [format!("{folder_name}/A call of 10.12.wav"), "out/demo.MP4".into()]);
        assert_eq!(names("Run this:\n\n```\nplay out/say.wav\n```\n\nNot `../out/say.wav`, https://orbit.test/out/say.wav or say.wav."), Vec::<String>::new());
        // In stretches, from anywhere, and nothing behind its end.
        let ask = |request: J| asked(&item, &request).and_then(|(_, work)| work());
        let some = ask(J::obj().with("n", 0u64).with("from", 100u64).with("most", 64u64)).unwrap();
        assert_eq!(crate::resume::base64(some.str("data").unwrap().as_bytes()).unwrap(), film[100..164]);
        assert_eq!((some.num("bytes"), some.str("type")), (Some(film.len() as f64), Some("video/mp4")));
        assert_eq!(ask(J::obj().with("n", 0u64).with("from", 1u64 << 40)).unwrap().str("data"), Some(""));
        // Written anew it is another; gone, and one never told of, it is none.
        std::fs::write(folder.join("out/demo.MP4"), [film, vec![0; 9]].concat()).unwrap();
        assert_ne!(ask(J::obj().with("n", 0u64)).unwrap().str("stamp"), some.str("stamp"));
        std::fs::remove_file(folder.join("out/demo.MP4")).unwrap();
        assert_eq!(ask(J::obj().with("n", 0u64)).unwrap_err(), GONE);
        assert_eq!(ask(J::obj().with("n", 5u64)).unwrap_err(), GONE);
        assert!(ask(J::obj().with("n", 1u64).with("still", true)).is_err());
        let _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn how_long_a_sound_is_stands_in_the_file() {
        let mut mp3 = b"ID3\x04\0\0\0\0\0\x0a0123456789".to_vec();
        mp3.extend([0xff, 0xfb, 0x90, 0]);
        // 128 kbit/s: 16000 bytes a second.
        assert_eq!(Facts::mp3(&mp3, 20 + 32000).unwrap().ms, 2000);
        let mut flac = b"fLaC\0\0\0\x22".to_vec();
        flac.extend([0; 10]);
        flac.extend(((44100u64 << 44) | 88200).to_be_bytes());
        assert_eq!(Facts::flac(&flac).unwrap().ms, 2000);
        assert_eq!(Facts::wav(&wav(2)[..100], 44 + 32000).unwrap().ms, 2000);
    }
}
