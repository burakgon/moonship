//! Files that go with words: over the field of a chat's composer, and over
//! the New Work page's. A picture shows as itself, another file as its
//! symbol, each with its name, its size or how far it got, and an × to take
//! it off.

use crate::app::{
    as_jpeg::{self, Making},
    card::{Paint, tint},
    glyphs::Style,
    icons::Icon,
    renderer::{Align, Mark},
    sidebar::Rect,
    theme::Theme,
};
use desktop::window::Waker;
use std::path::{Path, PathBuf};

/// A file's tile over the field, and a picture's own in it, in points.
pub const TILE: f64 = 52.;
pub const THUMB: f64 = 44.;
/// The widest a tile is; how much of a name a row keeps before a tile goes
/// on to the next row; and the least of a name a tile alone in its row
/// keeps where there is too little room.
const WIDEST: f64 = 320.;
const NAME_KEPT: f64 = 96.;
const NAME_LEAST: f64 = 28.;
/// The most rows in which each tile keeps a fair part of its name.
const ROWS_FAIR: usize = 3;
/// Between tiles, and between their rows.
const SPACE: f64 = 7.;
const ROW_SPACE: f64 = 8.;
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
    /// It is on the chat's computer already, at `path` there: a file of a
    /// message sent before or waiting (0.29).
    pub there: bool,
    /// A long paste kept as a file of this computer, and how many lines it
    /// has.
    pub pasted: Option<usize>,
    /// The JPEG that goes in the place of a picture no model is shown as it
    /// is (0.48).
    pub jpeg: Option<Jpeg>,
    /// The words of its place in the message, "[photo.jpg]", where it has one
    /// there (0.52).
    pub mark: Option<String>,
    /// When it was changed last as it was put there.
    pub changed: Option<std::time::SystemTime>,
}

/// It is being made; or it was, and the file is it, where the person's own
/// is at this path.
#[derive(Debug, Clone)]
pub enum Jpeg {
    Comes(Making),
    Of(PathBuf),
}

impl File {
    pub fn of(path: &str) -> Option<File> {
        let meta = std::fs::metadata(path).ok().filter(|m| m.is_file())?;
        let name = std::path::Path::new(path).file_name()?.to_string_lossy().into_owned();
        Some(File { kind: kind_of(&name).into(), name, bytes: meta.len(), path: path.into(), id: None, sent: 0, failed: None, asking: None, there: false, pasted: None, jpeg: None, mark: None, changed: meta.modified().ok() })
    }

    /// A file on the chat's computer, as the `files` of a message or a draft
    /// name it. Another may have written them: all of it is only shown here,
    /// or told back to that computer, and nothing of it is a place on this
    /// one. A long paste is kept on the computer it was pasted on.
    pub fn there_of(j: &crate::chat::js::J) -> Option<File> {
        let path = j.str("path").filter(|p| !p.is_empty())?;
        let name = j.str("name").map(str::to_owned).or_else(|| std::path::Path::new(path).file_name().map(|n| n.to_string_lossy().into_owned()))?;
        let bytes = j.num("bytes").unwrap_or(0.).max(0.) as u64;
        let kind = j.str("type").map_or_else(|| kind_of(&name).to_owned(), str::to_owned);
        Some(File { kind, name, bytes, path: path.into(), id: None, sent: bytes, failed: None, asking: None, there: true, pasted: None, jpeg: None, mark: crate::app::talk::placed::told(j), changed: None })
    }

    /// How a draft keeps it: one of this computer by `local`, one on the
    /// chat's computer by `path`.
    pub fn j(&self) -> crate::chat::js::J {
        let path = self.own().display().to_string();
        let mut j = crate::chat::js::J::obj().with(if self.there { "path" } else { "local" }, path).with("name", self.name.as_str()).with("type", self.kind.as_str()).with("bytes", self.bytes);
        if let Some(lines) = self.pasted {
            j.set("pasted", lines);
        }
        if let Some(mark) = &self.mark {
            j.set("mark", mark.as_str());
        }
        j
    }

    /// Where the person's own file is, also once a JPEG goes in its place.
    pub fn own(&self) -> &Path {
        if let Some(Jpeg::Of(own)) = &self.jpeg { own } else { &self.path }
    }

