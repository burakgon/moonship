//! The pictures of a chat, and those about to be sent: read from a file, or
//! asked of the chat's program part by part; scaled on a thread of their
//! own, never in a frame; given to the renderer, and let go of with the chat
//! or where too many were made.

use crate::app::renderer;
use crate::chat::js::J;
use std::collections::{HashMap, HashSet, VecDeque};
use std::hash::{Hash, Hasher};
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, mpsc};
use std::time::Duration;

/// The most pixels of a picture read for a thumbnail.
const MOST: usize = 64 << 20;
/// How much is kept of what was made, and of what came of the chat's, past
/// what is in sight.
const MADE_MOST: usize = 64 << 20;
const CAME_MOST: usize = 48 << 20;
/// How many are asked of the chat at once, and the largest taken.
const AT_ONCE: usize = 3;
const LARGEST: usize = 64 << 20;
/// The largest file read for a thumbnail; how long its read may take
/// before the thumbnails after it go on without it; how many such reads
/// may hang at once before no file is read until one of them ends.
const FILE_MOST: u64 = 50 << 20;
const FILE_WAIT: Duration = Duration::from_secs(3);
const HUNG_MOST: usize = 4;

/// Which picture: the file at a path on this computer, or one of an item of
/// the chat by its number there, whose bytes the chat's program has.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Source {
    File(String),
    Item(String, usize),
}

/// A thumbnail to make: of these bytes or of those at a path, `width` by
/// `height` pixels, its corners rounded `radius` pixels.
struct Job {
    key: u64,
    bytes: Result<Arc<Vec<u8>>, PathBuf>,
    width: usize,
    height: usize,
    radius: f64,
}

/// A picture of an item: its id, and its number there.
type Which = (String, usize);

/// Which of all these one is. Two chats, or a chat and the page of new
/// work, can have the same picture as large: each has a thumbnail of its
/// own of it, that goes when they do.
struct Own(u64);

impl Default for Own {
    fn default() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        Self(NEXT.fetch_add(1, Ordering::Relaxed))
    }
}

#[derive(Default)]
pub struct Pictures {
    own: Own,
    ask: Option<mpsc::Sender<Job>>,
    done: Option<mpsc::Receiver<(u64, bool)>>,
    /// The thumbnails asked for, each with its size in bytes and the frame
    /// that drew it last, and those that could not be made.
    asked: HashMap<u64, (usize, u64)>,
    failed: HashSet<u64>,
    made: usize,
    /// Frames drawn.
    frame: u64,
    /// Of the chat's: those this frame wants that are not here, those on
    /// their way with what came of them, those that came, the one wanted
    /// last at the end, and those that are nowhere any more.
    missing: Vec<Which>,
    coming: HashMap<Which, Vec<u8>>,
    came: VecDeque<(Which, Arc<Vec<u8>>)>,
    gone: HashSet<Which>,
}

impl Pictures {
    /// The key of its thumbnail of a picture, so large.
    fn key(&self, source: &Source, width: usize, height: usize) -> u64 {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (self.own.0, source, width, height).hash(&mut h);
        h.finish()
    }

    /// A frame begins: what it does not ask for is not fetched.
    pub fn begin(&mut self) {
        self.frame += 1;
        self.missing.clear();
    }

    /// The thumbnail of a picture, `width` by `height` pixels: its key once
    /// it can be drawn; asked for if it was not. None while it is being
    /// made, or when it cannot be.
    pub fn want(&mut self, waker: &desktop::window::Waker, source: &Source, width: usize, height: usize, radius: f64) -> Option<u64> {
        let key = self.key(source, width, height);
        if self.failed.contains(&key) || width == 0 || height == 0 {
            return None;
        }
        if let Some((_, last)) = self.asked.get_mut(&key) {
            *last = self.frame;
            return renderer::has_picture(key).then_some(key);
        }
        let bytes = match source {
            Source::File(path) => Err(PathBuf::from(path)),
            Source::Item(id, n) => Ok(self.bytes(id, *n)?),
        };
        if self.ask.is_none() {
            let (ask, asked) = mpsc::channel::<Job>();
            let (answer, done) = mpsc::channel();
            let waker = waker.clone();
            std::thread::spawn(move || {
                let hung = Arc::new(AtomicUsize::new(0));
                for job in asked {
                    let made = match &job.bytes {
                        Ok(bytes) => thumbnail(bytes, job.width, job.height, job.radius),
                        Err(path) => read_in_time(path, &hung).and_then(|bytes| thumbnail(&bytes, job.width, job.height, job.radius)),
                    };
                    let ok = made.is_some();
                    if let Some(pixels) = made {
                        renderer::give_picture(job.key, job.width, job.height, pixels);
                    }
                    if answer.send((job.key, ok)).is_err() {
                        return;
                    }
                    waker.wake();
                }
            });
            (self.ask, self.done) = (Some(ask), Some(done));
        }
        self.asked.insert(key, (width * height * 4, self.frame));
        if let Some(ask) = &self.ask {
            let _ = ask.send(Job { key, bytes, width, height, radius });
        }
        None
    }

