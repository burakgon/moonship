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
    fn new(size: usize, bytes: usize) -> Atlas {
        Atlas { size, bytes, pixels: vec![0; size * size * bytes], shelves: Vec::new(), changed: true }
    }

    /// Finds room for a bitmap, growing the atlas when it is full.
    fn place(&mut self, width: usize, height: usize) -> (usize, usize) {
        loop {
            let size = self.size;
            if let Some(shelf) = self.shelves.iter_mut().find(|s| s.height >= height && s.height <= height * 2 && s.used + width <= size) {
                let x = shelf.used;
                shelf.used += width;
                return (x, shelf.y);
            }
            let top = self.shelves.last().map_or(0, |s| s.y + s.height);
            if top + height <= size && width <= size {
                self.shelves.push(Shelf { y: top, height, used: width });
                return (0, top);
            }
            self.grow();
        }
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
            mono: Atlas::new(512, 1),
            color: Atlas::new(256, 4),
            cache: HashMap::new(),
        }
    }

    /// The glyph that shows `c` in a face, None for a character without
    /// ink or one no font has.
    pub fn get(&mut self, c: char, bold: bool, italic: bool) -> Option<Glyph> {
        let face = u8::from(bold) | u8::from(italic) << 1;
        if let Some(&glyph) = self.cache.get(&(c, face)) {
            return glyph;
        }
        let glyph = self.make(c, face);
        self.cache.insert((c, face), glyph);
        glyph
    }

    fn make(&mut self, c: char, face: u8) -> Option<Glyph> {
        let (width, height) = self.cell;
        if let Some(coverage) = sprite(c, width, height) {
            let (x, y) = self.mono.place(width, height);
            self.mono.put(x, y, width, &coverage);
            return Some(Glyph { x: x as u16, y: y as u16, width: width as u16, height: height as u16, left: 0, top: 0, color: false });
        }
        let font = &self.faces[usize::from(face)];
        let bitmap = match font.glyph(c) {
            Some(glyph) => font.draw(glyph, self.scale, font.has_color_glyphs()),
            None => {
                let fallback = font.fallback(&c.to_string());
                let glyph = fallback.glyph(c)?;
                fallback.draw(glyph, self.scale, fallback.has_color_glyphs())
            }
        };
        self.store(&bitmap)
    }

    fn store(&mut self, bitmap: &Bitmap) -> Option<Glyph> {
        if bitmap.width == 0 || bitmap.height == 0 {
            return None;
        }
        let atlas = if bitmap.color { &mut self.color } else { &mut self.mono };
        let (x, y) = atlas.place(bitmap.width, bitmap.height);
        atlas.put(x, y, bitmap.width, &bitmap.data);
        Some(Glyph {
            x: x as u16,
            y: y as u16,
            width: bitmap.width as u16,
            height: bitmap.height as u16,
            left: bitmap.left as i16,
            top: (self.baseline as i32 - bitmap.top) as i16,
            color: bitmap.color,
        })
    }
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
