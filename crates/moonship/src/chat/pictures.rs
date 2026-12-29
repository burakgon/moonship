//! The pictures of a conversation: what an agent looked at, what its tools
//! gave it, and what the person sent. An item says of each what it is and
//! how large, so that a client keeps room for it before it has it; the bytes
//! go by item and number (`{"do":"picture"}`), never by path. They are what
//! the agent saw: a file on the disk may have changed since, or be gone. A
//! chat keeps them on a shelf beside its journal; a conversation that goes
//! on in a Terminal has them where its agent writes it down (`Place`), where
//! the agent looked (`Seen`), or in files without a name (`Loose`). Those that
//! an answer shows are told each in its place (`written`).

use super::js::{self, J};
use std::collections::{HashMap, VecDeque};
use std::io::Write;
use std::os::unix::fs::{DirBuilderExt, FileExt, MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

pub mod written;

/// The largest picture, its most pixels and its longest side: one beyond
/// them is not shown.
const BYTES_MAX: usize = 20 << 20;
const PIXELS_MAX: u64 = 64 << 20;
const SIDE_MAX: u32 = 32 << 10;
/// The most pictures of one item.
const MOST: usize = 20;
/// How much of a picture goes at once: the conversation goes on between.
pub const PART: usize = 192 << 10;
/// The most a chat keeps of its pictures: past it the oldest go.
const SHELF_MAX: u64 = 256 << 20;
/// The most in one file without a name: past it another begins, and the
/// one before the last goes.
const LOOSE_MAX: u64 = 64 << 20;
/// What a file may have before the size of its picture is said.
const HEAD: u64 = 1 << 20;
/// Told of a picture whose bytes are nowhere any more.
pub const GONE: &str = "The picture is no longer there.";

/// What a picture is: how wide and high it is as a person sees it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Facts {
    pub kind: &'static str,
    pub width: u32,
    pub height: u32,
}

fn be16(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from(u16::from_be_bytes(bytes.get(at..at.checked_add(2)?)?.try_into().ok()?)))
}

fn le16(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from(u16::from_le_bytes(bytes.get(at..at.checked_add(2)?)?.try_into().ok()?)))
}

fn be32(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(bytes.get(at..at.checked_add(4)?)?.try_into().ok()?))
}

fn le32(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at.checked_add(4)?)?.try_into().ok()?))
}

/// What a picture is by its own header, whatever it is said to be: a PNG, a
/// JPEG, a GIF or a WebP, of which its first bytes may be enough.
pub fn facts(bytes: &[u8]) -> Option<Facts> {
    measured(bytes).filter(|Facts { width, height, .. }| *width > 0 && *height > 0 && *width <= SIDE_MAX && *height <= SIDE_MAX && u64::from(*width) * u64::from(*height) <= PIXELS_MAX)
}

/// The same, however large it is.
fn measured(bytes: &[u8]) -> Option<Facts> {
    let (kind, width, height) = if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        if bytes.get(12..16)? != b"IHDR" {
            return None;
        }
        ("image/png", be32(bytes, 16)?, be32(bytes, 20)?)
    } else if bytes.starts_with(b"\xff\xd8\xff") {
        let (width, height, way) = jpeg(bytes)?;
        if way > 4 { ("image/jpeg", height, width) } else { ("image/jpeg", width, height) }
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        ("image/gif", le16(bytes, 6)?, le16(bytes, 8)?)
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12)? == b"WEBP" {
        let (width, height) = webp(bytes)?;
        ("image/webp", width, height)
    } else {
        return None;
    };
    Some(Facts { kind, width, height })
}

/// The kind of a picture no model is shown as it is, by its own header,
/// whatever it is said to be: HEIC and HEIF, AVIF, TIFF and BMP.
pub(super) fn unshown(bytes: &[u8]) -> Option<&'static str> {
    if bytes.get(4..8) == Some(b"ftyp") {
        // Its own name, and after a number those it goes by, too.
        let brands = bytes.get(8..(be32(bytes, 0)? as usize).min(bytes.len()))?.as_chunks::<4>().0;
        let any = |names: &[&[u8; 4]]| brands.iter().any(|brand| names.contains(&brand));
        return match () {
            () if any(&[b"avif", b"avis"]) => Some("image/avif"),
            () if any(&[b"heic", b"heix", b"heim", b"heis", b"hevc", b"hevx", b"mif1", b"msf1"]) => Some("image/heic"),
            () => None,
        };
    }
    match bytes {
        [b'I', b'I', b'*', 0, ..] | [b'M', b'M', 0, b'*', ..] => Some("image/tiff"),
        [b'B', b'M', ..] if matches!(le32(bytes, 14), Some(12 | 40 | 52 | 56 | 64 | 108 | 124)) => Some("image/bmp"),
        _ => None,
    }
}

