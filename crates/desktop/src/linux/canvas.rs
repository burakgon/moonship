//! A picture painted from shapes and lines of text, for what comes to the
//! App as a list of them: Cairo and Pango draw it into pixels this side
//! keeps. Things are placed from its top left corner, Y downwards.
use super::font::{Line, alone};
use super::*;

library!(c"libpangocairo-1.0.so.0",
    cairo_image_surface_create_for_data(bytes: *mut u8, format: i32, w: i32, h: i32, stride: i32) -> Ptr;
    cairo_surface_status(surface: Ptr) -> i32;
    cairo_surface_flush(surface: Ptr);
    cairo_surface_destroy(surface: Ptr);
    cairo_create(surface: Ptr) -> Ptr;
    cairo_destroy(cr: Ptr);
    cairo_save(cr: Ptr);
    cairo_restore(cr: Ptr);
    cairo_scale(cr: Ptr, x: f64, y: f64);
    cairo_translate(cr: Ptr, x: f64, y: f64);
    cairo_rotate(cr: Ptr, angle: f64);
    cairo_move_to(cr: Ptr, x: f64, y: f64);
    cairo_line_to(cr: Ptr, x: f64, y: f64);
    cairo_curve_to(cr: Ptr, x1: f64, y1: f64, x2: f64, y2: f64, x: f64, y: f64);
    cairo_close_path(cr: Ptr);
    cairo_rectangle(cr: Ptr, x: f64, y: f64, w: f64, h: f64);
    cairo_set_fill_rule(cr: Ptr, rule: i32);
    cairo_clip(cr: Ptr);
    cairo_set_source_rgba(cr: Ptr, red: f64, green: f64, blue: f64, alpha: f64);
    cairo_fill(cr: Ptr);
    cairo_stroke(cr: Ptr);
    cairo_set_line_width(cr: Ptr, width: f64);
    cairo_set_line_cap(cr: Ptr, cap: i32);
    cairo_set_line_join(cr: Ptr, join: i32);
    cairo_set_dash(cr: Ptr, dashes: *const f64, count: i32, offset: f64);
);

/// CAIRO_LINE_CAP_BUTT, and CAIRO_LINE_CAP_ROUND, which is
/// CAIRO_LINE_JOIN_ROUND too.
const BUTT: i32 = 0;
const ROUND: i32 = 1;
/// The widest and highest Cairo draws into.
const SIDE: usize = 32_767;

#[derive(Debug)]
pub struct Canvas {
    cr: Ptr,
    surface: Ptr,
    /// What the surface is: neither read nor moved while it lives.
    pixels: Vec<u8>,
    /// How large it is in the units things are drawn in.
    size: (f64, f64),
}

impl Drop for Canvas {
    fn drop(&mut self) {
        let _alone = alone();
        // SAFETY: both are this side's own, let go of once.
        unsafe {
            cairo_destroy(self.cr);
            cairo_surface_destroy(self.surface);
        }
    }
}

impl Canvas {
    /// Nothing yet, `width` by `height` pixels, `scale` of them to each unit
    /// that things are drawn in.
    pub fn new(width: usize, height: usize, scale: f64) -> Result<Canvas, String> {
        if handle(c"libpangocairo-1.0.so.0") == 0 {
            return Err("install PangoCairo to see drawings".into());
        }
        if width == 0 || height == 0 || width > SIDE || height > SIDE {
            return Err("no size to paint in".into());
        }
        let _alone = alone();
        let mut pixels = vec![0u8; width * height * 4];
        // SAFETY: the pixels have as many bytes as the surface is told, and
        // outlive it. Format 0 is ARGB32.
        let (surface, cr) = unsafe {
            let surface = cairo_image_surface_create_for_data(pixels.as_mut_ptr(), 0, width as i32, height as i32, width as i32 * 4);
            (surface, cairo_create(surface))
        };
        let canvas = Canvas { cr, surface, pixels, size: (width as f64 / scale, height as f64 / scale) };
        // SAFETY: both are live; Cairo answers what it could not make with
        // an object that says so.
        unsafe {
            if cairo_surface_status(surface) != 0 {
                return Err("Cairo made no picture".into());
            }
            cairo_scale(cr, scale, scale);
            cairo_set_line_join(cr, ROUND);
        }
        Ok(canvas)
    }