    /// The bytes of picture `n` of item `id`, asked for where they are not
    /// here.
    pub fn bytes(&mut self, id: &str, n: usize) -> Option<Arc<Vec<u8>>> {
        let which = (id.to_owned(), n);
        if let Some(at) = self.came.iter().position(|(w, _)| *w == which) {
            let one = self.came.remove(at)?;
            let bytes = one.1.clone();
            self.came.push_back(one);
            return Some(bytes);
        }
        if !self.gone.contains(&which) && !self.coming.contains_key(&which) && !self.missing.contains(&which) {
            self.missing.push(which);
        }
        None
    }

    /// Whether a picture can never be drawn here: it could not be read, or
    /// is nowhere any more.
    pub fn never(&self, source: &Source, width: usize, height: usize) -> bool {
        self.failed.contains(&self.key(source, width, height)) || matches!(source, Source::Item(id, n) if self.gone(id, *n))
    }

    /// Whether a picture of an item is nowhere any more.
    pub fn gone(&self, id: &str, n: usize) -> bool {
        self.gone.contains(&(id.to_owned(), n))
    }

    /// What to ask the chat's program for next, a few at once.
    pub fn next(&mut self) -> Vec<J> {
        let free = AT_ONCE.saturating_sub(self.coming.len()).min(self.missing.len());
        let next: Vec<Which> = self.missing.drain(..free).collect();
        next.into_iter()
            .map(|which| {
                let request = asking(&which, 0);
                self.coming.insert(which, Vec::new());
                request
            })
            .collect()
    }

    /// Takes in a part that came; what to ask for after it, and whether
    /// there is something new to draw.
    pub fn heard(&mut self, request: &J, answer: &J) -> (Option<J>, bool) {
        let which = (request.str("id").unwrap_or_default().to_owned(), request.num("n").unwrap_or(0.) as usize);
        let Some(held) = self.coming.get_mut(&which) else { return (None, false) };
        let all = answer.num("bytes").unwrap_or(0.) as usize;
        let part = answer.str("data").and_then(|data| crate::resume::base64(data.as_bytes())).unwrap_or_default();
        let follows = answer.num("from") == Some(held.len() as f64) && !part.is_empty() && held.len() + part.len() <= all && all <= LARGEST;
        if !follows {
            self.coming.remove(&which);
            self.gone.insert(which);
            return (None, true);
        }
        held.extend_from_slice(&part);
        if held.len() < all {
            return (Some(asking(&which, held.len())), false);
        }
        let bytes = self.coming.remove(&which).unwrap_or_default();
        self.came.push_back((which, Arc::new(bytes)));
        while self.came.len() > 1 && self.came.iter().map(|(_, b)| b.len()).sum::<usize>() > CAME_MOST {
            self.came.pop_front();
        }
        (None, true)
    }

    /// The chat is out of sight: only what was in it last stays.
    pub fn rests(&mut self) {
        let last = self.frame;
        let gone: Vec<u64> = self.asked.extract_if(|_, (_, drawn)| *drawn < last).map(|(key, _)| key).collect();
        renderer::forget_pictures(&gone);
        self.came = VecDeque::new();
    }

    /// Another program holds the chat: what it was asked is asked again,
    /// and what the last one did not have, too.
    pub fn renew(&mut self) {
        self.coming.clear();
        self.gone.clear();
    }

    /// How many thumbnails were asked for, made, and could not be.
    pub fn counts(&self) -> (usize, usize, usize) {
        (self.asked.len(), self.made, self.failed.len())
    }

