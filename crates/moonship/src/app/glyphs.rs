//! Glyphs, drawn once and kept in atlases the GPU samples: by CoreText,
//! or by Moonship itself for the characters that must fill their cells
//! exactly, such as block elements.

use std::collections::HashMap;

use macos::font::{Bitmap, Font};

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
    /// Changed since the GPU's copy was made.
    pub changed: bool,
}

#[derive(Debug)]
struct Shelf {
    y: usize,
    height: usize,
    used: usize,
}

impl Atlas {
    fn new(size: usize, largest: usize, bytes: usize) -> Atlas {
        Atlas { size, sizes: (size, largest), bytes, pixels: vec![0; size * size * bytes], shelves: Vec::new(), changed: true }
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
        (self.size, self.pixels, self.changed) = (size, pixels, true);
    }

    fn put(&mut self, x: usize, y: usize, width: usize, data: &[u8]) {
        let row_bytes = width * self.bytes;
        for (row, line) in data.chunks(row_bytes).enumerate() {
            self.pixels[((y + row) * self.size + x) * self.bytes..][..row_bytes].copy_from_slice(line);
        }
        self.changed = true;
    }
}

/// A font's glyphs at a scale, and the cell they are drawn in.
#[derive(Debug)]
pub struct Glyphs {
    /// Regular, bold, italic, bold italic.
    faces: [Font; 4],
    scale: f64,
    /// A cell's width and height, in pixels.
    pub cell: (usize, usize),
    /// The baseline, in pixels below a cell's top.
    pub baseline: usize,
    /// An underline's top, in pixels below a cell's top, and its thickness.
    pub underline: (usize, usize),
    /// A strikethrough's top and thickness.
    pub strike: (usize, usize),
    pub mono: Atlas,
    pub color: Atlas,
    cache: HashMap<(char, u8), Option<Glyph>>,
    /// Clusters of more than one code point, in each face.
    clusters: [HashMap<Box<str>, Option<Glyph>>; 4],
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
            // At most 16 MiB each: as many glyphs as an emoji a cell on a
            // 6K display, and a bound on what a program's output can take.
            mono: Atlas::new(512, 4096, 1),
            color: Atlas::new(256, 2048, 4),
            cache: HashMap::new(),
            clusters: Default::default(),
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
    /// wide; None for text without ink.
    pub fn text(&mut self, text: &str, cols: usize, bold: bool, italic: bool) -> Option<Glyph> {
        let face = usize::from(bold) | usize::from(italic) << 1;
        let mut chars = text.chars();
        if let (Some(c), None) = (chars.next(), chars.next()) {
            if let Some(&glyph) = self.cache.get(&(c, face as u8)) {
                return glyph;
            }
            let glyph = self.make(c, cols, face);
            self.cache.insert((c, face as u8), glyph);
            return glyph;
        }
        if let Some(&glyph) = self.clusters[face].get(text) {
            return glyph;
        }
        let glyph = self.shape(text, cols, face);
        self.clusters[face].insert(text.into(), glyph);
        glyph
    }

    fn make(&mut self, c: char, cols: usize, face: usize) -> Option<Glyph> {
        let (width, height) = self.cell;
        if let Some(coverage) = sprite(c, width, height) {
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
            None => self.shape(&c.to_string(), cols, face),
        }
    }

    /// Text shaped as one line and drawn into its cells. Text keeps its
    /// size and baseline, narrowed only if it is wider than its cells; color
    /// glyphs are fitted to their cells and centered in them.
    fn shape(&mut self, text: &str, cols: usize, face: usize) -> Option<Glyph> {
        let line = self.faces[face].line(text)?;
        let color = line.has_color_glyphs();
        let (advance, ascent, descent) = line.bounds();
        let scale = self.scale;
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
            return None;
        }
        self.store(&bitmap, 0, 0)
    }

    /// Puts a bitmap in its atlas, to be drawn `left` and `top` pixels from
    /// its cell's top left corner.
    fn store(&mut self, bitmap: &Bitmap, left: i32, top: i32) -> Option<Glyph> {
        if bitmap.width == 0 || bitmap.height == 0 {
            return None;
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
                (self.emptied, self.emptied_this_frame) = (self.emptied + 1, true);
                let atlas = if bitmap.color { &mut self.color } else { &mut self.mono };
                atlas.place(bitmap.width, bitmap.height)?
            }
            None => return None,
        };
        let atlas = if bitmap.color { &mut self.color } else { &mut self.mono };
        atlas.put(x, y, bitmap.width, &bitmap.data);
        Some(Glyph {
            x: x as u16,
            y: y as u16,
            width: bitmap.width as u16,
            height: bitmap.height as u16,
            left: left as i16,
            top: top as i16,
            color: bitmap.color,
        })
    }
}

/// How much something `need` long must shrink to fit in `room`.
fn fit(room: f64, need: f64) -> f64 {
    if need > room { room / need } else { 1.0 }
}

/// The coverage of a character Moonship draws itself so that it fills its
/// cell exactly and joins its neighbors without a seam: the block
/// elements, U+2580 to U+259F.
fn sprite(c: char, width: usize, height: usize) -> Option<Vec<u8>> {
    let mut coverage = vec![0u8; width * height];
    let mut fill = |x0: usize, y0: usize, x1: usize, y1: usize, value: u8| {
        for y in y0..y1.min(height) {
            for x in x0..x1.min(width) {
                coverage[y * width + x] = value;
            }
        }
    };
    let eighths = |n: u32, of: usize| (of as f64 * f64::from(n) / 8.0).round() as usize;
    let (half_w, half_h) = (width / 2, height / 2);
    let code = u32::from(c);
    match code {
        0x2580 => fill(0, 0, width, half_h, 255),
        0x2581..=0x2587 => fill(0, height - eighths(code - 0x2580, height), width, height, 255),
        0x2588 => fill(0, 0, width, height, 255),
        0x2589..=0x258f => fill(0, 0, eighths(0x2590 - code, width), height, 255),
        0x2590 => fill(half_w, 0, width, height, 255),
        0x2591 => fill(0, 0, width, height, 64),
        0x2592 => fill(0, 0, width, height, 128),
        0x2593 => fill(0, 0, width, height, 191),
        0x2594 => fill(0, 0, width, eighths(1, height), 255),
        0x2595 => fill(width - eighths(1, width), 0, width, height, 255),
        0x2596..=0x259f => {
            // Upper left, upper right, lower left, lower right.
            let quadrants = [0b0010, 0b0001, 0b1000, 0b1011, 0b1001, 0b1110, 0b1101, 0b0100, 0b0110, 0b0111][(code - 0x2596) as usize];
            let corners = [(0, 0, half_w, half_h), (half_w, 0, width, half_h), (0, half_h, half_w, height), (half_w, half_h, width, height)];
            for (bit, &(x0, y0, x1, y1)) in corners.iter().enumerate() {
                if quadrants & (0b1000 >> bit) != 0 {
                    fill(x0, y0, x1, y1, 255);
                }
            }
        }
        _ => return None,
    }
    Some(coverage)
}
