//! Files that go with words: over the field of a chat's composer, and over
//! the New Workspace card's. A picture shows as itself, another file as its
//! symbol, each with its name, its size or how far it got, and an × to take
//! it off.

use crate::app::{
    card::{Paint, tint},
    glyphs::Style,
    icons::Icon,
    renderer::{Align, Mark},
    sidebar::Rect,
    theme::Theme,
};
use std::path::PathBuf;

/// A file's tile over the field, and a picture's own in it, in points.
pub const TILE: f64 = 52.;
pub const THUMB: f64 = 44.;
/// The widest a tile is, and the least of a name it keeps where they share
/// too little room.
const WIDEST: f64 = 240.;
const NAME_LEAST: f64 = 28.;
const SPACE: f64 = 7.;
/// The largest part of a file said at once: under 3 MB once in base64.
const PART: usize = 2 << 20;

/// A file that goes with the next message.
#[derive(Debug, Clone)]
pub struct File {
    pub name: String,
    pub kind: String,
    pub bytes: u64,
    pub path: PathBuf,
    /// Its id where it is sent, once it was taken, and how much of it is
    /// there.
    pub id: Option<String>,
    pub sent: u64,
    pub failed: Option<String>,
    /// The key of the request under way for it.
    pub asking: Option<String>,
}

impl File {
    pub fn of(path: &str) -> Option<File> {
        let meta = std::fs::metadata(path).ok().filter(|m| m.is_file())?;
        let name = std::path::Path::new(path).file_name()?.to_string_lossy().into_owned();
        Some(File { kind: kind_of(&name).into(), name, bytes: meta.len(), path: path.into(), id: None, sent: 0, failed: None, asking: None })
    }

    pub fn ready(&self) -> bool {
        self.id.is_some() && self.sent >= self.bytes && self.failed.is_none()
    }

    pub fn picture(&self) -> bool {
        self.kind.starts_with("image/")
    }

    /// The next part of it to say, from where it got to.
    pub fn part(&self) -> Option<String> {
        use std::io::{Read, Seek};
        let mut f = std::fs::File::open(&self.path).ok()?;
        f.seek(std::io::SeekFrom::Start(self.sent)).ok()?;
        let mut buf = vec![0; PART.min((self.bytes - self.sent) as usize)];
        f.read_exact(&mut buf).ok()?;
        Some(crate::resume::encoded(&buf))
    }

    /// What its tile says under its name: why it did not go, how far it got
    /// while it goes, or else its size.
    pub fn says(&self) -> String {
        match &self.failed {
            Some(why) => why.clone(),
            None if self.ready() || self.id.is_none() && self.asking.is_none() => bytes(self.bytes),
            None => format!("{} %", (self.sent * 100).checked_div(self.bytes.max(1)).unwrap_or(0)),
        }
    }
}

/// The type a file is said to be of, by its name.
fn kind_of(name: &str) -> &'static str {
    match name.rsplit('.').next().unwrap_or_default().to_ascii_lowercase().as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "heic" => "image/heic",
        "pdf" => "application/pdf",
        "txt" | "md" | "rs" | "swift" | "kt" | "py" | "js" | "ts" | "json" | "toml" | "yaml" | "yml" | "sh" | "log" | "csv" => "text/plain",
        _ => "application/octet-stream",
    }
}

/// Whether another file can go with those there: at most 20 with one
/// message, none larger than 50 MB.
pub fn admit(files: &[File], file: &File) -> Result<(), String> {
    if files.len() >= crate::uploads::MOST {
        return Err(format!("A message takes at most {} files.", crate::uploads::MOST));
    }
    if file.bytes > crate::uploads::FILE_MAX {
        return Err(format!("{} is larger than {} MB.", file.name, crate::uploads::FILE_MAX >> 20));
    }
    Ok(())
}

/// A file's size, as people say it.
pub fn bytes(n: u64) -> String {
    match n {
        0..1000 => format!("{n} bytes"),
        1000..1_000_000 => format!("{} KB", n.div_ceil(1000)),
        _ => format!("{:.1} MB", n as f64 / 1e6),
    }
}

/// Where a picture's tile has it and where another file's has its symbol:
/// the name begins after it.
fn lead(thumb: bool) -> f64 {
    if thumb { 4. + THUMB + 9. } else { 11. + 15. + 9. }
}

/// How wide each tile is, in points, for them to share `room`: each as its
/// name and what it says need, at most 240; where that is more than the
/// room, the longest give way first, down to a little of their name.
fn widths(files: &[File], thumbs: &[Option<u64>], room: f64) -> Vec<f64> {
    let mut widths: Vec<f64> = files
        .iter()
        .enumerate()
        .map(|(n, f)| (Style::Entry.wide(&f.name).max(Style::Note.wide(&f.says())) + lead(thumbs.get(n).copied().flatten().is_some()) + 9.).min(WIDEST))
        .collect();
    let least: Vec<f64> = (0..files.len()).map(|n| lead(thumbs.get(n).copied().flatten().is_some()) + NAME_LEAST + 8.).collect();
    let room = room - SPACE * files.len().saturating_sub(1) as f64;
    // The longest is cut to the next longest, until all fit or none can
    // give more.
    while widths.iter().sum::<f64>() > room + 0.5 {
        let over = widths.iter().sum::<f64>() - room;
        let Some(top) = widths.iter().enumerate().filter(|(n, w)| **w > least[*n] + 0.5).map(|(_, w)| *w).reduce(f64::max) else { break };
        let next = widths.iter().copied().filter(|w| *w < top - 0.5).reduce(f64::max).unwrap_or(0.);
        let at_top: Vec<usize> = (0..widths.len()).filter(|&n| widths[n] >= top - 0.5 && widths[n] > least[n] + 0.5).collect();
        let cut = ((top - next).min(over / at_top.len() as f64)).max(0.5);
        for n in at_top {
            widths[n] = (widths[n] - cut).max(least[n]);
        }
    }
    widths
}

