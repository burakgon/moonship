//! A picture file in a diff: as it was and as it is, side by side, each
//! with its size in pixels and in bytes. Read through the Core of the
//! computer the files are on and decoded off the window's thread.
use crate::app::renderer;
use crate::review::{self, Answer, File};

/// What a picture's name ends in.
const NAMES: [&str; 10] = ["png", "jpg", "jpeg", "gif", "bmp", "tif", "tiff", "webp", "heic", "ico"];
/// The most pixels decoded, and the longest side given to the screen.
const MOST_PIXELS: usize = 40_000_000;
const SIDE: usize = 2048;
/// What is said for a side whose computer did not know what it was asked for.
const OLDER: &str = "Update Moonship on that computer to see pictures here";

pub(super) fn picture_name(path: &str) -> bool {
    path.rsplit_once('.').is_some_and(|(_, end)| NAMES.iter().any(|name| name.eq_ignore_ascii_case(end)))
}

/// Whether a file was refused for having no lines: a picture may be shown
/// in their place.
pub(super) fn no_lines(reason: &str) -> bool {
    review::binary(reason)
}

pub(super) struct Picture {
    pub key: u64,
    pub width: usize,
    pub height: usize,
    /// Of the file, as it is stored.
    pub bytes: usize,
}

impl Drop for Picture {
    fn drop(&mut self) {
        renderer::forget_pictures(&[self.key]);
    }
}

/// One side: a picture, none (the file was added or deleted), or why it
/// cannot be shown.
pub(super) enum Side {
    Shown(Picture),
    None,
    Not(&'static str),
}

pub(super) struct Pair {
    pub before: Side,
    pub after: Side,
}

impl Pair {
    /// Whether a side of it did not come, as what a line that is lost was to
    /// bring.
    pub fn cut_off(&self) -> bool {
        [&self.before, &self.after].iter().any(|side| matches!(side, Side::Not(OLDER | super::LOST)))
    }
}

/// Both sides, each asked with `fetch(after)`.
pub(super) fn read(file: &File, fetch: impl Fn(bool) -> Result<Answer, &'static str>) -> Pair {
    let side = |after: bool| {
        if (after && file.status == 'D') || (!after && matches!(file.status, 'A' | '?')) {
            return Side::None;
        }
        match fetch(after) {
            Ok(Answer::Picture(bytes)) if bytes.is_empty() => Side::None,
            Ok(Answer::Picture(bytes)) => decode(&bytes).map_or(Side::Not("A picture that can’t be shown here"), Side::Shown),
            Ok(_) => Side::Not("The computer did not send it"),
            Err(reason) if review::older(reason) => Side::Not(OLDER),
            Err(reason) => Side::Not(review::in_words(reason)),
        }
    };
    Pair { before: side(false), after: side(true) }
}

fn decode(data: &[u8]) -> Option<Picture> {
    let (width, height, pixels) = desktop::png::render(data, MOST_PIXELS).ok()?;
    let (width, height, pixels) = crate::app::talk::pictures::upright(width, height, pixels, crate::chat::pictures::way(data));
    let (width, height, pixels) = smaller(width, height, pixels);
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let key = 0xd1ff_0000_0000_0000 | NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let (shown_width, shown_height) = (width, height);
    renderer::give_picture(key, width, height, pixels);
    Some(Picture { key, width: shown_width, height: shown_height, bytes: data.len() })
}

/// A picture no wider nor taller than `SIDE`, each pixel the average of
/// those it stands for.
fn smaller(width: usize, height: usize, pixels: Vec<u8>) -> (usize, usize, Vec<u8>) {
    let k = width.max(height).div_ceil(SIDE);
    if k <= 1 {
        return (width, height, pixels);
    }
    let (w, h) = (width / k, height / k);
    let mut out = Vec::with_capacity(w * h * 4);
    for y in 0..h {
        for x in 0..w {
            let mut sum = [0u32; 4];
            for dy in 0..k {
                for dx in 0..k {
                    let at = ((y * k + dy) * width + x * k + dx) * 4;
                    if let Some(px) = pixels.get(at..at + 4) {
                        for (total, &c) in sum.iter_mut().zip(px) {
                            *total += u32::from(c);
                        }
                    }
                }
            }
            out.extend(sum.map(|total| (total / (k * k) as u32) as u8));
        }
    }
    (w, h, out)
}

/// A size in bytes as a person reads it.
pub(super) fn size(bytes: usize) -> String {
    match bytes {
        0..1024 => format!("{bytes} bytes"),
        1024..1_048_576 => format!("{} KB", bytes.div_ceil(1024)),
        _ => format!("{:.1} MB", bytes as f64 / 1_048_576.),
    }
}
