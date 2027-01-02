//! Pango shapes a run once. Cairo draws the run into the same coverage
//! or premultiplied BGRA atlas the Metal renderer uses.
use super::*;
use std::rc::Rc;

#[path = "../../letters.rs"]
mod letters;
pub use letters::only_plain_letters;

const UNIT: f64 = 1024.;
library!(c"libpangocairo-1.0.so.0",
    pango_cairo_font_map_get_default() -> Ptr;
    pango_font_map_create_context(map: Ptr) -> Ptr;
    pango_context_set_round_glyph_positions(context: Ptr, round: i32);
    pango_font_map_list_families(map: Ptr, list: *mut *mut Ptr, count: *mut i32);
    pango_font_family_get_name(family: Ptr) -> *const c_char;
    pango_font_family_is_monospace(family: Ptr) -> i32;
    pango_font_description_new() -> Ptr;
    pango_font_description_set_family(desc: Ptr, family: *const c_char);
    pango_font_description_set_absolute_size(desc: Ptr, size: f64);
    pango_font_description_set_weight(desc: Ptr, weight: i32);
    pango_font_description_set_style(desc: Ptr, style: i32);
    pango_font_description_free(desc: Ptr);
    pango_context_load_font(context: Ptr, desc: Ptr) -> Ptr;
    pango_font_has_char(font: Ptr, c: u32) -> i32;
    pango_layout_new(context: Ptr) -> Ptr;
    pango_layout_set_font_description(layout: Ptr, desc: Ptr);
    pango_layout_set_text(layout: Ptr, text: *const u8, bytes: i32);
    pango_layout_set_single_paragraph_mode(layout: Ptr, on: i32);
    pango_layout_get_size(layout: Ptr, width: *mut i32, height: *mut i32);
    pango_layout_get_baseline(layout: Ptr) -> i32;
    pango_layout_set_width(layout: Ptr, width: i32);
    pango_layout_set_wrap(layout: Ptr, mode: i32);
    pango_layout_get_iter(layout: Ptr) -> Ptr;
    pango_layout_iter_get_line_readonly(iter: Ptr) -> Ptr;
    pango_layout_line_get_start_index(line: Ptr) -> i32;
    pango_layout_iter_next_line(iter: Ptr) -> i32;
    pango_layout_iter_free(iter: Ptr);
    pango_layout_set_ellipsize(layout: Ptr, mode: i32);
    pango_cairo_show_layout(cr: Ptr, layout: Ptr);
    cairo_image_surface_create_for_data(bytes: *mut u8, format: i32, w: i32, h: i32, stride: i32) -> Ptr;
    cairo_create(surface: Ptr) -> Ptr;
    cairo_set_source_rgb(cr: Ptr, red: f64, green: f64, blue: f64);
    cairo_scale(cr: Ptr, x: f64, y: f64);
    cairo_move_to(cr: Ptr, x: f64, y: f64);
    cairo_surface_flush(surface: Ptr);
    cairo_surface_destroy(surface: Ptr);
    cairo_destroy(cr: Ptr);
    g_object_unref(object: Ptr);
    g_free(p: Ptr);
);

/// One thread at a time in Pango and Cairo. Cairo keeps ten font files
/// open, and closes one that seems to be at rest when another is wanted:
/// it decides that without the lock of whoever is reading the file, so two
/// threads that measure text at once can crash in it. The App measures on
/// one thread, its tests on many.
pub(super) struct Alone {
    _held: Option<std::sync::MutexGuard<'static, ()>>,
}