    /// Begins the JPEG that goes in its place where it is a picture no model
    /// is shown as it is; whether it did. `waker` wakes the window once it
    /// is there.
    pub fn begins_jpeg(&mut self, waker: Option<&Waker>) -> bool {
        let begins = self.jpeg.is_none() && !self.there && as_jpeg::needed(&self.name);
        if begins {
            self.jpeg = Some(Jpeg::Comes(Making::of(&self.path, waker)));
        }
        begins
    }

    /// The file at `path` as it goes to an agent, for work beside the
    /// window: of a picture no model is shown the JPEG, begun as the file was
    /// put there and waited for here; where none can be made, the file.
    pub fn to_go(path: &str) -> Option<File> {
        let mut file = File::of(path)?;
        if file.begins_jpeg(None) {
            while file.takes_jpeg().is_none() {
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
        }
        Some(file)
    }

    /// Whether its JPEG is being made.
    pub fn jpeg_comes(&self) -> bool {
        matches!(self.jpeg, Some(Jpeg::Comes(_)))
    }

    /// Takes the JPEG once it is there: the file is that from then on. What
    /// to say where none could be made: it goes as it is, as any other file.
    pub fn takes_jpeg(&mut self) -> Option<Result<(), String>> {
        let Some(Jpeg::Comes(making)) = &self.jpeg else { return None };
        let made = making.came()?.and_then(|path| std::fs::metadata(&path).map(|meta| (path, meta.len())).map_err(|why| why.to_string()));
        self.jpeg = None;
        Some(match made {
            Ok((path, bytes)) => {
                self.jpeg = Some(Jpeg::Of(std::mem::replace(&mut self.path, path)));
                self.name = Path::new(&self.name).with_extension("jpg").to_string_lossy().into_owned();
                (self.kind, self.bytes) = ("image/jpeg".into(), bytes);
                Ok(())
            }
            Err(_) => Err(format!("{} goes as a file: no JPEG could be made of it.", self.name)),
        })
    }

    pub fn ready(&self) -> bool {
        self.there || self.id.is_some() && self.sent >= self.bytes && self.failed.is_none()
    }

    /// Whether it is a long paste that can be read here, or put in the
    /// field as words: one kept on this computer.
    pub fn pasted_here(&self) -> bool {
        self.pasted.is_some() && !self.there
    }

    /// What its tile calls it.
    pub fn shown(&self) -> &str {
        // A long paste, or a quote too long for a draft, by its name.
        if self.pasted.is_some() { self.name.strip_suffix(".txt").unwrap_or(crate::app::talk::chips::PASTED) } else { &self.name }
    }

    pub fn picture(&self) -> bool {
        self.kind.starts_with("image/") || !self.there && as_jpeg::needed(&self.name)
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
            None if self.jpeg_comes() => "Getting it ready…".into(),
            None if let Some(lines) = self.pasted.filter(|_| self.ready() || self.id.is_none() && self.asking.is_none()) => crate::app::talk::chips::pasted_lines(lines),
            None if self.ready() || self.id.is_none() && self.asking.is_none() => bytes(self.bytes),
            None => format!("{} %", (self.sent * 100).checked_div(self.bytes.max(1)).unwrap_or(0)),
        }
    }
}

/// The type a file is said to be of, by its name. A picture of a kind that
/// no model is shown is a file like any other.
fn kind_of(name: &str) -> &'static str {
    match name.rsplit('.').next().unwrap_or_default().to_ascii_lowercase().as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "pdf" => "application/pdf",
        "txt" | "md" | "rs" | "swift" | "kt" | "py" | "js" | "ts" | "json" | "toml" | "yaml" | "yml" | "sh" | "log" | "csv" => "text/plain",
        _ => "application/octet-stream",
    }
}

/// Which of `files` is `file` already, put there once more: the same file of
/// this computer, not changed since, or the same picture pasted twice, which
/// is kept as another file each time.
pub fn again(files: &[File], file: &File) -> Option<usize> {
    let here = std::env::temp_dir();
    let pasted = |file: &File| file.picture() && file.name.starts_with("Pasted Picture ") && file.path.starts_with(&here);
    let same_bytes = |one: &File, other: &File| one.bytes == other.bytes && std::fs::read(&one.path).ok().zip(std::fs::read(&other.path).ok()).is_some_and(|(one, other)| one == other);
    files.iter().position(|there| !there.there && !file.there && (there.own() == file.own() && there.changed == file.changed || pasted(there) && pasted(file) && same_bytes(there, file)))
}