    /// Takes in what was made meanwhile; whether to draw again.
    pub fn poll(&mut self) -> bool {
        let Some(done) = &self.done else { return false };
        let mut any = false;
        while let Ok((key, ok)) = done.try_recv() {
            if ok {
                self.made += 1;
            } else {
                self.failed.insert(key);
            }
            any = true;
        }
        // Past what is kept, those longest out of sight go.
        let mut held: usize = self.asked.values().map(|(size, _)| size).sum();
        if any && held > MADE_MOST {
            let mut out: Vec<(u64, u64, usize)> = self.asked.iter().filter(|(_, (_, last))| last + 1 < self.frame).map(|(key, (size, last))| (*last, *key, *size)).collect();
            out.sort_unstable();
            for (_, key, size) in out {
                if held <= MADE_MOST {
                    break;
                }
                held -= size;
                self.asked.remove(&key);
                renderer::forget_pictures(&[key]);
            }
        }
        any
    }
}

fn asking((id, n): &Which, from: usize) -> J {
    J::obj().with("do", "picture").with("id", id.as_str()).with("n", *n).with("from", from)
}

/// The folder of pictures kept as files for a while: this person's alone.
pub fn folder() -> std::io::Result<PathBuf> {
    use std::os::unix::fs::DirBuilderExt;
    let folder = crate::runtime::Runtime::locate().dir.join("pictures");
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&folder)?;
    Ok(folder)
}

/// What the file of a picture is called by its kind, if it is one.
fn extension(bytes: &[u8]) -> Option<&'static str> {
    Some(match crate::chat::pictures::facts(bytes)?.kind {
        "image/png" => "png",
        "image/jpeg" => "jpg",
        "image/gif" => "gif",
        _ => "webp",
    })
}

/// The name for a file of a picture that is called `name`: its own, with the
/// ending of what it is where it has another or none.
pub fn file_name(name: &str, bytes: &[u8]) -> String {
    let name: String = name.trim().chars().map(|c| if c == '/' || c.is_control() { '-' } else { c }).take(120).collect();
    let name = name.trim_start_matches('.');
    let kind = extension(bytes).unwrap_or("png");
    let (stem, ending) = name.rsplit_once('.').unwrap_or((name, ""));
    let ending = ending.to_ascii_lowercase();
    match () {
        () if name.is_empty() => format!("Picture.{kind}"),
        () if ending == kind || ending == "jpeg" && kind == "jpg" => name.to_owned(),
        // Another picture's ending, or words with a point in them.
        () if matches!(ending.as_str(), "png" | "jpg" | "jpeg" | "gif" | "webp") => format!("{stem}.{kind}"),
        () => format!("{name}.{kind}"),
    }
}

/// Keeps a picture as a file the system can open, named as it is called and
/// as what it is; those of before yesterday go.
pub fn kept(name: &str, bytes: &[u8]) -> std::io::Result<PathBuf> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let folder = folder()?;
    for old in std::fs::read_dir(&folder)?.flatten() {
        if old.metadata().and_then(|m| m.modified()).is_ok_and(|at| at.elapsed().is_ok_and(|age| age > std::time::Duration::from_secs(86_400))) {
            let _ = std::fs::remove_file(old.path());
        }
    }
    let extension = extension(bytes).ok_or_else(|| std::io::Error::other("not a picture"))?;
    let stem: String = name.rsplit_once('.').map_or(name, |(stem, _)| stem).chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '-' }).take(60).collect();
    let mark: String = crate::sys::sha256(bytes)[..3].iter().map(|b| format!("{b:02x}")).collect();
    let path = folder.join(format!("{}-{mark}.{extension}", if stem.trim_matches('-').is_empty() { "picture" } else { stem.trim_matches('-') }));
    std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&path)?.write_all(bytes)?;
    Ok(path)
}

impl Drop for Pictures {
    fn drop(&mut self) {
        let keys: Vec<u64> = self.asked.keys().copied().collect();
        renderer::forget_pictures(&keys);
    }
}

/// A picture's pixels as they are seen, where they lie another `way`.
pub(crate) fn upright(width: usize, height: usize, pixels: Vec<u8>, way: u32) -> (usize, usize, Vec<u8>) {
    if !(2..=8).contains(&way) || pixels.len() != width * height * 4 {
        return (width, height, pixels);
    }
    let (w, h) = if way > 4 { (height, width) } else { (width, height) };
    let mut out = Vec::with_capacity(pixels.len());
    for y in 0..h {
        for x in 0..w {
            let (sx, sy) = match way {
                2 => (width - 1 - x, y),
                3 => (width - 1 - x, height - 1 - y),
                4 => (x, height - 1 - y),
                5 => (y, x),
                6 => (y, height - 1 - x),
                7 => (width - 1 - y, height - 1 - x),
                _ => (width - 1 - y, x),
            };
            let at = (sy * width + sx) * 4;
            out.extend_from_slice(&pixels[at..at + 4]);
        }
    }
    (w, h, out)
}