thread_local! {
    static INSIDE: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

pub(super) fn alone() -> Alone {
    static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    // Whoever is inside already goes on: a font measures as it is made.
    let first = INSIDE.try_with(|inside| inside.replace(inside.get() + 1) == 0).unwrap_or(true);
    Alone { _held: first.then(|| ONE.lock().unwrap_or_else(std::sync::PoisonError::into_inner)) }
}

impl Drop for Alone {
    fn drop(&mut self) {
        let _ = INSIDE.try_with(|inside| inside.set(inside.get().saturating_sub(1)));
    }
}

#[derive(Debug, Default)]
pub struct Bitmap {
    pub width: usize,
    pub height: usize,
    pub left: i32,
    pub top: i32,
    pub color: bool,
    pub data: Vec<u8>,
}

#[derive(Debug)]
struct Face {
    ascii: u128,
    desc: Ptr,
    context: Ptr,
    name: String,
    mono: bool,
    size: f64,
}

impl Drop for Face {
    fn drop(&mut self) {
        let _alone = alone();
        unsafe {
            g_object_unref(self.context);
            pango_font_description_free(self.desc);
        }
    }
}

#[derive(Debug, Clone)]
pub struct Font(Rc<Face>, f64, f64);

fn families() -> Result<Vec<(String, bool)>, String> {
    if handle(c"libpangocairo-1.0.so.0") == 0 {
        return Err("PangoCairo is required for font selection".into());
    }
    let _alone = alone();
    let mut list: *mut Ptr = ptr::null_mut();
    let mut count = 0;
    let mut result = Vec::new();
    // SAFETY: Pango owns each family, the caller owns the pointer array.
    unsafe {
        pango_font_map_list_families(pango_cairo_font_map_get_default(), &mut list, &mut count);
        for i in 0..count {
            let family = *list.add(i as usize);
            result.push((
                text(pango_font_family_get_name(family)),
                pango_font_family_is_monospace(family) != 0,
            ));
        }
        g_free(list.cast());
    }
    result.sort();
    Ok(result)
}

pub fn monospaced_families() -> Result<Vec<String>, String> {
    Ok(families()?
        .into_iter()
        .filter_map(|(name, mono)| mono.then_some(name))
        .collect())
}

impl Font {
    fn new(family: &str, size: f64, weight: i32, italic: bool, mono: bool) -> Result<Self, String> {
        if handle(c"libpangocairo-1.0.so.0") == 0 {
            return Err("install PangoCairo for desktop fonts".into());
        }
        let _alone = alone();
        // SAFETY: the context and font description are owned by the face.
        let face = unsafe {
            let context = pango_font_map_create_context(pango_cairo_font_map_get_default());
            pango_context_set_round_glyph_positions(context, 0);
            let desc = pango_font_description_new();
            pango_font_description_set_family(desc, name(family).as_ptr());
            pango_font_description_set_absolute_size(desc, size * UNIT);
            pango_font_description_set_weight(desc, weight);
            pango_font_description_set_style(desc, if italic { 2 } else { 0 });
            let face = pango_context_load_font(context, desc);
            let mut ascii = 0u128;
            if !face.is_null() {
                for c in 32..127 {
                    if pango_font_has_char(face, c) != 0 {
                        ascii |= 1 << c;
                    }
                }
                g_object_unref(face);
            }
            Face {
                ascii,
                desc,
                context,
                name: family.into(),
                mono,
                size,
            }
        };
        let mut font = Font(Rc::new(face), 0., 0.);
        let (_, ascent, descent) = font.line("Mg").ok_or("cannot measure font")?.bounds();
        font.1 = ascent;
        font.2 = descent;
        Ok(font)
    }

    pub fn monospaced(size: f64) -> Result<Self, String> {
        Self::new("monospace", size, 400, false, true)
    }
    pub fn system(size: f64, weight: f64) -> Result<Self, String> {
        Self::new("sans-serif", size, (400. + 670. * weight) as i32, false, false)
    }
    /// Fonts for screens have figures of one width there.
    pub fn figures(size: f64, weight: f64) -> Result<Self, String> {
        Self::system(size, weight)
    }
    pub fn letter(size: f64) -> Result<Self, String> {
        Self::new("monospace", size, 700, false, true)
    }
    pub fn named(family: &str, size: f64) -> Result<Option<Self>, String> {
        families()?
            .into_iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(family))
            .map(|(n, mono)| Self::new(&n, size, 400, false, mono))
            .transpose()
    }
    pub fn styled(&self, bold: bool, italic: bool) -> Option<Self> {
        Self::new(
            &self.0.name,
            self.size(),
            if bold { 700 } else { 400 },
            italic,
            self.0.mono,
        )
        .ok()
    }
    pub fn is_monospaced(&self) -> bool {
        self.0.mono
    }
    pub fn size(&self) -> f64 {
        self.0.size
    }
    pub fn ascent(&self) -> f64 {
        self.1
    }
    pub fn descent(&self) -> f64 {
        self.2
    }
    pub fn leading(&self) -> f64 {
        0.0
    }
    pub fn underline(&self) -> (f64, f64) {
        (-0.5 * self.2, (self.size() / 14.).max(1.))
    }
    pub fn has_color_glyphs(&self) -> bool {
        self.0.name.contains("Color Emoji")
    }
    pub fn glyph(&self, c: char) -> Option<char> {
        (c.is_ascii() && self.0.ascii & (1u128 << c as u32) != 0).then_some(c)
    }
    pub fn advance(&self, glyph: char) -> f64 {
        self.line(&glyph.to_string()).map_or(0., |l| l.bounds().0)
    }
    pub fn draw(&self, glyph: char, scale: f64, color: bool) -> Bitmap {
        if glyph == ' ' {
            return Bitmap::default();
        }
        let Some(line) = self.line(&glyph.to_string()) else {
            return Bitmap::default();
        };
        let (width, ascent, descent) = line.bounds();
        let (w, h) = (
            (width * scale).ceil() as usize,
            ((ascent + descent) * scale).ceil() as usize,
        );
        line.draw(
            w + 4,
            h + 2,
            scale,
            (2., (h + 1) as f64 - (ascent * scale).round()),
            color,
        )
    }
    /// Byte offsets immediately after each wrapped line of a paragraph.
    pub fn line_ends(&self, text: &str, width: f64) -> Option<Vec<usize>> {
        let _alone = alone();
        let line = self.line(text)?;
        let mut ends = Vec::new();
        // SAFETY: this layout owns a copy of the text. Its iterator is freed
        // before dropping the layout, and none of the borrowed lines escape.
        unsafe {
            pango_layout_set_width(line.layout, (width * UNIT) as i32);
            pango_layout_set_wrap(line.layout, 2); // PANGO_WRAP_WORD_CHAR
            let iter = pango_layout_get_iter(line.layout);
            if iter.is_null() {
                return None;
            }
            while pango_layout_iter_next_line(iter) != 0 {
                let next = pango_layout_iter_get_line_readonly(iter);
                let start = pango_layout_line_get_start_index(next) as usize;
                ends.push(start);
            }
            pango_layout_iter_free(iter);
        }
        if !text.is_empty() {
            ends.push(text.len());
        }
        Some(ends)
    }

    pub fn line(&self, s: &str) -> Option<Line> {
        let s = letters::drawn(s);
        let _alone = alone();
        let bytes = s.len().try_into().ok()?;
        // SAFETY: layout takes a copy of the text and the font description.
        let layout = unsafe {
            let layout = pango_layout_new(self.0.context);
            pango_layout_set_font_description(layout, self.0.desc);
            pango_layout_set_single_paragraph_mode(layout, 1);
            pango_layout_set_text(layout, s.as_ptr(), bytes);
            layout
        };
        Some(Line {
            layout,
            color: s.chars().any(|c| matches!(c as u32, 0xfe0f | 0x1f000..=0x1faff)),
        })
    }
}