/// As `unshown`, of the file at `path`.
pub fn unshown_of_file(path: &Path) -> Option<&'static str> {
    let file = std::fs::File::open(path).ok()?;
    let mut head = vec![0; file.metadata().ok()?.len().min(256) as usize];
    file.read_exact_at(&mut head, 0).ok()?;
    unshown(&head)
}

/// Which way a picture's pixels lie, 1 to 8, as Exif counts them: 1 where
/// they lie as they are seen.
pub fn way(bytes: &[u8]) -> u32 {
    if bytes.starts_with(b"\xff\xd8\xff") { jpeg(bytes).map_or(1, |(_, _, way)| way) } else { 1 }
}

/// A JPEG's size, from the frame's header, which comes after what else it
/// says of itself, and which way its pixels lie.
fn jpeg(bytes: &[u8]) -> Option<(u32, u32, u32)> {
    let (mut at, mut way) = (2, 1);
    loop {
        if *bytes.get(at)? != 0xff {
            return None;
        }
        let marker = *bytes.get(at + 1)?;
        match marker {
            // Filled up before a marker.
            0xff => at += 1,
            // Alone, with nothing behind them.
            0x01 | 0xd0..=0xd8 => at += 2,
            // The pixels, or the end, with no frame before them.
            0xd9 | 0xda => return None,
            _ => {
                let len = be16(bytes, at + 2)? as usize;
                if len < 2 {
                    return None;
                }
                let body = at + 4;
                if matches!(marker, 0xc0..=0xcf) && !matches!(marker, 0xc4 | 0xc8 | 0xcc) {
                    return Some((be16(bytes, body + 3)?, be16(bytes, body + 1)?, way));
                }
                if marker == 0xe1 && let Some(said) = bytes.get(body..at + 2 + len).and_then(orientation) {
                    way = if (1..=8).contains(&said) { said } else { 1 };
                }
                at += 2 + len;
            }
        }
    }
}

/// Which way a photograph was held, 1 to 8, as its Exif segment says.
fn orientation(segment: &[u8]) -> Option<u32> {
    let exif = segment.strip_prefix(b"Exif\0\0")?;
    let little = match exif.get(..4)? {
        b"II*\0" => true,
        b"MM\0*" => false,
        _ => return None,
    };
    let two = |at: usize| if little { le16(exif, at) } else { be16(exif, at) };
    let at = (if little { le32(exif, 4) } else { be32(exif, 4) })? as usize;
    (0..two(at)? as usize).find_map(|n| {
        let entry = at + 2 + n * 12;
        (two(entry)? == 0x0112).then(|| two(entry + 8)).flatten()
    })
}

fn webp(bytes: &[u8]) -> Option<(u32, u32)> {
    let three = |at: usize| Some(le16(bytes, at)? | u32::from(*bytes.get(at + 2)?) << 16);
    match bytes.get(12..16)? {
        b"VP8 " if bytes.get(23..26)? == [0x9d, 0x01, 0x2a] => Some((le16(bytes, 26)? & 0x3fff, le16(bytes, 28)? & 0x3fff)),
        b"VP8L" if *bytes.get(20)? == 0x2f => {
            let both = le32(bytes, 21)?;
            Some(((both & 0x3fff) + 1, (both >> 14 & 0x3fff) + 1))
        }
        b"VP8X" => Some((three(24)? + 1, three(27)? + 1)),
        _ => None,
    }
}

/// How an item says what a picture is.
fn said(facts: Facts, bytes: usize) -> J {
    J::obj().with("type", facts.kind).with("bytes", bytes).with("w", u64::from(facts.width)).with("h", u64::from(facts.height))
}

/// What the picture in the file at `path` is, for the item of what was sent.
pub fn of_file(path: &Path) -> Option<Facts> {
    let file = std::fs::File::open(path).ok()?;
    let len = file.metadata().ok()?.len();
    if len > BYTES_MAX as u64 {
        return None;
    }
    // It is most often in the first few thousand bytes.
    [32 << 10, HEAD].into_iter().find_map(|most| {
        let mut head = vec![0; len.min(most) as usize];
        file.read_exact_at(&mut head, 0).ok()?;
        facts(&head)
    })
}