/// A picture's pixels made `width` by `height`: the middle of it, as much
/// as fills that shape, each pixel the average of those it covers, its
/// corners rounded `radius` pixels; red, green, blue and alpha multiplied
/// by alpha, as a texture takes them.
pub fn thumbnail(bytes: &[u8], width: usize, height: usize, radius: f64) -> Option<Vec<u8>> {
    let (sw, sh, source) = desktop::png::render(bytes, MOST).ok()?;
    let (sw, sh, source) = upright(sw, sh, source, crate::chat::pictures::way(bytes));
    if sw == 0 || sh == 0 {
        return None;
    }
    // As much of the middle as has the thumbnail's shape.
    let (cw, ch) = if sw * height > sh * width { ((sh * width / height).max(1), sh) } else { (sw, (sw * height / width).max(1)) };
    let (ox, oy) = ((sw - cw) / 2, (sh - ch) / 2);
    let mut out = vec![0u8; width * height * 4];
    for ty in 0..height {
        let y0 = oy + ty * ch / height;
        let y1 = (oy + (ty + 1) * ch / height).max(y0 + 1).min(sh);
        for tx in 0..width {
            let x0 = ox + tx * cw / width;
            let x1 = (ox + (tx + 1) * cw / width).max(x0 + 1).min(sw);
            let mut sum = [0u32; 4];
            for y in y0..y1 {
                let row = &source[(y * sw + x0) * 4..(y * sw + x1) * 4];
                for px in row.as_chunks::<4>().0 {
                    for (total, &c) in sum.iter_mut().zip(px) {
                        *total += u32::from(c);
                    }
                }
            }
            let n = ((y1 - y0) * (x1 - x0)) as u32;
            let at = (ty * width + tx) * 4;
            for (c, total) in sum.iter().enumerate() {
                out[at + c] = (total / n) as u8;
            }
        }
    }
    round(&mut out, width, height, radius);
    Some(out)
}

/// Makes the corners round: what lies outside goes clear, its edge soft.
pub(super) fn round(pixels: &mut [u8], width: usize, height: usize, radius: f64) {
    let r = radius.min(width as f64 / 2.).min(height as f64 / 2.);
    if r <= 0. {
        return;
    }
    let span = r.ceil() as usize;
    for y in 0..span.min(height) {
        for x in 0..span.min(width) {
            // How far the pixel's middle lies outside the corner's circle.
            let (dx, dy) = (r - (x as f64 + 0.5), r - (y as f64 + 0.5));
            let cover = (r - (dx * dx + dy * dy).sqrt() + 0.5).clamp(0., 1.);
            if cover >= 1. {
                continue;
            }
            for (cx, cy) in [(x, y), (width - 1 - x, y), (x, height - 1 - y), (width - 1 - x, height - 1 - y)] {
                let at = (cy * width + cx) * 4;
                for c in 0..4 {
                    pixels[at + c] = (f64::from(pixels[at + c]) * cover).round() as u8;
                }
            }
        }
    }
}

/// The bytes of a picture's file, read on a thread of their own and waited
/// for `FILE_WAIT` at most, so that a file that hangs (on a network that
/// went away) holds up no other thumbnail. Reads still hanging are counted
/// in `hung`; while there are `HUNG_MOST` of them, no file is read.
fn read_in_time(path: &Path, hung: &Arc<AtomicUsize>) -> Option<Vec<u8>> {
    if hung.load(Ordering::Acquire) >= HUNG_MOST {
        return None;
    }
    let (give, take) = mpsc::channel();
    let (path, reading) = (path.to_owned(), hung.clone());
    hung.fetch_add(1, Ordering::AcqRel);
    let started = std::thread::Builder::new().name("moonship-picture-file".into()).spawn(move || {
        let bytes = file_bytes(&path);
        reading.fetch_sub(1, Ordering::AcqRel);
        let _ = give.send(bytes);
    });
    if started.is_err() {
        hung.fetch_sub(1, Ordering::AcqRel);
        return None;
    }
    take.recv_timeout(FILE_WAIT).ok().flatten()
}