#[derive(Debug)]
pub struct Line {
    layout: Ptr,
    color: bool,
}

impl Drop for Line {
    fn drop(&mut self) {
        let _alone = alone();
        unsafe { g_object_unref(self.layout) };
    }
}

impl Line {
    pub fn bounds(&self) -> (f64, f64, f64) {
        let _alone = alone();
        let (mut w, mut h) = (0, 0);
        // SAFETY: layout is live, and both integers are writable.
        unsafe {
            pango_layout_get_size(self.layout, &mut w, &mut h);
            let y = pango_layout_get_baseline(self.layout);
            (w as f64 / UNIT, y as f64 / UNIT, (h - y) as f64 / UNIT)
        }
    }

    pub fn truncated(self, width: f64, font: &Font) -> Option<Self> {
        let _alone = alone();
        if width <= 0. {
            return None;
        }
        if self.bounds().0 > width {
            if font.line("…")?.bounds().0 > width {
                return None;
            }
            unsafe {
                pango_layout_set_width(self.layout, (width * UNIT) as i32);
                pango_layout_set_ellipsize(self.layout, 3);
            }
        }
        Some(self)
    }
    pub fn has_color_glyphs(&self) -> bool {
        self.color
    }
    /// Draws it with its pen where `cr` has its origin, in the color set
    /// there.
    pub(super) fn ink(&self, cr: Ptr) {
        let _alone = alone();
        let baseline = self.bounds().1;
        // SAFETY: a live layout, and the caller's live Cairo context.
        unsafe {
            cairo_move_to(cr, 0., -baseline);
            pango_cairo_show_layout(cr, self.layout);
        }
    }
    pub fn draw(&self, width: usize, height: usize, scale: f64, pen: (f64, f64), color: bool) -> Bitmap {
        self.raster(width, height, scale, pen, color, [1.; 3])
    }
    pub fn draw_colored(&self, width: usize, height: usize, scale: f64, pen: (f64, f64), rgb: [f64; 3]) -> Bitmap {
        self.raster(width, height, scale, pen, true, rgb)
    }
    fn raster(&self, width: usize, height: usize, scale: f64, pen: (f64, f64), color: bool, rgb: [f64; 3]) -> Bitmap {
        if width == 0 || height == 0 || width > 16384 || height > 16384 {
            return Bitmap::default();
        }
        let _alone = alone();
        let stride = if color { width * 4 } else { width.next_multiple_of(4) };
        let mut data = vec![0u8; stride * height];
        let top = height as f64 - pen.1;
        let baseline = self.bounds().1;
        // SAFETY: the Cairo surface borrows data only within this block.
        // On little endian machines ARGB32 gives premultiplied BGRA.
        unsafe {
            let surface = cairo_image_surface_create_for_data(
                data.as_mut_ptr(),
                if color { 0 } else { 2 },
                width as i32,
                height as i32,
                stride as i32,
            );
            let cr = cairo_create(surface);
            cairo_set_source_rgb(cr, rgb[0], rgb[1], rgb[2]);
            cairo_scale(cr, scale, scale);
            cairo_move_to(cr, pen.0 / scale, top / scale - baseline);
            pango_cairo_show_layout(cr, self.layout);
            cairo_destroy(cr);
            cairo_surface_flush(surface);
            cairo_surface_destroy(surface);
        }
        if !color && stride != width {
            for y in 1..height {
                data.copy_within(y * stride..y * stride + width, y * width);
            }
            data.truncate(width * height);
        }
        Bitmap {
            width,
            height,
            left: (-pen.0).round() as i32,
            top: top.round() as i32,
            color,
            data,
        }
    }
}