/// The bytes in base64 of one part of a tool's result or of a message, if
/// it is a picture: as Claude Code writes one, as tools give one (MCP), as
/// agents hand it on (ACP), and as Codex does.
fn data(part: &J) -> Option<&str> {
    match part.str("type")? {
        "image" => part.get("source").unwrap_or(part).str("data").or_else(|| within(part.str("url")?)),
        "content" => data(part.get("content")?),
        "input_image" | "inputImage" => within(part.str("image_url").or_else(|| part.str("imageUrl"))?),
        _ => None,
    }
}

/// The bytes in base64 that are in an address itself.
fn within(url: &str) -> Option<&str> {
    Some(url.strip_prefix("data:")?.split_once(";base64,")?.1)
}

/// What an item says of the picture whose bytes in base64 are `data`.
fn of_data(data: &str) -> Option<J> {
    let left = data.len() - data.trim_end_matches('=').len();
    let bytes = (data.len() / 4 * 3).checked_sub(left)?;
    if bytes == 0 || bytes > BYTES_MAX {
        return None;
    }
    // Its header is most often in its first few thousand bytes.
    let head = |chars: usize| facts(&crate::resume::base64(&data.as_bytes()[..chars.min(data.len()) & !3])?);
    let facts = [8 << 10, 256 << 10, usize::MAX].into_iter().find_map(head)?;
    Some(said(facts, bytes))
}

/// The pictures of a tool's result or of a message, in their order: their
/// bytes in base64, and what an item says of each. A picture's number is its
/// place here, whoever asks and whenever.
fn of(content: Option<&J>) -> Vec<(&str, J)> {
    let Some(J::Arr(parts)) = content else { return Vec::new() };
    parts.iter().filter_map(data).filter_map(|data| Some((data, of_data(data)?))).take(MOST).collect()
}

/// Where an item's pictures are for the program that keeps it, in the item
/// as a driver makes it: never told to a client, nor written down.
pub const FROM: &str = "pictures-from";

fn from(pictures: &[(&str, J)], place: Option<Place>) -> J {
    place.map_or_else(|| J::Arr(pictures.iter().map(|(data, _)| J::from(*data)).collect()), |place| place.j())
}

/// Gives a step the pictures its tool gave, which are at `place`, or go
/// along with it.
pub fn give(step: &mut J, content: Option<&J>, place: Option<Place>) {
    let pictures = of(content);
    if pictures.is_empty() {
        return;
    }
    step.set(FROM, from(&pictures, place));
    step.set("pictures", J::Arr(pictures.into_iter().map(|(_, said)| said).collect()));
}

/// Gives a step the picture its agent looked at in the file at `path`, if
/// the file is what it was then, at `until`; one of just now is copied, as
/// the agent may write the next over it.
pub fn file(step: &mut J, path: &Path, until: Option<f64>) {
    let Some((seen, facts)) = Seen::new(path).zip(of_file(path)) else { return };
    // A file's time and Codex's clock are not read in the same moment.
    if until.is_some_and(|until| seen.changed as f64 / 1e6 > until + 2000.0) {
        return;
    }
    let fresh = until.is_none_or(|until| js::now_ms() - until < 30_000.0);
    step.set(FROM, seen.j().with("fresh", fresh));
    step.set("pictures", J::Arr(vec![said(facts, seen.len as usize).with("file", path.display().to_string())]));
}

/// How long the files an answer or a step names may take to be looked at:
/// one on a mount that does not answer never holds the chat.
const LOOK_MOST: Duration = Duration::from_millis(400);

/// Gives an item the pictures in the files at `paths`, those that are
/// pictures by their own bytes and within the limits, each once, in their
/// order; each says its file. The files are looked at on a thread of their
/// own, for at most a moment; what is not looked at by then is not shown.
pub fn files(item: &mut J, paths: &[PathBuf]) {
    files_of(item, paths, None);
}

/// The same, of files that were written between two times (ms): one that is
/// older, or was written over since, is another picture.
pub fn files_of(item: &mut J, paths: &[PathBuf], during: Option<(f64, f64)>) {
    let found = looked(paths, during);
    if found.is_empty() {
        return;
    }
    item.set(FROM, J::obj().with("files", J::Arr(found.iter().map(|(_, seen, _)| seen.j()).collect())));
    item.set("pictures", J::Arr(found.iter().map(|(path, seen, facts)| said(*facts, seen.len as usize).with("file", path.display().to_string())).collect()));
}