/// The bytes of a picture's file: only a regular file of at most
/// `FILE_MOST`, or a link followed once to one. A pipe, a device, a folder,
/// a link to a link or a larger file is not read.
fn file_bytes(path: &Path) -> Option<Vec<u8>> {
    let mut path = path.to_owned();
    let mut meta = std::fs::symlink_metadata(&path).ok()?;
    if meta.file_type().is_symlink() {
        let to = std::fs::read_link(&path).ok()?;
        path = match path.parent() {
            Some(folder) => folder.join(to),
            None => to,
        };
        meta = std::fs::symlink_metadata(&path).ok()?;
    }
    if !meta.file_type().is_file() || meta.len() > FILE_MOST {
        return None;
    }
    let file = std::fs::File::open(&path).ok()?;
    // What was opened is asked again, should the path have changed since.
    let opened = file.metadata().ok()?;
    if !opened.is_file() || opened.len() > FILE_MOST {
        return None;
    }
    let mut bytes = Vec::new();
    file.take(FILE_MOST + 1).read_to_end(&mut bytes).ok()?;
    (bytes.len() as u64 <= FILE_MOST).then_some(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A picture is kept under the name it is called by, as what it is.
    #[test]
    fn the_file_of_a_picture_has_its_name_and_the_ending_of_what_it_is() {
        let png = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR\0\0\0\x01\0\0\0\x01\x08\x02\0\0\0";
        let gif = b"GIF89a\x01\0\x01\0\0\0\0";
        for (name, bytes, file) in [
            ("home page.png", &png[..], "home page.png"),
            ("Ekran görüntüsü 12.45.PNG", png, "Ekran görüntüsü 12.45.PNG"),
            ("moving.png", gif, "moving.gif"),
            ("Pasted Picture", png, "Pasted Picture.png"),
            ("before v1.2", png, "before v1.2.png"),
            ("../a/b.png", png, "-a-b.png"),
            (".hidden.png", png, "hidden.png"),
            (" \n ", png, "Picture.png"),
        ] {
            assert_eq!(file_name(name, bytes), file, "{name:?}");
        }
    }

    #[test]
    fn a_pictures_file_is_read_only_when_it_is_a_regular_file_of_at_most_50_mb() {
        let folder = std::env::temp_dir().join(format!("ms-picture-files-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join("a.png");
        std::fs::write(&file, b"picture").unwrap();
        assert_eq!(file_bytes(&file).as_deref(), Some(&b"picture"[..]));
        // A link is followed once, and only to a regular file.
        std::os::unix::fs::symlink("a.png", folder.join("link.png")).unwrap();
        assert_eq!(file_bytes(&folder.join("link.png")).as_deref(), Some(&b"picture"[..]));
        std::os::unix::fs::symlink("link.png", folder.join("twice.png")).unwrap();
        assert_eq!(file_bytes(&folder.join("twice.png")), None);
        std::os::unix::fs::symlink(&folder, folder.join("folder.png")).unwrap();
        assert_eq!(file_bytes(&folder.join("folder.png")), None);
        // Larger than 50 MB: not read, however little of it is written.
        let large = folder.join("large.png");
        std::fs::File::create(&large).unwrap().set_len(FILE_MOST + 1).unwrap();
        assert_eq!(file_bytes(&large), None);
        // A pipe is never opened, so nothing waits for its writer.
        let pipe = folder.join("pipe.png");
        assert!(std::process::Command::new("mkfifo").arg(&pipe).status().unwrap().success());
        let hung = Arc::new(AtomicUsize::new(0));
        assert!(crate::patience::at_once(FILE_WAIT, || assert_eq!(read_in_time(&pipe, &hung), None)), "the pipe was waited for");
        assert_eq!(read_in_time(&file, &hung).as_deref(), Some(&b"picture"[..]));
        assert_eq!(hung.load(Ordering::Acquire), 0);
        // While reads hang, the files after them are not read at all.
        hung.store(HUNG_MOST, Ordering::Release);
        assert_eq!(read_in_time(&file, &hung), None);
        std::fs::remove_dir_all(&folder).unwrap();
    }

    /// The page of new work had the picture a chat has, and took it along as
    /// it closed: the chat showed none in its place from then on.
    #[test]
    fn a_picture_that_two_have_stays_with_the_one_when_the_other_goes() {
        let mut both = [Pictures::default(), Pictures::default()];
        for source in [Source::File("/tmp/a.png".into()), Source::Item("i1".into(), 0)] {
            let keys = both.each_mut().map(|one| {
                let key = one.key(&source, 1, 1);
                one.asked.insert(key, (4, 0));
                renderer::give_picture(key, 1, 1, vec![0; 4]);
                key
            });
            assert!(keys.iter().all(|key| renderer::has_picture(*key)));
            both[0] = Pictures::default();
            assert_eq!(keys.map(renderer::has_picture), [false, true]);
        }
    }

    #[test]
    fn a_photograph_is_turned_the_way_it_was_held() {
        // Three by two, each pixel its number; the corner that is stored
        // first is where Exif says it is seen.
        let pixels: Vec<u8> = (0..6u8).flat_map(|n| [n, 0, 0, 255]).collect();
        let seen = |way: u32| {
            let (w, h, out) = upright(3, 2, pixels.clone(), way);
            (w, h, out.as_chunks::<4>().0.iter().map(|px| px[0]).collect::<Vec<_>>())
        };
        assert_eq!(seen(1), (3, 2, vec![0, 1, 2, 3, 4, 5]));
        assert_eq!(seen(2), (3, 2, vec![2, 1, 0, 5, 4, 3]));
        assert_eq!(seen(3), (3, 2, vec![5, 4, 3, 2, 1, 0]));
        assert_eq!(seen(4), (3, 2, vec![3, 4, 5, 0, 1, 2]));
        assert_eq!(seen(5), (2, 3, vec![0, 3, 1, 4, 2, 5]));
        assert_eq!(seen(6), (2, 3, vec![3, 0, 4, 1, 5, 2]));
        assert_eq!(seen(7), (2, 3, vec![5, 2, 4, 1, 3, 0]));
        assert_eq!(seen(8), (2, 3, vec![2, 5, 1, 4, 0, 3]));
        assert_eq!(seen(9), seen(1));
    }

    #[test]
    fn a_picture_comes_part_by_part_a_few_at_once_and_only_while_it_is_in_sight() {
        let mut p = Pictures::default();
        p.begin();
        for n in 0..5 {
            assert!(p.bytes("a", n).is_none());
            // Wanted twice in a frame, it is asked for once.
            assert!(p.bytes("a", n).is_none());
        }
        let asked = p.next();
        assert_eq!(asked.iter().map(J::text).collect::<Vec<_>>(), (0..3).map(|n| format!(r#"{{"do":"picture","id":"a","n":{n},"from":0}}"#)).collect::<Vec<_>>());
        assert!(p.next().is_empty());
        let part = |from: usize, bytes: &[u8], all: usize| J::obj().with("type", "image/png").with("bytes", all).with("from", from).with("data", crate::resume::encoded(bytes));
        let (more, new) = p.heard(&asked[0], &part(0, b"abc", 5));
        assert!(!new && p.bytes("a", 0).is_none());
        let (none, new) = p.heard(&more.unwrap(), &part(3, b"de", 5));
        assert!(none.is_none() && new);
        assert_eq!(p.bytes("a", 0).as_deref(), Some(&b"abcde".to_vec()));
        // Scrolled on, only what is in sight comes next.
        p.begin();
        assert!(p.bytes("b", 0).is_none());
        assert_eq!(p.next().iter().map(|j| j.str("id").unwrap().to_owned()).collect::<Vec<_>>(), ["b"]);
        // An answer that says there is none, one out of its order and one
        // longer than it said are the end of it; a stray one is nothing.
        let error = J::obj().with("error", "The picture is no longer there.");
        assert!(p.heard(&asked[1], &error).1 && p.gone("a", 1) && p.bytes("a", 1).is_none());
        assert!(p.heard(&asked[2], &part(9, b"abc", 20)).1 && p.gone("a", 2));
        assert!(!p.heard(&asked[2], &part(0, b"abc", 20)).1);
        p.begin();
        assert!(p.bytes("a", 1).is_none() && p.missing.is_empty(), "what is gone is not asked for again");
        p.renew();
        assert!(p.bytes("a", 1).is_none() && p.missing.len() == 1, "until another program answers");
    }

    #[test]
    fn corners_go_clear_and_the_middle_stays() {
        let mut pixels = vec![255u8; 20 * 10 * 4];
        round(&mut pixels, 20, 10, 4.);
        assert_eq!(pixels[3], 0, "the very corner is clear");
        assert_eq!(pixels[(5 * 20 + 10) * 4 + 3], 255, "the middle is whole");
        let edge = pixels[(4 * 20) * 4 + 3];
        assert_eq!(edge, 255, "past the radius, the edge is whole");
    }
}