    pub fn move_to(&mut self, x: f64, y: f64) {
        // SAFETY: a live context, here and below.
        unsafe { cairo_move_to(self.cr, x, y) }
    }

    pub fn line_to(&mut self, x: f64, y: f64) {
        unsafe { cairo_line_to(self.cr, x, y) }
    }

    /// A curve by its two handles and where it ends.
    pub fn curve_to(&mut self, [a, b, c, d, x, y]: [f64; 6]) {
        unsafe { cairo_curve_to(self.cr, a, b, c, d, x, y) }
    }

    pub fn close(&mut self) {
        unsafe { cairo_close_path(self.cr) }
    }

    fn color(&mut self, color: u32) {
        let [r, g, b, a] = color.to_be_bytes().map(|part| f64::from(part) / 255.);
        unsafe { cairo_set_source_rgba(self.cr, r, g, b, a) }
    }

    /// Fills what was traced, in a color of `0xrrggbbaa`: it is gone then.
    pub fn fill(&mut self, color: u32) {
        self.color(color);
        unsafe { cairo_fill(self.cr) }
    }

    /// Draws a line along what was traced, dashed where it says how long a
    /// dash is and the gap after it: it is gone then.
    pub fn stroke(&mut self, color: u32, width: f64, dash: Option<[f64; 2]>, round: bool) {
        self.color(color);
        let dash = dash.unwrap_or_default();
        let dashes = if dash.iter().all(|part| *part > 0.) { dash.len() as i32 } else { 0 };
        // SAFETY: as many lengths as are counted.
        unsafe {
            cairo_set_line_width(self.cr, width);
            cairo_set_line_cap(self.cr, if round { ROUND } else { BUTT });
            cairo_set_dash(self.cr, dash.as_ptr(), dashes, 0.);
            cairo_stroke(self.cr);
        }
    }

    /// Leaves these rectangles, each its left, top, width and height, out of
    /// what is drawn until `whole`.
    pub fn without(&mut self, holes: &[[f64; 4]]) {
        // SAFETY: `whole` takes back what is saved here. Rule 1 is even-odd.
        unsafe {
            cairo_save(self.cr);
            cairo_set_fill_rule(self.cr, 1);
            // One after another: where two meet, both are left out.
            for [x, y, width, height] in holes {
                cairo_rectangle(self.cr, -1e4, -1e4, self.size.0 + 2e4, self.size.1 + 2e4);
                cairo_rectangle(self.cr, *x, *y, *width, *height);
                cairo_clip(self.cr);
            }
            cairo_set_fill_rule(self.cr, 0);
        }
    }

    pub fn whole(&mut self) {
        unsafe { cairo_restore(self.cr) }
    }

    /// Draws a line of text with its pen at (`x`, `y`), turned about it by
    /// `turn` degrees clockwise, and `narrow` as wide as it is by itself.
    pub fn text(&mut self, line: &Line, (x, y): (f64, f64), turn: f64, narrow: f64, color: u32) {
        unsafe {
            cairo_save(self.cr);
            cairo_translate(self.cr, x, y);
            if turn != 0. {
                cairo_rotate(self.cr, turn.to_radians());
            }
            cairo_scale(self.cr, narrow, 1.);
        }
        self.color(color);
        line.ink(self.cr);
        unsafe { cairo_restore(self.cr) }
    }

    /// Its pixels, rows top to bottom: red, green, blue and alpha, the
    /// colors multiplied by alpha.
    pub fn pixels(mut self) -> Vec<u8> {
        unsafe { cairo_surface_flush(self.surface) };
        let mut pixels = std::mem::take(&mut self.pixels);
        // The surface is let go of before anything is read or moved: it has
        // no more to draw.
        drop(self);
        // On little endian machines ARGB32 is blue, green, red and alpha.
        for pixel in pixels.as_chunks_mut::<4>().0 {
            pixel.swap(0, 2);
        }
        pixels
    }
}
