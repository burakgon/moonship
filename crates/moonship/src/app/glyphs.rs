//! Glyphs, drawn once and kept in atlases the GPU samples: by CoreText,
//! or by Moonship itself for the characters that must fill their cells
//! exactly, such as block elements.

use std::collections::HashMap;

use macos::font::{Bitmap, Font};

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
    /// A row's title.
    Title,
    /// What an Agent says, under its title.
    Message,
    /// The Main area's title.
    Heading,
    /// The Attention strip's heading; an Agent it points to, and that
    /// Agent's Status.
    Caption,
    Entry,
    Note,
    /// A file or a command, as the user would type it: in SF Mono.
    Code,
}

impl Style {
    const ALL: [Style; 7] = [Style::Title, Style::Message, Style::Heading, Style::Caption, Style::Entry, Style::Note, Style::Code];

    /// Its size in points, and its weight.
    fn font(self) -> (f64, f64) {
        match self {
            Style::Title => (13.0, 0.23),
            Style::Message => (12.0, 0.0),
            Style::Heading => (13.0, 0.3),
            Style::Caption => (11.0, 0.3),
            Style::Entry => (12.5, 0.0),
            Style::Note => (11.5, 0.0),
            Style::Code => (11.0, 0.0),
        }
    }
}

/// A label's text, style, room in pixels and color.
type LabelKey = (Box<str>, Style, u16, [u8; 3]);

/// No room in the atlases for a glyph this frame: they are full and were
/// emptied once already.
#[derive(Debug)]
struct NoRoom;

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
    cache: HashMap<(char, u8), Option<Glyph>>,
    /// Clusters of more than one code point, in each face.
    clusters: [HashMap<Box<str>, Option<Glyph>>; 4],
    /// The App's fonts, made when first used, and its labels.
    ui: [Option<Font>; Style::ALL.len()],
    labels: HashMap<LabelKey, Option<Glyph>>,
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
            cache: HashMap::new(),
            clusters: Default::default(),
            ui: Default::default(),
            labels: HashMap::new(),
            emptied: 0,
            emptied_this_frame: false,
        }
    }

    /// Starts a frame: the glyphs it asks for are drawn into the atlases if
    /// they are not there, and the atlases are emptied if they are full.
    pub fn begin_frame(&mut self) {
        self.emptied_this_frame = false;
    }

    /// The glyph that shows a cell's text, a grapheme cluster `cols` cells
    /// wide, with `room` cells for it if it is a symbol wider than them (the
    /// blanks after it); None for text without ink.
    pub fn text(&mut self, text: &str, cols: usize, room: usize, bold: bool, italic: bool) -> Option<Glyph> {
        let face = usize::from(bold) | usize::from(italic) << 1;
        let mut chars = text.chars();
        if let (Some(c), None) = (chars.next(), chars.next()) {
            // Only a symbol may take more room than its cells.
            let room = if room > cols && vt::is_symbol(c) { room } else { cols };
            let key = (c, (face | usize::from(room > cols) << 2) as u8);
            if let Some(&glyph) = self.cache.get(&key) {
                return glyph;
            }
            // A glyph there was no room for is asked for again next frame.
            let glyph = self.make(c, cols, room, face).ok()?;
            self.cache.insert(key, glyph);
            return glyph;
        }
        if let Some(&glyph) = self.clusters[face].get(text) {
            return glyph;
        }
        let glyph = self.shape(text, cols, cols, face).ok()?;
        self.clusters[face].insert(text.into(), glyph);
        glyph
    }

    /// Text in one of the App's styles, cut off with an ellipsis to fit
    /// `room` pixels, drawn in `color`; to be placed with its baseline's
    /// start at the point it is drawn at. None for text without ink.
    pub fn label(&mut self, text: &str, style: Style, room: usize, color: [u8; 3]) -> Option<Glyph> {
        let key: LabelKey = (text.into(), style, room.min(usize::from(u16::MAX)) as u16, color);
        if let Some(&glyph) = self.labels.get(&key) {
            return glyph;
        }
        let index = Style::ALL.iter().position(|&s| s == style)?;
        if self.ui[index].is_none() {
            let (size, weight) = style.font();
            let font = if style == Style::Code { Font::monospaced(size) } else { Font::system(size, weight) };
            self.ui[index] = Some(font.ok()?);
        }
        let font = self.ui[index].clone()?;
        let scale = self.scale;
        let line = font.line(text)?.truncated(room as f64 / scale, &font);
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

    fn make(&mut self, c: char, cols: usize, room: usize, face: usize) -> Result<Option<Glyph>, NoRoom> {
        let (width, height) = self.cell;
        if let Some(coverage) = sprite(c, width, height, self.light) {
            return self.store(&Bitmap { width, height, left: 0, top: 0, color: false, data: coverage }, 0, 0);
        }
        let font = &self.faces[face];
        match font.glyph(c) {
            Some(glyph) => {
                let bitmap = font.draw(glyph, self.scale, font.has_color_glyphs());
                self.store(&bitmap, bitmap.left, self.baseline as i32 - bitmap.top)
            }
            // What the font lacks, the system's other fonts draw, as they
            // draw clusters: an emoji in color, a symbol as text.
            None => self.shape(&c.to_string(), cols, room, face),
        }
    }

    /// Text shaped as one line and drawn into its cells. Text keeps its
    /// size and baseline, narrowed only if it is wider than its cells; color
    /// glyphs are fitted to their cells and centered in them.
    fn shape(&mut self, text: &str, cols: usize, room: usize, face: usize) -> Result<Option<Glyph>, NoRoom> {
        let Some(line) = self.faces[face].line(text) else { return Ok(None) };
        let color = line.has_color_glyphs();
        let (advance, ascent, descent) = line.bounds();
        let scale = self.scale;
        let cols = if advance * scale > (self.cell.0 * cols) as f64 { room } else { cols };
        let (width, height) = (self.cell.0 * cols, self.cell.1);
        let (w, h) = (width as f64, height as f64);
        let (fit, pen) = if color {
            let fit = fit(w, advance * scale).min(fit(h, (ascent + descent) * scale));
            (fit, ((w - advance * scale * fit) / 2.0, (h - (ascent + descent) * scale * fit) / 2.0 + descent * scale * fit))
        } else {
            (fit(w, advance * scale), (0.0, h - self.baseline as f64))
        };
        let bitmap = line.draw(width, height, scale * fit, pen, color);
        if bitmap.data.iter().all(|&byte| byte == 0) {
            return Ok(None);
        }
        self.store(&bitmap, 0, 0)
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
                self.cache.clear();
                self.clusters.iter_mut().for_each(HashMap::clear);
                self.labels.clear();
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