/// Those of `paths` that are pictures, each file once.
fn looked(paths: &[PathBuf], during: Option<(f64, f64)>) -> Vec<(PathBuf, Seen, Facts)> {
    let paths: Vec<PathBuf> = paths.iter().take(MOST * 2).cloned().collect();
    if paths.is_empty() {
        return Vec::new();
    }
    let (tell, heard) = std::sync::mpsc::channel();
    let looked = std::thread::Builder::new().name("chat-named-pictures".into()).spawn(move || {
        let mut found: Vec<(PathBuf, Seen, Facts)> = Vec::new();
        for path in paths {
            // Only a file of its own: never a device, a pipe or a folder.
            let Ok(meta) = std::fs::metadata(&path) else { continue };
            if !meta.is_file() || found.len() >= MOST {
                continue;
            }
            let (Some(seen), Some(facts)) = (Seen::of(&path, &meta), of_file(&path)) else { continue };
            if during.is_some_and(|(from, to)| !(from..=to).contains(&(seen.changed as f64 / 1e6))) {
                continue;
            }
            if !found.iter().any(|(_, other, _)| (other.device, other.node) == (seen.device, seen.node)) {
                found.push((path, seen, facts));
            }
        }
        let _ = tell.send(found);
    });
    looked.ok().and_then(|_| heard.recv_timeout(LOOK_MOST).ok()).unwrap_or_default()
}

/// How many bytes each of the files at `paths` has, as far as that can be
/// told in a moment.
pub fn sizes(paths: &[PathBuf]) -> Vec<Option<u64>> {
    if paths.is_empty() {
        return Vec::new();
    }
    let (tell, heard) = std::sync::mpsc::channel();
    let all = paths.to_vec();
    let size = |path: PathBuf| std::fs::metadata(path).ok().filter(std::fs::Metadata::is_file).map(|meta| meta.len());
    let looked = std::thread::Builder::new().name("chat-clips".into()).spawn(move || drop(tell.send(all.into_iter().map(size).collect())));
    looked.ok().and_then(|_| heard.recv_timeout(LOOK_MOST).ok()).unwrap_or_else(|| vec![None; paths.len()])
}

/// The pictures' files an answer names, whole, as it names them: in a
/// link or a picture of Markdown, in backticks, or as they stand, from `/`,
/// `~/` (in `home`) or `file:///`; one in the chat's `folder` by a path
/// that begins there. Never one with `..`, nor `file://` of another host.
pub fn named_in(text: &str, folder: &str, home: Option<&str>) -> Vec<PathBuf> {
    let picture = |path: &str| matches!(path.rsplit_once('.').map(|(_, kind)| kind.to_ascii_lowercase()).as_deref(), Some("png" | "jpg" | "jpeg" | "gif" | "webp"));
    paths_in(text, folder, home, &picture).into_iter().map(|(_, path)| path).collect()
}

/// The files that `text` names so of which `wanted` is true, each once, with
/// how it stands there first.
pub(super) fn paths_in(text: &str, folder: &str, home: Option<&str>, wanted: &dyn Fn(&str) -> bool) -> Vec<(String, PathBuf)> {
    let mut found: Vec<(String, PathBuf)> = Vec::new();
    let mut add = |raw: &str| {
        let raw = raw.trim().trim_matches(['<', '>']).trim_end_matches(['.', ',', ';', ':', '!', '?']);
        let raw = raw.split_once("#L").map_or(raw, |(path, _)| path);
        let path = if raw.starts_with("file:///") {
            super::path_of(raw)
        } else if raw.contains("://") {
            return;
        } else if let Some(rest) = raw.strip_prefix("~/") {
            match home {
                Some(home) if !home.is_empty() => format!("{}/{rest}", home.trim_end_matches('/')),
                _ => return,
            }
        } else if raw.starts_with('/') && !raw.starts_with("//") {
            raw.to_owned()
        } else if !folder.is_empty() && !raw.is_empty() && !raw.starts_with('-') && raw.contains('/') {
            format!("{}/{}", folder.trim_end_matches('/'), raw.trim_start_matches("./"))
        } else {
            return;
        };
        if !wanted(&path) || path.split('/').any(|part| part == "..") || path.contains('\0') {
            return;
        }
        let path = PathBuf::from(path);
        if !found.iter().any(|(_, known)| *known == path) {
            found.push((raw.to_owned(), path));
        }
    };
    // Links and pictures of Markdown: what is in `](…)`.
    let mut rest = text;
    while let Some(at) = rest.find("](") {
        rest = &rest[at + 2..];
        let end = rest.find(')').unwrap_or(rest.len());
        add(rest[..end].split_whitespace().next().unwrap_or_default());
        rest = &rest[end..];
    }
    // In backticks, in quotes, or as words of their own.
    for word in text.split(|c: char| c.is_whitespace() || matches!(c, '`' | '"' | '\'' | '(' | ')' | '[' | ']' | '“' | '”')) {
        if word.starts_with('/') || word.starts_with("~/") || word.starts_with("file:///") {
            add(word);
        }
    }
    found
}