/// Where each tile is, in pixels, laid out from `x` and `y` in `width`
/// pixels.
pub fn tiles(files: &[File], thumbs: &[Option<u64>], x: i32, y: i32, width: i32, scale: f64) -> Vec<Rect> {
    let px = |v: f64| (v * scale).round() as i32;
    let mut x = x;
    widths(files, thumbs, f64::from(width) / scale)
        .into_iter()
        .map(|w| {
            let tile = Rect { x, y, width: px(w), height: px(TILE) };
            x += tile.width + px(SPACE);
            tile
        })
        .collect()
}

/// Where a tile's × is: on its corner.
pub fn unfile(tile: Rect, scale: f64) -> Rect {
    let px = |v: f64| (v * scale).round() as i32;
    Rect { x: tile.x + tile.width - px(12.), y: tile.y - px(5.), width: px(17.), height: px(17.) }
}

/// Draws the files over a field, from `x` and `y` in pixels, in `width`
/// pixels; where each one's × is.
pub fn paint(p: &mut Paint<'_, '_>, t: &Theme, files: &[File], thumbs: &[Option<u64>], x: i32, y: i32, width: i32) -> Vec<(usize, Rect)> {
    let scale = p.scale;
    let px = |v: f64| (v * scale).round() as i32;
    let c = &t.chrome;
    let mut boxes = vec![];
    for (n, (file, tile)) in files.iter().zip(tiles(files, thumbs, x, y, width, scale)).enumerate() {
        let says = file.says();
        let thumb = thumbs.get(n).copied().flatten();
        let lead = lead(thumb.is_some());
        p.fill(tile, 11., tint(c.label, 0x14));
        match thumb {
            Some(key) => p.marks.push(Mark::Picture { key, x: tile.x + px(4.), y: tile.y + px(4.), width: px(THUMB) as u16, height: px(THUMB) as u16 }),
            None => p.sized(Rect { x: tile.x + px(11.), width: px(15.), ..tile }, if file.picture() { Icon::Picture } else { Icon::File }, 15., c.secondary),
        }
        let words = Rect { x: tile.x + px(lead), y: tile.y + px(9.), width: tile.width - px(lead + 8.), height: px(18.) };
        p.text(words, &file.name, Style::Entry, Align::Start, c.label);
        p.text(Rect { y: words.y + px(18.), height: px(14.), ..words }, &says, Style::Note, Align::Start, if file.failed.is_some() { c.status[4] } else { c.tertiary });
        let x_box = unfile(tile, scale);
        p.fill(x_box, 8.5, tint(c.label, 0xff));
        p.sized(x_box, Icon::Close, 11., t.background);
        boxes.push((n, x_box));
    }
    boxes
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(name: &str) -> File {
        File { name: name.into(), kind: kind_of(name).into(), bytes: 412_000, path: name.into(), id: None, sent: 0, failed: None, asking: None }
    }

    #[test]
    fn sizes_read_as_people_say_them() {
        assert_eq!(bytes(412_000), "412 KB");
        assert_eq!(bytes(1_500_000), "1.5 MB");
    }

    #[test]
    fn tiles_share_a_narrow_room_and_the_longest_names_give_way_first() {
        let files = [file("a-very-long-name-of-a-screenshot-taken-today.png"), file("b.png"), file("notes.pdf")];
        let thumbs = [Some(1), Some(2), None];
        let wide = widths(&files, &thumbs, 2000.);
        assert_eq!(wide[0], WIDEST, "at most 240 points");
        let narrow = widths(&files, &thumbs, 400.);
        assert!(narrow.iter().sum::<f64>() + 2. * SPACE <= 400.5, "{narrow:?}");
        // The short ones keep what they need.
        assert_eq!((narrow[1], narrow[2]), (wide[1], wide[2]), "{narrow:?}");
        // Too little room for all: each keeps a little of its name.
        let least = widths(&files, &thumbs, 100.);
        assert!(least.iter().zip(&thumbs).all(|(w, t)| *w >= lead(t.is_some()) + NAME_LEAST + 8. - 0.01), "{least:?}");
    }

    #[test]
    fn a_tile_tells_its_size_until_it_goes_and_then_how_far_it_got() {
        let mut f = file("a.png");
        assert_eq!(f.says(), "412 KB");
        f.asking = Some("k".into());
        assert_eq!(f.says(), "0 %");
        (f.asking, f.id, f.sent) = (None, Some("f1".into()), 206_000);
        assert_eq!(f.says(), "50 %");
        f.sent = f.bytes;
        assert_eq!(f.says(), "412 KB");
        f.failed = Some("Not taken".into());
        assert_eq!(f.says(), "Not taken");
    }
}
