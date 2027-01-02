//! Glyphs, drawn once and kept in atlases the GPU samples: by CoreText,
//! or by Moonship itself for the characters that must fill their cells
//! exactly, such as block elements.

use std::collections::HashMap;

use desktop::font::{Bitmap, Font};

use super::icons::{self, Icon};
use super::sprites::sprite;

/// Where a glyph lies in its atlas, and where it is drawn, in pixels from
/// its cell's top-left corner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Glyph {
    pub x: u16,
    pub y: u16,
    pub width: u16,
    pub height: u16,
    pub left: i16,
    pub top: i16,
    /// Drawn in its own colors, from the color atlas.
    pub color: bool,
}

/// One image holding many glyphs, packed in shelves.
#[derive(Debug)]
pub struct Atlas {
    /// Its width and height, in pixels.
    pub size: usize,
    /// Its size when made, and the largest it grows to.
    sizes: (usize, usize),
    /// Bytes a pixel: 1 for coverage, 4 for color.
    pub bytes: usize,
    pub pixels: Vec<u8>,
    shelves: Vec<Shelf>,
    /// The rows glyphs were put in since the GPU's copy was brought up to
    /// date; None when none was.
    pub changed: Option<std::ops::Range<usize>>,
}

#[derive(Debug)]
struct Shelf {
    y: usize,
    height: usize,
    used: usize,
}

impl Atlas {
    fn new(size: usize, largest: usize, bytes: usize) -> Atlas {
        Atlas { size, sizes: (size, largest), bytes, pixels: vec![0; size * size * bytes], shelves: Vec::new(), changed: None }
    }

    /// Finds room for a bitmap, growing the atlas when it is full; None if
    /// it is as large as it grows.
    fn place(&mut self, width: usize, height: usize) -> Option<(usize, usize)> {
        loop {
            let size = self.size;
            if let Some(shelf) = self.shelves.iter_mut().find(|s| s.height >= height && s.height <= height * 2 && s.used + width <= size) {
                let x = shelf.used;
                shelf.used += width;
                return Some((x, shelf.y));
            }
            let top = self.shelves.last().map_or(0, |s| s.y + s.height);
            if top + height <= size && width <= size {
                self.shelves.push(Shelf { y: top, height, used: width });
                return Some((0, top));
            }
            if size * 2 > self.sizes.1 {
                return None;
            }
            self.grow();
        }
    }

    /// Empties the atlas, back to its first size.
    fn empty(&mut self) {
        *self = Atlas::new(self.sizes.0, self.sizes.1, self.bytes);
    }

    /// Doubles the atlas, keeping every glyph where it is.
    fn grow(&mut self) {
        let (old, size) = (self.size, self.size * 2);
        let mut pixels = vec![0; size * size * self.bytes];
        for row in 0..old {
            pixels[row * size * self.bytes..][..old * self.bytes].copy_from_slice(&self.pixels[row * old * self.bytes..][..old * self.bytes]);
        }
        (self.size, self.pixels) = (size, pixels);
    }

    fn put(&mut self, x: usize, y: usize, width: usize, data: &[u8]) {
        let row_bytes = width * self.bytes;
        for (row, line) in data.chunks(row_bytes).enumerate() {
            self.pixels[((y + row) * self.size + x) * self.bytes..][..row_bytes].copy_from_slice(line);
        }
        let end = y + data.len() / row_bytes.max(1);
        self.changed = Some(self.changed.take().map_or(y..end, |rows| rows.start.min(y)..rows.end.max(end)));
    }
}

/// The App's own text, around its Terminals: in the system's font.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Style {
    /// An action's name.
    Title,
    /// A shortcut, or a line of text in a card.
    Message,
    /// A button's name.
    Heading,
    Dialog,
    Caption,
    Entry,
    /// What lies beside a name or under it.
    Note,
    /// A workspace's name, and the computer above it.
    Name,
    Section,
    /// A tab's name, and a Helper's.
    Tab,
    Helper,
    /// A file or a command, as the user would type it: in SF Mono.
    Code,
    Diff,
    Body,
    Strong,
    /// What a person writes or looks for in a card of its own, and its
    /// title.
    Task,
    Headline,
    /// The letters on a tile as small as an icon.
    Chip,
    /// In the panel: a branch, a file's letter and its lines, how long ago a
    /// commit was made, and that there is nothing. And the lines in the strip
    /// while it is closed.
    Pill,
    Branch,
    Letter,
    Count,
    Age,
    Quiet,
    /// A chat's words in italics, alone and with bold; what a step works
    /// on and code among words, in SF Mono; the line a run of steps folds
    /// into; figures that tick; a table's cells and its heads.
    Italic,
    StrongItalic,
    Mono,
    /// What a command printed, in bold and in italics too: with a file's
    /// lines, `Diff`, it is as large as the person has code in a chat.
    Printed,
    PrintedStrong,
    PrintedItalic,
    Fold,
    Figure,
    Cell,
    CellHead,
    /// What a page asks first, as large as a window's title in a document.
    Display,
}

/// How large text is drawn: as the styles say, or all of it larger or
/// smaller by one factor, as a chat's is, told by the points its `Body` has.
/// And what else its person chose of how a chat reads: the height of its
/// lines, and the font and the size of its code.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Size {
    points: u8,
    /// How high a line is, in tenths of its words' size.
    line: u8,
    /// The family of the code, by its place among those that were asked for,
    /// from 1 on; and its points where `Body` has 14, in hundredths.
    family: u8,
    code: u16,
}

/// While this lives, text is measured and drawn on this thread at the size
/// it was held for; then again as before.
#[must_use]
pub struct Held(Size);