/// Gives a message of the person's the pictures that went with it, as its
/// files, named as in `paths` where that says it; whether there are any.
pub fn send(message: &mut J, content: Option<&J>, paths: &[J], place: Option<Place>) -> bool {
    let pictures = of(content);
    if pictures.is_empty() {
        return false;
    }
    message.set(FROM, from(&pictures, place));
    let named = |n: usize| paths.get(n).and_then(J::as_str).and_then(|path| path.rsplit('/').next()).filter(|name| !name.is_empty()).map_or_else(|| "Picture".to_owned(), str::to_owned);
    let files = pictures.into_iter().enumerate().map(|(n, (_, said))| {
        let J::Obj(mut members) = said else { return said };
        members.insert(0, ("name".to_owned(), J::Str(named(n))));
        J::Obj(members)
    });
    message.set("files", J::Arr(files.collect()));
    true
}

/// A file an agent writes its conversation to, and which it is: another may
/// take its path.
#[derive(Debug, Clone, PartialEq)]
pub struct Book {
    path: Arc<PathBuf>,
    device: u64,
    node: u64,
}

impl Book {
    pub fn new(path: &Path, meta: &std::fs::Metadata) -> Book {
        Book { path: Arc::new(path.to_owned()), device: meta.dev(), node: meta.ino() }
    }
}

/// Where an agent wrote down the pictures of an item: a line of its book,
/// and what the item is called there.
#[derive(Debug, Clone, PartialEq)]
pub struct Place {
    pub book: Book,
    pub at: u64,
    pub len: usize,
    pub key: String,
}

impl Place {
    fn j(&self) -> J {
        let Book { path, device, node } = &self.book;
        J::obj().with("path", path.display().to_string()).with("device", device.to_string()).with("node", node.to_string()).with("at", self.at).with("len", self.len).with("key", self.key.as_str())
    }

    fn read(from: &J) -> Option<Place> {
        let number = |key: &str| from.str(key)?.parse().ok();
        let book = Book { path: Arc::new(PathBuf::from(from.str("path")?)), device: number("device")?, node: number("node")? };
        Some(Place { book, at: from.num("at")? as u64, len: from.num("len")? as usize, key: from.str("key")?.to_owned() })
    }

    /// Picture `n` there, if the line still is what it was.
    fn picture(&self, n: usize) -> Option<Vec<u8>> {
        let file = std::fs::File::open(&*self.book.path).ok()?;
        let meta = file.metadata().ok()?;
        if (meta.dev(), meta.ino()) != (self.book.device, self.book.node) || meta.len() < self.at.checked_add(self.len as u64)? {
            return None;
        }
        let mut line = vec![0; self.len];
        file.read_exact_at(&mut line, self.at).ok()?;
        let record = J::parse_agent(std::str::from_utf8(&line).ok()?)?;
        crate::resume::base64(of(content(&record, &self.key)).get(n)?.0.as_bytes())
    }
}

/// A file an agent looked at, and which it was then.
#[derive(Debug, Clone, PartialEq)]
struct Seen {
    path: PathBuf,
    device: u64,
    node: u64,
    len: u64,
    /// When it was changed last, in nanoseconds.
    changed: i64,
}

impl Seen {
    fn of(path: &Path, meta: &std::fs::Metadata) -> Option<Seen> {
        let changed = meta.mtime().checked_mul(1_000_000_000)?.checked_add(meta.mtime_nsec())?;
        (meta.is_file() && meta.len() <= BYTES_MAX as u64).then(|| Seen { path: path.to_owned(), device: meta.dev(), node: meta.ino(), len: meta.len(), changed })
    }

    fn new(path: &Path) -> Option<Seen> {
        Seen::of(path, &std::fs::metadata(path).ok()?)
    }

    fn j(&self) -> J {
        J::obj().with("file", self.path.display().to_string()).with("device", self.device.to_string()).with("node", self.node.to_string()).with("len", self.len).with("changed", self.changed.to_string())
    }

    fn read(from: &J) -> Option<Seen> {
        let number = |key: &str| from.str(key)?.parse().ok();
        Some(Seen { path: PathBuf::from(from.str("file")?), device: number("device")?, node: number("node")?, len: from.num("len")? as u64, changed: from.str("changed")?.parse().ok()? })
    }