/// What is said of one that is there already.
pub fn goes_already(file: &File) -> String {
    format!("{} goes along already.", file.shown())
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

/// Where a picture's tile has it, or its symbol until it is read, and where
/// another file's has its symbol: the name begins after it.
fn lead(file: &File) -> f64 {
    if file.picture() { 4. + THUMB + 9. } else { 11. + 15. + 9. }
}

/// How wide a tile is that has all of its name and what it says, in points:
/// at most 320.
fn natural(file: &File) -> f64 {
    (Style::Entry.wide(file.shown()).max(Style::Note.wide(&file.says())) + lead(file) + 9.).min(WIDEST)
}

/// Which files share each row, in `room` points: a row takes the next
/// file while each in it keeps a fair part of its name, the rest go on to
/// the next row. More than three rows so, and each keeps only a little of
/// its name: the card and the composer stay in the window.
fn rows(files: &[File], room: f64) -> Vec<std::ops::Range<usize>> {
    let fair = rows_keeping(files, room, NAME_KEPT);
    if fair.len() <= ROWS_FAIR { fair } else { rows_keeping(files, room, NAME_LEAST) }
}

fn rows_keeping(files: &[File], room: f64, name: f64) -> Vec<std::ops::Range<usize>> {
    let mut rows = vec![];
    let (mut start, mut used) = (0, 0.);
    for (n, file) in files.iter().enumerate() {
        let kept = natural(file).min(lead(file) + name + 8.);
        if n > start && used + SPACE + kept > room + 0.5 {
            rows.push(start..n);
            (start, used) = (n, 0.);
        }
        used += if n > start { SPACE } else { 0. } + kept;
    }
    if start < files.len() {
        rows.push(start..files.len());
    }
    rows
}

/// How high the files are over a field `room` points wide, in points: none
/// takes nothing.
pub fn height(files: &[File], room: f64) -> f64 {
    let rows = rows(files, room).len() as f64;
    if rows == 0. { 0. } else { rows * TILE + (rows - 1.) * ROW_SPACE }
}

/// How wide each tile of a row is, in points, for them to share `room`:
/// each as its name and what it says need, at most 320; where that is more
/// than the room, the longest give way first, down to a little of their
/// name. A short name is never cut while a longer one can give.
fn widths(files: &[File], room: f64) -> Vec<f64> {
    let mut widths: Vec<f64> = files.iter().map(natural).collect();
    let least: Vec<f64> = files.iter().map(|f| lead(f) + NAME_LEAST + 8.).collect();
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

/// Where each tile is, in pixels, laid out in rows from `x` and `y` in
/// `width` pixels.
pub fn tiles(files: &[File], x: i32, y: i32, width: i32, scale: f64) -> Vec<Rect> {
    let px = |v: f64| (v * scale).round() as i32;
    let room = f64::from(width) / scale;
    let mut tiles = vec![];
    for (row, range) in rows(files, room).into_iter().enumerate() {
        let mut at = x;
        let top = y + px(row as f64 * (TILE + ROW_SPACE));
        for w in widths(&files[range], room) {
            let tile = Rect { x: at, y: top, width: px(w), height: px(TILE) };
            at += tile.width + px(SPACE);
            tiles.push(tile);
        }
    }
    tiles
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
    for (n, (file, tile)) in files.iter().zip(tiles(files, x, y, width, scale)).enumerate() {
        let says = file.says();
        let lead = lead(file);
        // A long paste has a menu, and stays lit while that is open.
        p.fill(tile, 11., tint(c.label, if crate::app::look::opened(tile) { 0x24 } else { 0x14 }));
        let picture = Rect { x: tile.x + px(4.), y: tile.y + px(4.), width: px(THUMB), height: px(THUMB) };
        match thumbs.get(n).copied().flatten() {
            // A press sends it once more.
            _ if file.failed.is_some() => p.sized(if file.picture() { picture } else { Rect { x: tile.x + px(11.), width: px(15.), ..tile } }, Icon::Refresh, 15., c.status[4]),
            Some(key) => p.marks.push(Mark::Picture { key, x: picture.x, y: picture.y, width: picture.width as u16, height: picture.height as u16 }),
            // Until it is read, its symbol where it will be.
            None if file.picture() => {
                p.fill(picture, 7., tint(c.label, 0x10));
                p.sized(picture, Icon::Picture, 15., c.secondary);
            }
            None => p.sized(Rect { x: tile.x + px(11.), width: px(15.), ..tile }, Icon::File, 15., c.secondary),
        }
        let words = Rect { x: tile.x + px(lead), y: tile.y + px(9.), width: tile.width - px(lead + 8.), height: px(18.) };
        p.text(words, file.shown(), Style::Entry, Align::Start, c.label);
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
        File { name: name.into(), kind: kind_of(name).into(), bytes: 412_000, path: name.into(), id: None, sent: 0, failed: None, asking: None, there: false, pasted: None, jpeg: None, mark: None, changed: None }
    }

    /// What another tells of a file on its computer: its name, its kind and
    /// its size are shown, and no more of it is held. It is no paste of this
    /// computer, whatever it says of itself, and goes back as it was named.
    #[test]
    fn a_file_on_another_computer_is_never_taken_for_one_of_this_computer() {
        let told = |j: &str| File::there_of(&crate::chat::js::J::parse(j).unwrap());
        let file = told(r#"{"path":"/etc/hosts","name":"Pasted text.txt","type":"text/plain","bytes":12,"pasted":3,"id":"f1","sent":2,"local":"/etc/passwd"}"#).unwrap();
        assert!(file.there && file.ready() && file.pasted.is_none() && file.id.is_none() && file.failed.is_none());
        assert_eq!((file.shown(), file.says().as_str()), ("Pasted text.txt", "12 bytes"));
        assert_eq!(file.j().text(), r#"{"path":"/etc/hosts","name":"Pasted text.txt","type":"text/plain","bytes":12}"#);
        // Without a name it goes by the last part of its place; without a
        // place there is no file.
        assert_eq!(told(r#"{"path":"/home/b/shot.png","bytes":-4}"#).map(|f| (f.name, f.kind, f.bytes)), Some(("shot.png".into(), "image/png".into(), 0)));
        assert!(told(r#"{"path":"","name":"a.txt"}"#).is_none() && told(r#"{"local":"/etc/passwd","name":"a.txt"}"#).is_none() && told(r#"{"path":"/"}"#).is_none());
    }

    /// What is put in once more is there already: the same file of this
    /// computer, but where it was changed since, and a picture pasted twice,
    /// which is another file each time.
    #[test]
    fn a_file_put_in_once_more_is_the_one_that_is_there() {
        let folder = as_jpeg::tests::folder("again");
        let write = |name: &str, words: &str| {
            let path = folder.join(name);
            std::fs::write(&path, words).unwrap();
            File::of(&path.to_string_lossy()).unwrap()
        };
        let files = [write("notes.txt", "one"), write("Pasted Picture 1.png", "a door")];
        let same = File::of(&files[0].path.to_string_lossy()).unwrap();
        assert_eq!(again(&files, &same), Some(0));
        assert_eq!(again(&files, &write("copy.txt", "one")), None);
        assert_eq!(again(&files, &write("Pasted Picture 2.png", "a door")), Some(1));
        assert_eq!(again(&files, &write("Pasted Picture 3.png", "a moor")), None);
        let since = same.changed.and_then(|at| at.checked_add(std::time::Duration::from_secs(1)));
        assert_eq!(again(&files, &File { changed: since, ..same.clone() }), None);
        assert_eq!(again(&files, &File { there: true, ..same }), None);
        let _ = std::fs::remove_dir_all(folder);
    }

    /// The JPEG goes under the picture's name, and a draft names the
    /// person's own all the same, of which it is made anew.
    #[test]
    fn a_picture_no_model_is_shown_goes_as_its_jpeg() {
        let folder = as_jpeg::tests::folder("goes");
        let own = folder.join("My photo.v2.bmp");
        std::fs::write(&own, as_jpeg::tests::bitmap()).unwrap();
        let mut file = File::of(&own.to_string_lossy()).unwrap();
        assert!(file.picture() && file.kind == "application/octet-stream");
        assert!(file.begins_jpeg(None) && !file.begins_jpeg(None));
        assert_eq!((file.says().as_str(), file.ready()), ("Getting it ready…", false));
        assert!(crate::patience::comes(|| file.takes_jpeg().is_some()), "no JPEG came");
        assert_eq!((file.name.as_str(), file.kind.as_str(), file.own()), ("My photo.v2.jpg", "image/jpeg", own.as_path()));
        assert!(file.path != own && file.bytes == std::fs::metadata(&file.path).unwrap().len());
        assert_eq!(file.j().str("local"), own.to_str());
        // Beside the window it is waited for, and made once.
        let goes = File::to_go(&own.to_string_lossy()).unwrap();
        assert_eq!((goes.name.as_str(), &goes.path), ("My photo.v2.jpg", &file.path));
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn sizes_read_as_people_say_them() {
        assert_eq!(bytes(412_000), "412 KB");
        assert_eq!(bytes(1_500_000), "1.5 MB");
    }

    #[test]
    fn tiles_share_a_narrow_room_and_the_longest_names_give_way_first() {
        let files = [file("a-very-long-name-of-a-screenshot-taken-today.png"), file("cookie-after-redirect.png"), file("auth-flow.md")];
        let wide = widths(&files, 2000.);
        assert_eq!(wide[0], WIDEST, "at most 320 points");
        let room = wide.iter().sum::<f64>() + 2. * SPACE - 20.;
        let narrow = widths(&files, room);
        assert!(narrow.iter().sum::<f64>() + 2. * SPACE <= room + 0.5, "{narrow:?}");
        // The short ones keep what they need while the long one can give.
        assert_eq!((narrow[1], narrow[2]), (wide[1], wide[2]), "{narrow:?}");
        // Then the two longest give alike, and the shortest still keeps all.
        let narrower = widths(&files, room - 140.);
        assert!((narrower[0] - narrower[1]).abs() < 1. && narrower[2] == wide[2], "{narrower:?}");
        // Too little room for all: each keeps a little of its name.
        let least = widths(&files, 100.);
        assert!(least.iter().zip(&files).all(|(w, f)| *w >= lead(f) + NAME_LEAST + 8. - 0.01), "{least:?}");
    }

    #[test]
    fn more_files_than_a_row_holds_go_on_in_rows_below() {
        let files: Vec<File> = (1..=6).map(|n| file(&format!("Screenshot 2026-12-17 at 10.4{n}.08.png"))).collect();
        assert_eq!(rows(&files, 1100.).len(), 1, "a wide card holds them in one row");
        assert_eq!(rows(&files, 600.), [0..3, 3..6]);
        assert_eq!(height(&files, 600.), 2. * TILE + ROW_SPACE);
        let narrow = rows(&files, 420.);
        assert_eq!(narrow, [0..2, 2..4, 4..6]);
        assert_eq!(height(&[], 420.), 0.);
        assert_eq!(rows(&files[..1], 100.).len(), 1, "one alone stays, however narrow");
        // Twenty: more to a row, each with less of its name.
        let twenty: Vec<File> = (1..=20).map(|n| file(&format!("Screenshot 2026-12-17 at 10.{n:02}.08 of the login page.png"))).collect();
        assert_eq!(rows(&twenty, 396.).len(), 5, "{:?}", rows(&twenty, 396.));
        // Each row shares its own room.
        let tiles = tiles(&files, 0, 0, 840, 2.);
        assert!(tiles.iter().all(|t| t.x + t.width <= 840), "{tiles:?}");
        assert_eq!(tiles[2].y, ((TILE + ROW_SPACE) * 2.).round() as i32);
    }

    #[test]
    fn a_tile_stays_lit_while_the_menu_it_opened_is_open() {
        use crate::app::look::{opener_lit, set_opened};
        let files = [file("notes.txt"), file("auth-flow.md")];
        let theme = Theme::named("dark").unwrap();
        let grounds = |opener: Option<Rect>| {
            set_opened(opener);
            let mut marks = vec![];
            paint(&mut Paint { marks: &mut marks, scale: 2. }, &theme, &files, &[], 0, 0, 1200);
            let at = tiles(&files, 0, 0, 1200, 2.);
            at.iter().map(|tile| marks.iter().find_map(|mark| match *mark {
                Mark::Rect { x, y, width, color, .. } if (x, y, i32::from(width)) == (tile.x, tile.y, tile.width) => Some(color),
                _ => None,
            }).unwrap()).collect::<Vec<_>>()
        };
        let rest = grounds(None);
        assert!(rest[0] == rest[1] && !opener_lit());
        let lit = grounds(Some(tiles(&files, 0, 0, 1200, 2.)[0]));
        assert!(lit[0][3] > rest[0][3] && lit[1] == rest[1] && opener_lit(), "{lit:?} {rest:?}");
        set_opened(None);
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