/// How a text was cut, in which style, at which size and for how much room.
type Cut = (&'static str, Style, Size, u64);

thread_local! {
    static SIZE: std::cell::Cell<Size> = const { std::cell::Cell::new(Size::USUAL) };
    static FACES: std::cell::RefCell<HashMap<(Style, Size), Option<Font>>> = std::cell::RefCell::default();
    static WIDTHS: std::cell::RefCell<Known<(Style, Size), f64>> = std::cell::RefCell::default();
    static CUTS: std::cell::RefCell<Known<Cut, Box<str>>> = std::cell::RefCell::default();
    static MEASURED: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    /// And how long they were together, for the tests.
    #[cfg(test)]
    pub(super) static LONG: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// The families of fonts that code was asked for in.
    static FAMILIES: std::cell::RefCell<Vec<Box<str>>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// How many texts the system measured for the window so far.
pub(super) fn measured() -> u64 {
    MEASURED.get()
}

/// What was worked out of texts, kept for as long as it is asked for: a
/// window lays out the same words with every frame, some 24 a second while
/// an agent works, and the system takes ten microseconds and more to measure
/// one. What was not asked for since as much came after it goes.
#[derive(Debug)]
struct Known<K, V> {
    lately: HashMap<K, HashMap<Box<str>, V>>,
    before: HashMap<K, HashMap<Box<str>, V>>,
    /// The bytes of the texts in `lately`, and something for each.
    held: usize,
}

impl<K, V> Default for Known<K, V> {
    fn default() -> Known<K, V> {
        Known { lately: HashMap::new(), before: HashMap::new(), held: 0 }
    }
}

impl<K: Eq + std::hash::Hash, V: Clone> Known<K, V> {
    /// How much either half holds at most, but for one text longer than that.
    const MOST: usize = 2 << 20;

    fn get(&mut self, of: K, text: &str) -> Option<V> {
        if let Some(value) = self.lately.get(&of).and_then(|texts| texts.get(text)) {
            return Some(value.clone());
        }
        let value = self.before.get_mut(&of)?.remove(text)?;
        self.put(of, text, value.clone());
        Some(value)
    }

    fn put(&mut self, of: K, text: &str, value: V) {
        let more = text.len() + 64;
        if self.held + more > Self::MOST {
            (self.before, self.held) = (std::mem::take(&mut self.lately), 0);
        }
        self.held += more;
        self.lately.entry(of).or_default().insert(text.into(), value);
    }
}

impl Size {
    /// The styles as they are.
    pub const USUAL: Size = Size { points: 14, line: 16, family: 0, code: 1250 };

    pub fn of(points: u8) -> Size {
        Size::USUAL.at(points)
    }

    /// The same as large as this.
    pub fn at(self, points: u8) -> Size {
        Size { points, ..self }
    }

    pub fn points(self) -> u8 {
        self.points
    }

    /// The same with lines `line` tenths of their words high.
    pub fn lined(self, line: u8) -> Size {
        Size { line, ..self }
    }

    /// The same with its code in the font of a family, `points` large where
    /// the words are 14.
    pub fn coded(self, family: &str, points: f64) -> Size {
        let family = FAMILIES.with_borrow_mut(|all| {
            if family.eq_ignore_ascii_case(crate::settings::SYSTEM_FONT) {
                return 0;
            }
            let at = all.iter().position(|one| **one == *family).unwrap_or_else(|| {
                all.push(family.into());
                all.len() - 1
            });
            u8::try_from(at + 1).unwrap_or(0)
        });
        Size { family, code: (points * 100.).round() as u16, ..self }
    }

    /// How many times as large as the styles are.
    pub fn by(self) -> f64 {
        f64::from(self.points) / f64::from(Size::USUAL.points)
    }

    /// How many times as high as is usual a line of words is, and one of
    /// code.
    pub fn lines(self) -> (f64, f64) {
        let line = f64::from(self.line) / f64::from(Size::USUAL.line);
        (line, line * self.code())
    }

    /// How many times as large as is usual code is beside the words.
    pub fn code(self) -> f64 {
        f64::from(self.code) / f64::from(Size::USUAL.code)
    }

    /// The font of its code.
    fn mono(self, size: f64) -> Option<Font> {
        let named = FAMILIES.with_borrow(|all| usize::from(self.family).checked_sub(1).filter(|_| !super::plain::bare()).and_then(|at| Font::named(all.get(at)?, size).ok().flatten()));
        named.or_else(|| Font::monospaced(size).ok())
    }

    pub fn hold(self) -> Held {
        Held(SIZE.replace(self))
    }

    /// The size held now.
    pub fn now() -> Size {
        SIZE.get()
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        SIZE.set(self.0);
    }
}

impl Style {
    /// Its font at the size held, without a scale, for what needs a text's
    /// size before it is drawn.
    pub(super) fn face<T>(self, with: impl FnOnce(Option<&Font>) -> T) -> T {
        let size = Size::now();
        FACES.with_borrow_mut(|faces| with(faces.entry((self, size)).or_insert_with(|| self.make(size)).as_ref()))
    }

    fn make(self, at: Size) -> Option<Font> {
        let (size, weight) = self.font_at(at);
        let size = size * at.by();
        match self {
            Style::Letter => Font::letter(size).ok(),
            Style::Code | Style::Diff | Style::Mono | Style::Printed => at.mono(size),
            Style::PrintedStrong | Style::PrintedItalic => {
                let plain = at.mono(size)?;
                plain.styled(self == Style::PrintedStrong, self == Style::PrintedItalic).or(Some(plain))
            }
            Style::Pill | Style::Count | Style::Age | Style::Figure | Style::Fold => Font::figures(size, weight).ok(),
            Style::Italic | Style::StrongItalic => Font::system(size, weight).ok()?.styled(self == Style::StrongItalic, true),
            _ => Font::system(size, weight).ok(),
        }
    }

    /// How wide it draws a line of text, in points. Where another size is
    /// held the text is measured at it, as letters stand closer the larger
    /// they are, and the points told are as much larger: what is laid out by
    /// them grows as one.
    pub(super) fn wide(self, text: &str) -> f64 {
        if text.is_empty() {
            return 0.;
        }
        let of = (self, Size::now());
        if let Some(width) = WIDTHS.with_borrow_mut(|known| known.get(of, text)) {
            return width;
        }
        MEASURED.set(MEASURED.get() + 1);
        #[cfg(test)]
        LONG.set(LONG.get() + text.len());
        let width = self
            .face(|face| face.and_then(|face| face.line(text)).map(|line| line.bounds().0 / Size::now().by()))
            .unwrap_or_else(|| text.chars().count() as f64 * self.font().0 * 0.56);
        WIDTHS.with_borrow_mut(|known| known.put(of, text, width));
        width
    }

    /// `text` as `cut` cuts it for `room` points where it is longer: which
    /// takes measuring it again and again, and is done once. `how` tells one
    /// way to cut from another.
    pub(super) fn cut(self, how: &'static str, text: &str, room: f64, cut: impl FnOnce() -> String) -> String {
        if self.wide(text) <= room {
            return text.to_owned();
        }
        let of = (how, self, Size::now(), room.to_bits());
        if let Some(known) = CUTS.with_borrow_mut(|known| known.get(of, text)) {
            return known.into();
        }
        let cut = cut();
        CUTS.with_borrow_mut(|known| known.put(of, text, cut.as_str().into()));
        cut
    }

    /// How wide a line of text is drawn in `room` points, for what stands
    /// right after it: where it is cut, up to its ellipsis.
    pub(super) fn wide_in(self, text: &str, room: f64) -> f64 {
        let whole = self.wide(text);
        if whole <= room {
            return whole;
        }
        let cuts = text.rmatch_indices(' ').filter_map(|(end, _)| cut_at(text, end));
        if let Some(wide) = cuts.map(|cut| self.wide(&cut)).find(|&wide| wide <= room) {
            return wide;
        }
        // One word alone too long for its room is cut where it must be: as
        // many of its letters stay as fit. A line cut by Pango cannot be
        // asked: it says it fills its room.
        let ends: Vec<usize> = text.char_indices().map(|(at, _)| at).collect();
        let cut = |end: usize| self.wide(&format!("{}…", &text[..end]));
        let fit = ends.partition_point(|&end| cut(end) <= room);
        ends[..fit].last().map_or(room, |&end| cut(end))
    }
}

/// `text` up to `end` with an ellipsis for the rest, and without the marks
/// that would stand before that; none where nothing is left.
fn cut_at(text: &str, end: usize) -> Option<String> {
    let kept = text[..end].trim_end_matches(BEFORE_A_CUT);
    (!kept.is_empty()).then(|| format!("{kept}…"))
}

/// The marks that do not stand before the ellipsis of a cut: a sentence cut
/// after its point would end in four.
pub(super) const BEFORE_A_CUT: [char; 9] = [' ', ',', ';', ':', '·', '-', '(', '.', '…'];

impl Style {
    /// Its size in points, and its weight, at the size held but for the one
    /// factor all of it grows by.
    pub(super) fn font(self) -> (f64, f64) {
        self.font_at(Size::now())
    }

    fn font_at(self, at: Size) -> (f64, f64) {
        let (size, weight) = match self {
            Style::Title => (13.0, 0.23),
            Style::Message => (12.0, 0.0),
            Style::Heading => (13.0, 0.3),
            Style::Dialog => (16.0, 0.32),
            Style::Caption => (11.0, 0.3),
            Style::Entry => (12.5, 0.0),
            Style::Note => (11.5, 0.0),
            Style::Name => (13.0, 0.26),
            Style::Section => (12.0, 0.3),
            Style::Tab => (12.5, 0.23),
            Style::Helper => (11.5, 0.23),
            Style::Code => (11.0, 0.0),
            Style::Diff => (12.5 * at.code(), 0.0),
            Style::Body => (14., 0.0),
            Style::Strong => (14., 0.32),
            Style::Task => (15., 0.0),
            Style::Headline => (15., 0.3),
            Style::Chip => (8.5, 0.35),
            Style::Pill | Style::Branch => (12.0, 0.23),
            Style::Letter => (11.0, 0.3),
            Style::Count => (11.0, 0.23),
            Style::Age => (11.0, 0.0),
            Style::Quiet => (13.0, 0.0),
            Style::Italic => (14., 0.0),
            Style::StrongItalic => (14., 0.32),
            Style::Mono => (12.0, 0.0),
            Style::Printed | Style::PrintedStrong | Style::PrintedItalic => (12.0 * at.code(), 0.0),
            Style::Fold => (12.5, 0.1),
            Style::Figure => (12.0, 0.0),
            Style::Cell => (13.5, 0.0),
            Style::CellHead => (13.5, 0.3),
            Style::Display => (22., 0.3),
        };
        #[cfg(target_os = "linux")]
        let size = size + 0.8;
        (size, weight)
    }
}

/// A label's text, style and size, room in pixels and color.
type LabelKey = (Box<str>, (Style, Size), u16, [u8; 3]);

/// No room in the atlases for a glyph this frame: they are full and were
/// emptied once already.
#[derive(Debug)]
struct NoRoom;

/// The same atlas can hold a Terminal at a different size from the
/// rest of the window. Only these cells need a second lookup by size.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct FittedCell {
    pixels: (usize, usize),
    face: usize,
    cols: usize,
    room: usize,
}

type Fitted = HashMap<FittedCell, HashMap<Box<str>, Option<Glyph>>>;

/// A font's glyphs at a scale, and the cell they are drawn in.
#[derive(Debug)]
pub struct Glyphs {
    /// Regular, bold, italic, bold italic.
    faces: [Font; 4],
    /// Pixels to a point.
    pub scale: f64,
    /// A cell's width and height, in pixels.
    pub cell: (usize, usize),
    /// The baseline, in pixels below a cell's top.
    pub baseline: usize,
    /// An underline's top, in pixels below a cell's top, and its thickness.
    pub underline: (usize, usize),
    /// A strikethrough's top and thickness.
    pub strike: (usize, usize),
    /// A light box drawing line's thickness, in pixels.
    light: usize,
    pub mono: Atlas,
    pub color: Atlas,
    /// Printable ASCII, 0x20 to 0x7e, in each face: found by byte without
    /// hashing.
    ascii: [[Option<Option<Glyph>>; 95]; 4],
    cache: HashMap<(char, u8), Option<Glyph>>,
    fitted: Fitted,
    /// Clusters of more than one code point, in each face.
    clusters: [HashMap<Box<str>, Option<Glyph>>; 4],
    /// The App's fonts, made when first used, and its labels.
    ui: HashMap<(Style, Size), Font>,
    labels: HashMap<LabelKey, Option<Glyph>>,
    /// For each style and size, how wide text in it is whole, in points.
    wholes: HashMap<(Style, Size), HashMap<Box<str>, f64>>,
    icons: HashMap<(Icon, u16), Option<Glyph>>,
    /// Counts the times the atlases were emptied, each time taking every
    /// glyph handed out before with them.
    pub emptied: u64,
    /// Whether they were emptied since the frame began: at most once a
    /// frame, so that a frame needing more than they hold still ends.
    emptied_this_frame: bool,
}

impl Glyphs {
    /// `font`'s glyphs, `scale` pixels to a point.
    pub fn new(font: Font, scale: f64) -> Glyphs {
        let advance = font.glyph('M').map_or(font.size() * 0.6, |m| font.advance(m));
        let width = (advance * scale).round().max(1.0) as usize;
        let (ascent, descent, leading) = (font.ascent(), font.descent(), font.leading());
        let height = ((ascent + descent + leading) * scale).ceil().max(1.0) as usize;
        let baseline = ((height as f64 - (ascent + descent) * scale) / 2.0 + ascent * scale).round() as usize;
        let baseline = baseline.min(height);
        let (position, thickness) = font.underline();
        let thick = (thickness * scale).round().max(1.0) as usize;
        let below = (-position * scale).round().max(1.0) as usize;
        let underline = ((baseline + below).saturating_sub(thick / 2).min(height - thick.min(height)), thick.min(height));
        let strike_top = baseline.saturating_sub((ascent * scale * 0.32).round() as usize + thick / 2);
        let faces = [font.clone(), font.styled(true, false).unwrap_or_else(|| font.clone()), font.styled(false, true).unwrap_or_else(|| font.clone()), font.styled(true, true).unwrap_or_else(|| font.clone())];
        Glyphs {
            faces,
            scale,
            cell: (width, height),
            baseline,
            underline,
            strike: (strike_top, thick.min(height)),
            light: ((thickness * scale).ceil() as usize).max(1),
            // At most 16 MiB each: as many glyphs as an emoji a cell on a
            // 6K display, and a bound on what a program's output can take.
            mono: Atlas::new(512, 4096, 1),
            color: Atlas::new(256, 2048, 4),
            ascii: [[None; 95]; 4],
            cache: HashMap::new(),
            fitted: HashMap::new(),
            clusters: Default::default(),
            ui: HashMap::new(),
            labels: HashMap::new(),
            wholes: HashMap::new(),
            icons: HashMap::new(),
            emptied: 0,
            emptied_this_frame: false,
        }
    }

    /// Starts a frame: the glyphs it asks for are drawn into the atlases if
    /// they are not there, and the atlases are emptied if they are full.
    pub fn begin_frame(&mut self) {
        self.emptied_this_frame = false;
    }

    /// Draw at the actual display resolution. In particular, never shrink
    /// an already rasterized window or change the fonts of adjoining Panes.
    pub fn text_at(
        &mut self,
        cell: (usize, usize),
        text: &str,
        cols: usize,
        room: usize,
        bold: bool,
        italic: bool,
    ) -> Option<Glyph> {
        if cell == self.cell {
            return self.text(text, cols, room, bold, italic);
        }
        let face = usize::from(bold) | usize::from(italic) << 1;
        let mut chars = text.chars();
        let single = chars.next().filter(|_| chars.next().is_none());
        let room = if room > cols && single.is_some_and(vt::is_symbol) {
            room
        } else {
            cols
        };
        let key = FittedCell {
            pixels: cell,
            face,
            cols,
            room,
        };
        if let Some(&glyph) = self.fitted.get(&key).and_then(|glyphs| glyphs.get(text)) {
            return glyph;
        }
        let glyph = match single {
            Some(c) => self.make(c, cols, room, face, cell),
            None => self.shape(text, cols, cols, face, cell),
        }
        .ok()?;
        self.fitted
            .entry(key)
            .or_default()
            .insert(text.into(), glyph);
        glyph
    }

    /// The glyph that shows a cell's text, a grapheme cluster `cols` cells
    /// wide, with `room` cells for it if it is a symbol wider than them (the
    /// blanks after it); None for text without ink.
    pub fn text(&mut self, text: &str, cols: usize, room: usize, bold: bool, italic: bool) -> Option<Glyph> {
        let face = usize::from(bold) | usize::from(italic) << 1;
        if let &[b @ b' '..=b'~'] = text.as_bytes() {
            let slot = usize::from(b - b' ');
            if let Some(glyph) = self.ascii[face][slot] {
                return glyph;
            }
            // The face's own glyph keeps to its cell, whatever room there
            // is; one the face lacks is drawn as any other character.
            if self.faces[face].glyph(char::from(b)).is_some() {
                // A glyph there was no room for is asked for again next frame.
                let glyph = self.make(char::from(b), cols, cols, face, self.cell).ok()?;
                self.ascii[face][slot] = Some(glyph);
                return glyph;
            }
        }
        let mut chars = text.chars();
        if let (Some(c), None) = (chars.next(), chars.next()) {
            // Only a symbol may take more room than its cells.
            let room = if room > cols && vt::is_symbol(c) { room } else { cols };
            let key = (c, (face | usize::from(room > cols) << 2) as u8);
            if let Some(&glyph) = self.cache.get(&key) {
                return glyph;
            }
            // A glyph there was no room for is asked for again next frame.
            let glyph = self.make(c, cols, room, face, self.cell).ok()?;
            self.cache.insert(key, glyph);
            return glyph;
        }
        if let Some(&glyph) = self.clusters[face].get(text) {
            return glyph;
        }
        let glyph = self.shape(text, cols, cols, face, self.cell).ok()?;
        self.clusters[face].insert(text.into(), glyph);
        glyph
    }

    /// Text in one of the App's styles at a size, cut off with an ellipsis
    /// to fit `room` pixels, drawn in `color`; to be placed with its
    /// baseline's start at the point it is drawn at. None for text without
    /// ink.
    pub fn label(&mut self, text: &str, style: (Style, Size), room: usize, color: [u8; 3]) -> Option<Glyph> {
        // Text that fits its room whole is one label in any room it fits
        // in, kept once: a room that changes, as the Sidebar's rows' do
        // while its edge is dragged, draws anew only the labels it cuts.
        let whole = self.whole(text, style)? <= room as f64 / self.scale;
        let room = if whole { usize::from(u16::MAX) } else { room.min(usize::from(u16::MAX)) };
        let key: LabelKey = (text.into(), style, room as u16, color);
        if let Some(&glyph) = self.labels.get(&key) {
            return glyph;
        }
        let font = self.ui_font(style)?;
        let scale = self.scale;
        // Cut at the end of the last whole word that fits with its
        // ellipsis, never in a word (0.30); one word alone too long for
        // its room is cut where it must be.
        let words = if whole { None } else { self.words_fitting(text, style, room as f64 / scale) };
        let text = words.as_deref().unwrap_or(text);
        // In less room than an ellipsis takes, nothing is drawn.
        let Some(line) = font.line(text)?.truncated(room as f64 / scale, &font) else {
            self.labels.insert(key, None);
            return None;
        };
        let (advance, ascent, descent) = line.bounds();
        // A pixel more each side, for what antialiasing draws beyond.
        let (width, height) = ((advance * scale).ceil() as usize + 2, ((ascent + descent) * scale).ceil() as usize + 2);
        let pen = (1.0, (descent * scale).round() + 1.0);
        let bitmap = if line.has_color_glyphs() {
            line.draw_colored(width, height, scale, pen, color.map(|c| f64::from(c) / 255.0))
        } else {
            line.draw(width, height, scale, pen, false)
        };
        if bitmap.data.iter().all(|&byte| byte == 0) {
            self.labels.insert(key, None);
            return None;
        }
        // A label there was no room for is asked for again next frame.
        let glyph = self.store(&bitmap, bitmap.left, -bitmap.top).ok()?;
        self.labels.insert(key, glyph);
        glyph
    }

    /// The longest run of `text`'s whole words that fits `room` points
    /// with an ellipsis after it, the ellipsis too; none where not even
    /// its first word does.
    fn words_fitting(&mut self, text: &str, style: (Style, Size), room: f64) -> Option<String> {
        let ends: Vec<usize> = text.char_indices().filter(|&(_, c)| c == ' ').map(|(at, _)| at).collect();
        ends.into_iter().rev().find_map(|end| {
            let cut = cut_at(text, end)?;
            // Measured without keeping it: the words tried are not kept.
            let wide = self.ui_font(style)?.line(&cut)?.bounds().0;
            (wide <= room).then_some(cut)
        })
    }

    /// One of the App's icons in a square of `side` pixels: to be placed
    /// with its box's top left at the point it is drawn at. None for one
    /// there is no room for this frame.
    pub fn icon(&mut self, icon: Icon, side: u16) -> Option<Glyph> {
        if let Some(&glyph) = self.icons.get(&(icon, side)) {
            return glyph;
        }
        let (width, height) = (usize::from(side), usize::from(side));
        let data = icons::draw(icon, side);
        let glyph = self.store(&Bitmap { width, height, left: 0, top: 0, color: false, data }, 0, 0).ok()?;
        self.icons.insert((icon, side), glyph);
        glyph
    }

    /// How wide text in one of the App's styles is, in points, uncut.
    pub fn width(&mut self, text: &str, style: Style) -> f64 {
        self.whole(text, (style, Size::USUAL)).unwrap_or(0.0)
    }

    /// How wide text that is being edited is, in pixels. It is measured
    /// anew, as each key makes it another.
    pub fn measured(&mut self, text: &str, style: Style) -> i32 {
        let width = self.ui_font((style, Size::USUAL)).and_then(|font| Some(font.line(text)?.bounds().0));
        (width.unwrap_or(0.0) * self.scale).ceil() as i32
    }

    /// How wide text in one of the App's styles at a size is whole, in
    /// points: measured once, until the atlases are emptied.
    fn whole(&mut self, text: &str, style: (Style, Size)) -> Option<f64> {
        if let Some(&width) = self.wholes.get(&style).and_then(|widths| widths.get(text)) {
            return Some(width);
        }
        let width = self.ui_font(style)?.line(text)?.bounds().0;
        self.wholes.entry(style).or_default().insert(text.into(), width);
        Some(width)
    }

    /// The font of one of the App's styles at a size, made when first asked
    /// for.
    fn ui_font(&mut self, style: (Style, Size)) -> Option<Font> {
        if let Some(font) = self.ui.get(&style) {
            return Some(font.clone());
        }
        let font = style.0.make(style.1)?;
        self.ui.insert(style, font.clone());
        Some(font)
    }

    fn make(
        &mut self,
        c: char,
        cols: usize,
        room: usize,
        face: usize,
        cell: (usize, usize),
    ) -> Result<Option<Glyph>, NoRoom> {
        let (width, height) = cell;
        let ratio = height as f64 / self.cell.1 as f64;
        let light = (self.light as f64 * ratio).round().max(1.0) as usize;
        if let Some(coverage) = sprite(c, width, height, light) {
            return self.store(&Bitmap { width, height, left: 0, top: 0, color: false, data: coverage }, 0, 0);
        }
        let font = &self.faces[face];
        match font.glyph(c) {
            Some(glyph) => {
                let bitmap = font.draw(glyph, self.scale * ratio, font.has_color_glyphs());
                self.store(
                    &bitmap,
                    bitmap.left,
                    (self.baseline as f64 * ratio).round() as i32 - bitmap.top,
                )
            }
            // What the font lacks, the system's other fonts draw, as they
            // draw clusters: an emoji in color, a symbol as text.
            None => self.shape(&c.to_string(), cols, room, face, cell),
        }
    }

    /// Text shaped as one line and drawn into its cells. Text keeps its
    /// size and baseline, narrowed only if it is wider than its cells; color
    /// glyphs are fitted to their cells and centered in them.
    fn shape(
        &mut self,
        text: &str,
        cols: usize,
        room: usize,
        face: usize,
        cell: (usize, usize),
    ) -> Result<Option<Glyph>, NoRoom> {
        let Some(line) = self.faces[face].line(text) else {
            return Ok(None);
        };
        let color = line.has_color_glyphs();
        let (advance, ascent, descent) = line.bounds();
        let ratio = cell.1 as f64 / self.cell.1 as f64;
        let scale = self.scale * ratio;
        let cols = if advance * scale > (cell.0 * cols) as f64 {
            room
        } else {
            cols
        };
        let (width, height) = (cell.0 * cols, cell.1);
        let (w, h) = (width as f64, height as f64);
        let (fit, pen) = if color {
            let fit = fit(w, advance * scale).min(fit(h, (ascent + descent) * scale));
            (fit, ((w - advance * scale * fit) / 2.0, (h - (ascent + descent) * scale * fit) / 2.0 + descent * scale * fit))
        } else {
            (
                fit(w, advance * scale),
                (0.0, h - (self.baseline as f64 * ratio).round()),
            )
        };
        let bitmap = line.draw(width, height, scale * fit, pen, color);
        if bitmap.data.iter().all(|&byte| byte == 0) {
            return Ok(None);
        }
        self.store(&bitmap, 0, 0)
    }

    /// Empties the atlases now, back to their first size: what is drawn
    /// next is drawn into them anew. For a page that drew much and is gone.
    pub fn empty(&mut self) {
        self.mono.empty();
        self.color.empty();
        self.forget();
        self.emptied += 1;
    }

    /// Forgets where every glyph was, once the atlases are emptied.
    fn forget(&mut self) {
        self.ascii = [[None; 95]; 4];
        self.cache.clear();
        self.fitted.clear();
        self.clusters.iter_mut().for_each(HashMap::clear);
        self.labels.clear();
        self.wholes.clear();
        self.icons.clear();
    }

    /// Puts a bitmap in its atlas, to be drawn `left` and `top` pixels from
    /// its cell's top left corner: None if it has no pixels.
    fn store(&mut self, bitmap: &Bitmap, left: i32, top: i32) -> Result<Option<Glyph>, NoRoom> {
        if bitmap.width == 0 || bitmap.height == 0 {
            return Ok(None);
        }
        let atlas = if bitmap.color { &mut self.color } else { &mut self.mono };
        let (x, y) = match atlas.place(bitmap.width, bitmap.height) {
            Some(place) => place,
            None if !self.emptied_this_frame => {
                // Full: start over, keeping only what is drawn from now on.
                self.mono.empty();
                self.color.empty();
                self.forget();
                (self.emptied, self.emptied_this_frame) = (self.emptied + 1, true);
                let atlas = if bitmap.color { &mut self.color } else { &mut self.mono };
                atlas.place(bitmap.width, bitmap.height).ok_or(NoRoom)?
            }
            None => return Err(NoRoom),
        };
        let atlas = if bitmap.color { &mut self.color } else { &mut self.mono };
        atlas.put(x, y, bitmap.width, &bitmap.data);
        Ok(Some(Glyph {
            x: x as u16,
            y: y as u16,
            width: bitmap.width as u16,
            height: bitmap.height as u16,
            left: left as i16,
            top: top as i16,
            color: bitmap.color,
        }))
    }
}

/// How much something `need` long must shrink to fit in `room`.
fn fit(room: f64, need: f64) -> f64 {
    if need > room { room / need } else { 1.0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_glyphs() -> Glyphs {
        let font = Font::monospaced(13.0).expect("monospaced font");
        Glyphs::new(font, 2.0)
    }

    #[test]
    fn fitted_glyphs_reuse_ink_across_spaces_and_forget_it_with_the_atlas() {
        let mut glyphs = test_glyphs();
        let cell = (8, 15);
        let first = glyphs.text_at(cell, "A", 1, 1, false, false).unwrap();
        assert_eq!(glyphs.text_at(cell, "A", 1, 2, false, false), Some(first));
        assert_ne!(
            glyphs.text_at((10, 21), "A", 1, 1, false, false),
            Some(first)
        );
        assert_ne!(glyphs.text_at(cell, "A", 1, 1, true, false), Some(first));
        assert_eq!(glyphs.fitted.len(), 3);
        glyphs.forget();
        assert!(glyphs.fitted.is_empty());
    }

    #[test]
    fn a_label_that_fits_its_room_is_drawn_once_whatever_the_room_and_one_cut_anew_for_each() {
        let mut glyphs = test_glyphs();
        let color = [255, 255, 255];
        let whole = glyphs.label("Moonship", (Style::Title, Size::USUAL), 400, color).unwrap();
        let wide = (glyphs.width("Moonship", Style::Title) * 2.0).ceil() as usize;
        // The same place in the atlas: not drawn again.
        for room in [wide, wide + 1, 401, 2000, usize::from(u16::MAX) + 9] {
            assert_eq!(glyphs.label("Moonship", (Style::Title, Size::USUAL), room, color), Some(whole), "in {room} pixels");
        }
        let (cut, shorter) = (glyphs.label("Moonship", (Style::Title, Size::USUAL), wide - 1, color).unwrap(), glyphs.label("Moonship", (Style::Title, Size::USUAL), wide / 2, color).unwrap());
        assert!(cut != whole && cut.width <= whole.width && shorter.width < cut.width, "{whole:?} {cut:?} {shorter:?}");
        assert_eq!(glyphs.label("Moonship", (Style::Title, Size::USUAL), wide / 2, color), Some(shorter));
    }

    #[test]
    fn text_at_another_size_is_measured_at_it_and_drawn_as_wide_as_that_says() {
        let mut glyphs = test_glyphs();
        let words = "Each pane keeps a flag, and draws only what changed in it";
        for points in 11..=20 {
            let _size = Size::of(points).hold();
            for style in [Style::Body, Style::Strong, Style::Note, Style::Italic, Style::Mono, Style::Diff, Style::Cell] {
                let said = style.wide(words) * Size::now().by() * glyphs.scale;
                let drawn = glyphs.label(words, (style, Size::now()), 4000, [255; 3]).expect("a label").width;
                assert!((f64::from(drawn) - said).abs() <= 4., "{style:?} at {points}: {drawn} drawn and {said} said");
            }
        }
        // Then the styles are as they were, and nothing kept of the other
        // sizes is taken for theirs.
        assert_eq!(Size::now(), Size::USUAL);
        let usual = Style::Body.wide(words);
        let large = {
            let _large = Size::of(20).hold();
            {
                let _usual = Size::USUAL.hold();
                assert_eq!(Style::Body.wide(words), usual);
            }
            Style::Body.wide(words) * Size::now().by()
        };
        assert!(large > usual * 1.2 && Style::Body.wide(words) == usual, "{usual} {large}");
    }

    #[test]
    fn printable_ascii_is_cached_directly_in_all_four_faces_without_hashing() {
        let mut glyphs = test_glyphs();
        // Every printable ASCII byte in every face caches in the direct table,
        // never in the HashMap, and reuses the exact atlas placement on repeat.
        for bold in [false, true] {
            for italic in [false, true] {
                let face = usize::from(bold) | usize::from(italic) << 1;
                for byte in b' '..=b'~' {
                    let bytes = [byte];
                    let s = std::str::from_utf8(&bytes).unwrap();
                    let first = glyphs.text(s, 1, 2, bold, italic);
                    if byte == b' ' {
                        assert_eq!(first, None);
                    } else {
                        assert!(first.is_some(), "missing glyph for {s:?} face {face}");
                    }
                    assert_eq!(glyphs.ascii[face][usize::from(byte - b' ')], Some(first));
                    glyphs.mono.changed = None;
                    let second = glyphs.text(s, 1, 2, bold, italic);
                    assert_eq!(second, first);
                    assert!(glyphs.mono.changed.is_none());
                }
            }
        }
        assert!(glyphs.cache.is_empty());

        // Distinct faces and characters have distinct placements in the atlas.
        let regular_a = glyphs.text("A", 1, 1, false, false).unwrap();
        let bold_a = glyphs.text("A", 1, 1, true, false).unwrap();
        let italic_a = glyphs.text("A", 1, 1, false, true).unwrap();
        let bold_italic_a = glyphs.text("A", 1, 1, true, true).unwrap();
        let regular_b = glyphs.text("B", 1, 1, false, false).unwrap();
        assert_ne!((regular_a.x, regular_a.y), (bold_a.x, bold_a.y));
        assert_ne!((regular_a.x, regular_a.y), (italic_a.x, italic_a.y));
        assert_ne!((regular_a.x, regular_a.y), (bold_italic_a.x, bold_italic_a.y));
        assert_ne!((regular_a.x, regular_a.y), (regular_b.x, regular_b.y));

        // Edges outside printable ASCII and multi-codepoint clusters still use
        // the map and cluster caches.
        let _ = glyphs.text("\x1f", 1, 1, false, false);
        let _ = glyphs.text("\x7f", 1, 1, false, false);
        let box_char = glyphs.text("─", 1, 1, false, false);
        assert!(box_char.is_some());
        assert!(!glyphs.cache.is_empty());
        let cluster = glyphs.text("a\u{0301}", 1, 1, false, false);
        assert!(cluster.is_some());
        assert!(!glyphs.clusters[0].is_empty());
    }

    #[test]
    fn printable_ascii_a_face_lacks_is_drawn_as_any_other_character() {
        // A font of emoji has no equals sign, a symbol: drawn by another
        // font, it may take the room of a blank after it.
        let family = if cfg!(target_os = "macos") { "Apple Color Emoji" } else { "Noto Color Emoji" };
        let font = Font::named(family, 13.0).unwrap().expect("a color emoji font");
        assert_eq!(font.glyph('='), None);
        let mut glyphs = Glyphs::new(font, 2.0);
        let wide = glyphs.text("=", 1, 2, false, false);
        assert_eq!(glyphs.ascii[0][usize::from(b'=' - b' ')], None);
        assert_eq!(glyphs.cache.get(&('=', 0b100)), Some(&wide));
    }

    #[test]
    fn an_icon_is_drawn_once_kept_and_drawn_again_once_the_atlas_is_emptied() {
        let mut glyphs = test_glyphs();
        let plus = glyphs.icon(Icon::Plus, 28).expect("a plus");
        assert_eq!((plus.width, plus.height, plus.left, plus.top, plus.color), (28, 28, 0, 0, false));
        let coverage = icons::draw(Icon::Plus, 28);
        let row = |y: usize| &glyphs.mono.pixels[(usize::from(plus.y) + y) * glyphs.mono.size + usize::from(plus.x)..][..28];
        assert!((0..28).all(|y| row(y) == &coverage[y * 28..(y + 1) * 28]));
        // Asked again, it is where it was, drawn no more.
        glyphs.mono.changed = None;
        assert_eq!(glyphs.icon(Icon::Plus, 28), Some(plus));
        assert!(glyphs.mono.changed.is_none());
        // Each step of the spinner is an icon of its own, and so is another
        // size.
        let (first, next) = (glyphs.icon(Icon::Spinner(0), 28).unwrap(), glyphs.icon(Icon::Spinner(1), 28).unwrap());
        assert_ne!((first.x, first.y), (next.x, next.y));
        assert_eq!(glyphs.icon(Icon::Plus, 32).map(|plus| plus.width), Some(32));
        // Emptied, the atlas forgets it: it is drawn anew where it next fits.
        glyphs.mono.empty();
        glyphs.forget();
        assert!(glyphs.icons.is_empty());
        glyphs.mono.changed = None;
        assert!(glyphs.icon(Icon::Plus, 28).is_some());
        assert!(glyphs.mono.changed.is_some());
    }

    #[test]
    fn a_label_is_cut_short_to_its_room_and_left_out_where_not_even_an_ellipsis_fits() {
        let mut glyphs = test_glyphs();
        let name = "refactor the renderer";
        let whole = glyphs.label(name, (Style::Heading, Size::USUAL), 2000, [255; 3]).expect("a label").width;
        // Cut short, it is no wider than its room, with the pixel each side
        // that antialiasing takes.
        let cut = glyphs.label(name, (Style::Heading, Size::USUAL), 80, [255; 3]).expect("a label cut short").width;
        assert!(cut <= 82 && cut < whole, "{cut} of {whole}");
        // With no room, or less than an ellipsis takes, nothing is drawn:
        // never the whole name over what lies after it.
        assert_eq!(glyphs.label(name, (Style::Heading, Size::USUAL), 0, [255; 3]), None);
        assert_eq!(glyphs.label(name, (Style::Heading, Size::USUAL), 6, [255; 3]), None);
        // What stands right after a name knows where it ends, cut or whole.
        for room in [400_u16, 220, 150] {
            let drawn = glyphs.label(name, (Style::Heading, Size::USUAL), room.into(), [255; 3]).expect("a label").width;
            let said = Style::Heading.wide_in(name, f64::from(room) / glyphs.scale) * glyphs.scale;
            assert!((f64::from(drawn) - said).abs() <= 4., "{drawn} drawn and {said} said in {room}");
        }
        // So also where a word alone is cut, after the last letter that
        // fits: the room of the next one is not taken for its own.
        for (name, rooms) in [("payments-and-invoices", 40..120), (name, 30..50)] {
            let cuts = (0..name.len()).map(|end| Style::Heading.wide(&format!("{}…", &name[..end]))).collect::<Vec<_>>();
            for room in rooms.map(f64::from) {
                let fits = cuts.iter().rev().find(|&&cut| cut <= room).copied().unwrap();
                assert_eq!(Style::Heading.wide_in(name, room), fits, "{name} in {room}");
            }
        }
    }

    #[test]
    fn emptying_the_atlas_clears_the_ascii_table_and_no_room_is_not_cached() {
        let mut glyphs = test_glyphs();
        // A tiny atlas that fills up quickly and cannot grow.
        let (cw, ch) = glyphs.cell;
        let side = (cw.max(ch) * 2).next_power_of_two();
        glyphs.mono = Atlas::new(side, side, 1);
        glyphs.begin_frame();

        let before = glyphs.text("A", 1, 1, false, false).unwrap();
        assert_eq!(glyphs.emptied, 0);

        // Fill until the atlas empties once.
        for byte in b'B'..=b'~' {
            let bytes = [byte];
            let s = std::str::from_utf8(&bytes).unwrap();
            let _ = glyphs.text(s, 1, 1, false, false);
            if glyphs.emptied > 0 {
                break;
            }
        }
        assert_eq!(glyphs.emptied, 1);
        // 'A' was cleared from the ASCII table when the atlas emptied.
        assert_eq!(glyphs.ascii[0][usize::from(b'A' - b' ')], None);

        // Filling the rest of the frame's atlas triggers NoRoom; the glyph that
        // did not fit must not be cached as None.
        let mut unplaced = None;
        for byte in b'!'..=b'~' {
            if glyphs.ascii[0][usize::from(byte - b' ')].is_some() {
                continue;
            }
            let bytes = [byte];
            let s = std::str::from_utf8(&bytes).unwrap();
            if glyphs.text(s, 1, 1, false, false).is_none() {
                unplaced = Some(byte);
                break;
            }
        }
        let byte = unplaced.expect("tiny atlas should run out of room within one frame");
        assert_eq!(glyphs.ascii[0][usize::from(byte - b' ')], None);

        // Next frame can empty again and draw that glyph.
        glyphs.begin_frame();
        let bytes = [byte];
        let s = std::str::from_utf8(&bytes).unwrap();
        let placed = glyphs.text(s, 1, 1, false, false);
        assert!(placed.is_some());
        assert!(before.width > 0);
    }
}