    /// The picture, if the file still is what it was.
    fn picture(&self) -> Option<Vec<u8>> {
        let mut file = std::fs::File::open(&self.path).ok()?;
        if Seen::of(&self.path, &file.metadata().ok()?).as_ref() != Some(self) {
            return None;
        }
        let mut bytes = Vec::with_capacity(self.len as usize);
        std::io::Read::read_to_end(&mut file, &mut bytes).ok()?;
        Some(bytes)
    }
}

/// The pictures of a conversation kept nowhere that are written down nowhere
/// else: in files that lose their names as soon as they are made, so that
/// nothing of them stays, after a crash too.
#[derive(Debug)]
struct Loose {
    path: PathBuf,
    /// The last two, each with its number and how much it has.
    files: VecDeque<(u64, std::fs::File, u64)>,
}

impl Loose {
    /// Puts a picture down: the number of its file, where it begins there,
    /// and its length.
    fn put(&mut self, bytes: &[u8]) -> std::io::Result<(u64, u64, usize)> {
        if self.files.back().is_none_or(|(_, _, len)| len + bytes.len() as u64 > LOOSE_MAX) {
            let number = self.files.back().map_or(0, |(number, _, _)| number + 1);
            let file = std::fs::OpenOptions::new().read(true).write(true).create_new(true).mode(0o600).open(&self.path)?;
            std::fs::remove_file(&self.path)?;
            self.files.push_back((number, file, 0));
            if self.files.len() > 2 {
                self.files.pop_front();
            }
        }
        let Some((number, file, len)) = self.files.back_mut() else { return Err(std::io::ErrorKind::NotFound.into()) };
        let at = *len;
        file.write_all_at(bytes, at)?;
        *len += bytes.len() as u64;
        Ok((*number, at, bytes.len()))
    }

    /// The same files, for one that reads from them alone.
    fn apart(&self) -> Loose {
        let files = self.files.iter().filter_map(|(number, file, len)| Some((*number, file.try_clone().ok()?, *len)));
        Loose { path: self.path.clone(), files: files.collect() }
    }

    fn picture(&self, (number, at, len): (u64, u64, usize)) -> Option<Vec<u8>> {
        let (_, file, _) = self.files.iter().find(|(n, _, _)| *n == number)?;
        let mut bytes = vec![0; len];
        file.read_exact_at(&mut bytes, at).ok()?;
        Some(bytes)
    }
}

/// Where the pictures of one item are.
#[derive(Debug, Clone)]
enum Whence {
    Place(Place),
    Seen(Seen),
    /// Files an answer or a step names, one picture each (0.31).
    Files(Vec<One>),
    Loose(Vec<(u64, u64, usize)>),
}

/// A file that is named, and a copy of it where its agent may have written the
/// next over it since: neither of one that is no picture.
#[derive(Debug, Clone, Default)]
struct One {
    seen: Option<Seen>,
    copy: Option<(u64, u64, usize)>,
}

/// What a record an agent wrote down has of the call, or the message, that
/// is called `key` there.
fn content<'a>(record: &'a J, key: &str) -> Option<&'a J> {
    let message = record.get("message").and_then(|m| m.get("content"));
    if let Some(J::Arr(blocks)) = message && let Some(result) = blocks.iter().find(|b| b.str("tool_use_id") == Some(key)) {
        return result.get("content");
    }
    if message.is_some() {
        // Pi names a line by its `id`.
        return message.filter(|_| record.str("uuid").or_else(|| record.str("id")) == Some(key));
    }
    // Typed while Claude Code worked.
    if let Some(attachment) = record.get("attachment") {
        return attachment.get("prompt").filter(|_| [attachment.str("source_uuid"), record.str("uuid")].contains(&Some(key)));
    }
    // Codex.
    let payload = record.get("payload")?;
    payload.get("output").filter(|_| payload.str("call_id") == Some(key))
}

/// The bytes of a conversation's pictures, for the program that holds it.
#[derive(Debug, Default)]
pub struct Shelf {
    /// A chat's own folder. None of a conversation that goes on in a
    /// Terminal, which is kept nowhere.
    folder: Option<PathBuf>,
    /// How much it holds.
    most: u64,
    loose: Option<Loose>,
    places: HashMap<String, Whence>,
    /// Places read in with items said elsewhere, to be put on the shelf.
    waiting: Vec<(String, Place)>,
    copying: Option<std::thread::JoinHandle<()>>,
    /// What went out last, whole until its last part has gone.
    out: Vec<(String, usize, Vec<u8>)>,
}

/// The file on the shelf for picture `n` of item `id`, whose id an agent
/// may have made up.
fn named(folder: &Path, id: &str, n: usize) -> PathBuf {
    let name: String = crate::sys::sha256(id.as_bytes())[..12].iter().map(|b| format!("{b:02x}")).collect();
    folder.join(format!("picture-{name}-{n}"))
}

/// The pictures on a shelf, the oldest first: their size, and where.
fn shelved(folder: &Path) -> Vec<(SystemTime, u64, PathBuf)> {
    let Ok(entries) = std::fs::read_dir(folder) else { return Vec::new() };
    let mut all: Vec<_> = entries
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("picture-"))
        .filter_map(|e| e.metadata().ok().and_then(|m| Some((m.modified().ok()?, m.len(), e.path()))))
        .collect();
    all.sort();
    all
}

/// Puts a picture on the shelf, as one from `when`.
fn put(folder: &Path, id: &str, n: usize, bytes: &[u8], when: SystemTime) -> std::io::Result<()> {
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(folder)?;
    let path = named(folder, id, n);
    let coming = path.with_extension("part");
    let mut file = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&coming)?;
    let kept = file.write_all(bytes).and_then(|()| file.set_modified(when)).and_then(|()| std::fs::rename(&coming, &path));
    kept.inspect_err(|_| drop(std::fs::remove_file(&coming)))
}

impl Shelf {
    /// A chat's, in its folder.
    pub fn keeps(folder: Option<PathBuf>) -> Shelf {
        Shelf { folder, most: SHELF_MAX, ..Shelf::default() }
    }

    /// That of a conversation kept nowhere: what is written down nowhere
    /// else goes to files made at `path`, which lose their name at once.
    pub fn loose(path: PathBuf) -> Shelf {
        Shelf { loose: Some(Loose { path, files: VecDeque::new() }), ..Shelf::default() }
    }

    /// Takes in where the pictures of item `id` are, as its driver said.
    pub fn take(&mut self, id: &str, from: &J) {
        self.out.retain(|(out, _, _)| out != id);
        if let Some(place) = Place::read(from) {
            if self.folder.is_some() {
                self.waiting.push((id.to_owned(), place.clone()));
            }
            self.places.insert(id.to_owned(), Whence::Place(place));
            return;
        }
        // Files named: read when asked, as a Terminal's are, or put on
        // the shelf of a chat that keeps one.
        if from.get("files").is_some() {
            return self.take_files(id, from.arr("files"), from.flag("fresh"));
        }
        let all: Vec<Option<Vec<u8>>> = match (Seen::read(from), from) {
            (Some(seen), _) if self.folder.is_none() && !from.flag("fresh") => {
                self.places.insert(id.to_owned(), Whence::Seen(seen));
                return;
            }
            (Some(seen), _) => vec![seen.picture()],
            (None, J::Arr(all)) => all.iter().map(|data| crate::resume::base64(data.as_str()?.as_bytes())).collect(),
            _ => return,
        };
        self.shelve(id, all);
    }

    /// Takes in the files that item `id` names, each as `Seen` has it: of one
    /// that is `true` the picture is here already, and null is none. One of
    /// just now (`fresh`) is copied where a Terminal's are only read.
    fn take_files(&mut self, id: &str, files: &[J], fresh: bool) {
        let picture = |one: &J| Seen::read(one)?.picture();
        if self.folder.is_some() {
            return self.shelve(id, files.iter().map(picture).collect());
        }
        let before = match self.places.remove(id) {
            Some(Whence::Files(all)) => all,
            _ => Vec::new(),
        };
        let mut take = |(n, one): (usize, &J)| match one {
            J::Bool(true) => before.get(n).cloned().unwrap_or_default(),
            _ => One { seen: Seen::read(one), copy: self.loose.as_mut().filter(|_| fresh).and_then(|loose| loose.put(&picture(one)?).ok()) },
        };
        let all = files.iter().enumerate().map(&mut take).collect();
        self.places.insert(id.to_owned(), Whence::Files(all));
    }

    /// Puts the pictures of item `id` where this program keeps them.
    fn shelve(&mut self, id: &str, all: Vec<Option<Vec<u8>>>) {
        if let Some(loose) = &mut self.loose {
            let nowhere = (u64::MAX, 0, 0);
            let there = all.iter().map(|bytes| bytes.as_ref().and_then(|bytes| loose.put(bytes).ok()).unwrap_or(nowhere)).collect();
            self.places.insert(id.to_owned(), Whence::Loose(there));
            return;
        }
        let Some(folder) = &self.folder else { return };
        for (n, bytes) in all.into_iter().enumerate() {
            let Some(bytes) = bytes else { continue };
            let held = shelved(folder);
            let mut over = (held.iter().map(|(_, size, _)| size).sum::<u64>() + bytes.len() as u64).saturating_sub(self.most);
            for (_, size, oldest) in held {
                if over == 0 {
                    break;
                }
                let _ = std::fs::remove_file(oldest);
                over = over.saturating_sub(size);
            }
            // Where the disk does not take it, it is gone, and told so.
            let _ = put(folder, id, n, &bytes, SystemTime::now());
        }
    }

    /// Puts on the shelf what items said elsewhere came with, on a thread of
    /// its own, the newest first, as much as goes: their agent may clean up
    /// what it wrote.
    pub fn fill(&mut self) {
        let (Some(folder), false) = (self.folder.clone(), self.waiting.is_empty()) else { return };
        let waiting = std::mem::take(&mut self.waiting);
        let (before, most) = (self.copying.take(), self.most);
        self.copying = std::thread::Builder::new()
            .name("chat-pictures".into())
            .spawn(move || {
                let _ = before.map(std::thread::JoinHandle::join);
                let mut held: u64 = shelved(&folder).iter().map(|(_, size, _)| size).sum();
                let mut when = SystemTime::now();
                for (id, place) in waiting.into_iter().rev() {
                    for (n, bytes) in (0..MOST).map_while(|n| Some((n, place.picture(n)?))) {
                        held += bytes.len() as u64;
                        if held > most || put(&folder, &id, n, &bytes, when).is_err() {
                            return;
                        }
                        // The oldest goes first, whichever was put there first.
                        when -= Duration::from_millis(1);
                    }
                }
            })
            .ok();
    }

    /// Waits until all are on the shelf, before another program takes this
    /// one's place.
    pub fn filled(&mut self) {
        let _ = self.copying.take().map(std::thread::JoinHandle::join);
    }

    /// The part from `from` on of picture `n` of item `id`, and how large
    /// the picture is: one that was sent is the file at `path`.
    pub fn part(&mut self, id: &str, n: usize, path: Option<&str>, from: usize) -> Result<(Vec<u8>, usize), String> {
        let at = self.out.iter().position(|(out, k, _)| out == id && *k == n);
        let bytes = match at {
            Some(at) => self.out.remove(at).2,
            None => self.whole(id, n, path).filter(|bytes| facts(bytes).is_some()).ok_or(GONE)?,
        };
        let from = from.min(bytes.len());
        let part = bytes[from..bytes.len().min(from + PART)].to_vec();
        let all = bytes.len();
        if from + part.len() < all {
            self.out.push((id.to_owned(), n, bytes));
            // A few at once, as several clients ask.
            if self.out.len() > 6 {
                self.out.remove(0);
            }
        }
        Ok((part, all))
    }

    /// The same pictures, for one that reads many of them apart from the
    /// program's loop and takes in none, as a file is made of the conversation.
    pub fn apart(&self) -> Shelf {
        Shelf { folder: self.folder.clone(), most: self.most, loose: self.loose.as_ref().map(Loose::apart), places: self.places.clone(), ..Shelf::default() }
    }

    /// All of picture `n` of item `id`, and what it is: one that was sent is the
    /// file at `path`.
    pub fn all(&self, id: &str, n: usize, path: Option<&str>) -> Option<(Vec<u8>, Facts)> {
        let bytes = self.whole(id, n, path)?;
        let facts = facts(&bytes)?;
        Some((bytes, facts))
    }

    fn whole(&self, id: &str, n: usize, path: Option<&str>) -> Option<Vec<u8>> {
        let file = |path: &Path| std::fs::metadata(path).ok().filter(|m| m.is_file() && m.len() <= BYTES_MAX as u64).and_then(|_| std::fs::read(path).ok());
        if let Some(path) = path {
            return file(Path::new(path));
        }
        self.folder.as_deref().and_then(|folder| file(&named(folder, id, n))).or_else(|| match self.places.get(id)? {
            Whence::Place(place) => place.picture(n),
            Whence::Seen(seen) => seen.picture().filter(|_| n == 0),
            Whence::Files(all) => {
                let One { seen, copy } = all.get(n)?;
                copy.and_then(|copy| self.loose.as_ref()?.picture(copy)).or_else(|| seen.as_ref()?.picture())
            }
            Whence::Loose(there) => self.loose.as_ref()?.picture(*there.get(n)?),
        })
    }
}

#[cfg(test)]
mod tests;
