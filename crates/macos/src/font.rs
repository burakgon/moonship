//! Fonts, through CoreText: their metrics, their glyphs, and glyphs drawn
//! into bitmaps.

use crate::cf::{self, Cf};
use crate::frameworks::{
    ALPHA_NONE, ALPHA_PREMULTIPLIED_FIRST, BYTE_ORDER_32_LITTLE, CFRange, CFTypeRef, CGPoint, CGRect, CGSize,
    TRAIT_BOLD, TRAIT_COLOR_GLYPHS, TRAIT_ITALIC, os,
};
use crate::objc::autoreleasepool;

#[path = "../../desktop/letters.rs"]
mod letters;
pub use letters::only_plain_letters;

/// A font at a size, in points.
#[derive(Clone, Debug)]
pub struct Font {
    font: Cf,
    size: f64,
}

/// A glyph drawn into a bitmap: rows top to bottom, one byte of coverage a
/// pixel, or four (blue, green, red, alpha, premultiplied) for a color
/// glyph.
#[derive(Debug, Default, Clone)]
pub struct Bitmap {
    pub width: usize,
    pub height: usize,
    /// Where the bitmap's left edge lies, in pixels right of the pen.
    pub left: i32,
    /// Where its top edge lies, in pixels above the baseline.
    pub top: i32,
    pub color: bool,
    pub data: Vec<u8>,
}

/// The families of the monospaced fonts installed, sorted as a person
/// would, but for those macOS keeps to itself.
pub fn monospaced_families() -> Result<Vec<String>, String> {
    let os = os()?;
    // SAFETY: no arguments; a Copy function's result is owned.
    let names = unsafe { Cf::take((os.ct.CTFontManagerCopyAvailableFontFamilyNames)()) }.ok_or("no font families")?;
    // SAFETY: an array of strings.
    let count = unsafe { (os.cf.CFArrayGetCount)(names.as_ptr()) };
    let mut families = Vec::new();
    for i in 0..count {
        // SAFETY: an index in the array, whose values are CFStrings, which
        // are NSStrings.
        let name = unsafe { cf::text((os.cf.CFArrayGetValueAtIndex)(names.as_ptr(), i).cast_mut().cast()) };
        if !name.starts_with('.') && Font::named(&name, 13.0)?.is_some_and(|font| font.is_monospaced()) {
            families.push(name);
        }
    }
    families.sort_by_key(|name| name.to_lowercase());
    Ok(families)
}

impl Font {
    /// The system's monospaced font, SF Mono.
    pub fn monospaced(size: f64) -> Result<Font, String> {
        let os = os()?;
        // NSFont can return nil when one window releases the last reference
        // just as another asks for the same face. Keep a single regular
        // face alive and let Core Text size it for each window.
        struct Mono(Cf);
        // SAFETY: the only object stored here is a retained CTFont. Core
        // Text explicitly supports sharing these between threads.
        unsafe impl Send for Mono {}
        unsafe impl Sync for Mono {}
        static FACE: std::sync::OnceLock<Result<Mono, String>> = std::sync::OnceLock::new();
        let face = FACE.get_or_init(|| autoreleasepool(|| {
            let class = crate::objc::class(c"NSFont").ok_or("no NSFont")?;
            // SAFETY: NSFont answers this class method; 0 is regular.
            let font = unsafe { cf::monospaced_system_font(class, 13.0, 0.0) };
            // SAFETY: an NSFont is a CTFont. Retain it before draining the pool.
            let font = unsafe { Cf::retain(font.cast_const().cast()) }.ok_or("no monospaced system font")?;
            Ok(Mono(font))
        })).as_ref().map_err(Clone::clone)?;
        // SAFETY: a live CTFont, preserving its transform and attributes.
        // A Create function returns an owned reference.
        let font = unsafe {
            Cf::take((os.ct.CTFontCreateCopyWithAttributes)(face.0.as_ptr(), size, std::ptr::null(), std::ptr::null()))
        }
        .ok_or("could not size the monospaced system font")?;
        Ok(Font { font, size })
    }

    /// The system's font, SF Pro, of a weight from -1 to 1: 0 is regular,
    /// 0.23 medium, 0.3 semibold.
    pub fn system(size: f64, weight: f64) -> Result<Font, String> {
        // SAFETY: NSFont answers this class method.
        Self::of_system(size, |class| unsafe { cf::system_font(class, size, weight) })
    }

    /// The same with figures as wide as each other, for numbers that change.
    pub fn figures(size: f64, weight: f64) -> Result<Font, String> {
        // SAFETY: as above.
        Self::of_system(size, |class| unsafe { cf::digit_font(class, size, weight) })
    }

    /// SF Mono for a letter that stands alone: bold.
    pub fn letter(size: f64) -> Result<Font, String> {
        // SAFETY: as above.
        Self::of_system(size, |class| unsafe { cf::monospaced_system_font(class, size, 0.4) })
    }

    fn of_system(size: f64, font: impl FnOnce(crate::objc::Id) -> crate::objc::Id) -> Result<Font, String> {
        os()?;
        let class = crate::objc::class(c"NSFont").ok_or("no NSFont")?;
        autoreleasepool(|| {
            // SAFETY: an autoreleased font, retained before the pool drains;
            // an NSFont is a CTFont.
            let font = unsafe { Cf::retain(font(class).cast_const().cast()) }.ok_or("no system font")?;
            Ok(Font { font, size })
        })
    }

    /// A font by its family, full or PostScript name, if installed: CoreText
    /// answers a name it does not know with another font.
    pub fn named(name: &str, size: f64) -> Result<Option<Font>, String> {
        let os = os()?;
        let wanted = cf::string(name)?;
        // SAFETY: a string and a size; null asks for no transform.
        let font = unsafe { (os.ct.CTFontCreateWithName)(wanted.as_ptr(), size, std::ptr::null()) };
        // SAFETY: a Create function's result is owned.
        let Some(font) = (unsafe { Cf::take(font) }) else { return Ok(None) };
        let names = [os.ct.CTFontCopyFamilyName, os.ct.CTFontCopyFullName, os.ct.CTFontCopyPostScriptName];
        let known = names.into_iter().any(|copy| {
            // SAFETY: a font; a Copy function's result is owned, and a
            // CFString is an NSString.
            let found = unsafe { Cf::take(copy(font.as_ptr())) };
            found.is_some_and(|found| unsafe { cf::text(found.as_id()) }.eq_ignore_ascii_case(name))
        });
        Ok(known.then_some(Font { font, size }))
    }

    /// Whether every letter is as wide as every other: a Terminal's cells
    /// need it.
    pub fn is_monospaced(&self) -> bool {
        let advances: Vec<f64> = "iMW0 .".chars().filter_map(|c| self.glyph(c)).map(|glyph| self.advance(glyph)).collect();
        advances.len() == 6 && advances.iter().all(|&a| (a - advances[0]).abs() < 0.01)
    }

    /// The same font, bold or italic or both, if it has such a face.
    pub fn styled(&self, bold: bool, italic: bool) -> Option<Font> {
        let os = os().ok()?;
        let traits = if bold { TRAIT_BOLD } else { 0 } | if italic { TRAIT_ITALIC } else { 0 };
        // SAFETY: a live font; the traits asked for under their mask.
        let font = unsafe {
            (os.ct.CTFontCreateCopyWithSymbolicTraits)(self.font.as_ptr(), self.size, std::ptr::null(), traits, TRAIT_BOLD | TRAIT_ITALIC)
        };
        // SAFETY: a Create function's result is owned.
        unsafe { Cf::take(font) }.map(|font| Font { font, size: self.size })
    }

    pub fn size(&self) -> f64 {
        self.size
    }

    /// Distances from the baseline, in points.
    pub fn ascent(&self) -> f64 {
        // SAFETY: a live font.
        unsafe { (os_unchecked().ct.CTFontGetAscent)(self.font.as_ptr()) }
    }

    pub fn descent(&self) -> f64 {
        // SAFETY: a live font.
        unsafe { (os_unchecked().ct.CTFontGetDescent)(self.font.as_ptr()) }
    }

    pub fn leading(&self) -> f64 {
        // SAFETY: a live font.
        unsafe { (os_unchecked().ct.CTFontGetLeading)(self.font.as_ptr()) }
    }

    /// Where an underline's middle lies, in points above the baseline
    /// (negative below), and how thick it is.
    pub fn underline(&self) -> (f64, f64) {
        let ct = &os_unchecked().ct;
        // SAFETY: a live font.
        unsafe { ((ct.CTFontGetUnderlinePosition)(self.font.as_ptr()), (ct.CTFontGetUnderlineThickness)(self.font.as_ptr())) }
    }

    /// Whether its glyphs are drawn in color, as emoji are.
    pub fn has_color_glyphs(&self) -> bool {
        // SAFETY: a live font.
        unsafe { (os_unchecked().ct.CTFontGetSymbolicTraits)(self.font.as_ptr()) & TRAIT_COLOR_GLYPHS != 0 }
    }

    /// The glyph that shows `c`, if this font has one.
    pub fn glyph(&self, c: char) -> Option<u16> {
        let mut units = [0; 2];
        let units = c.encode_utf16(&mut units);
        let mut glyphs = [0; 2];
        // SAFETY: as many glyphs as UTF-16 units.
        let found = unsafe {
            (os_unchecked().ct.CTFontGetGlyphsForCharacters)(self.font.as_ptr(), units.as_ptr(), glyphs.as_mut_ptr(), units.len() as isize)
        };
        (found && glyphs[0] != 0).then_some(glyphs[0])
    }

    /// How far a glyph moves the pen, in points.
    pub fn advance(&self, glyph: u16) -> f64 {
        let mut advance = CGSize::default();
        // SAFETY: one glyph, one advance; 0 is the default orientation.
        unsafe { (os_unchecked().ct.CTFontGetAdvancesForGlyphs)(self.font.as_ptr(), 0, &glyph, &mut advance, 1) };
        advance.width
    }

    /// The smallest rectangle that holds a glyph's ink, in points from the
    /// pen on the baseline, y up.
    pub fn bounds(&self, glyph: u16) -> CGRect {
        let mut rect = CGRect::default();
        // SAFETY: one glyph, one rectangle.
        unsafe { (os_unchecked().ct.CTFontGetBoundingRectsForGlyphs)(self.font.as_ptr(), 0, &glyph, &mut rect, 1) };
        rect
    }

    /// Draws a glyph into a bitmap, `scale` pixels to a point, with its pen
    /// on a pixel corner. A glyph without ink makes an empty bitmap.
    pub fn draw(&self, glyph: u16, scale: f64, color: bool) -> Bitmap {
        let ink = self.bounds(glyph);
        if ink.size.width <= 0.0 || ink.size.height <= 0.0 {
            return Bitmap { color, ..Bitmap::default() };
        }
        // One pixel more on every side, for antialiasing.
        let left = (ink.origin.x * scale).floor() as i32 - 1;
        let right = ((ink.origin.x + ink.size.width) * scale).ceil() as i32 + 1;
        let bottom = (ink.origin.y * scale).floor() as i32 - 1;
        let top = ((ink.origin.y + ink.size.height) * scale).ceil() as i32 + 1;
        let (width, height) = ((right - left) as usize, (top - bottom) as usize);
        let pen = CGPoint { x: -f64::from(left) / scale, y: -f64::from(bottom) / scale };
        // SAFETY: a live font and context, and one glyph at one position.
        let data = canvas(width, height, scale, color, |c| unsafe { (os_unchecked().ct.CTFontDrawGlyphs)(self.font.as_ptr(), &glyph, &pen, 1, c) });
        match data {
            Some(data) => Bitmap { width, height, left, top, color, data },
            None => Bitmap { color, ..Bitmap::default() },
        }
    }

    fn attributed(&self, text: &str) -> Option<Cf> {
        let os = os_unchecked();
        let string = cf::string(&letters::drawn(text)).ok()?;
        // SAFETY: a new attributed string is given a string, then attributes
        // over its whole range in UTF-16 units; it retains what it is given.
        unsafe {
            // As macOS counts it, and not as we do: one letter more than it has
            // would end the App.
            let whole = CFRange { location: 0, length: (os.cf.CFStringGetLength)(string.as_ptr()) };
            let attributed = Cf::take((os.cf.CFAttributedStringCreateMutable)(std::ptr::null(), 0))?;
            let a = attributed.as_ptr();
            (os.cf.CFAttributedStringReplaceString)(a, CFRange { location: 0, length: 0 }, string.as_ptr());
            (os.cf.CFAttributedStringSetAttribute)(a, whole, os.ct.kCTFontAttributeName, self.font.as_ptr());
            (os.cf.CFAttributedStringSetAttribute)(a, whole, os.ct.kCTForegroundColorFromContextAttributeName, os.cf.kCFBooleanTrue);
            Some(attributed)
        }
    }

    /// Text shaped as one line in this font, in the color of whatever it
    /// is drawn into.
    pub fn line(&self, text: &str) -> Option<Line> {
        let attributed = self.attributed(text)?;
        // SAFETY: the attributed string is live for the call. Take ownership of the new line.
        let line = unsafe { Cf::take((os_unchecked().ct.CTLineCreateWithAttributedString)(attributed.as_ptr()))? };
        Some(Line { line })
    }

    /// Byte offsets immediately after each wrapped line of a paragraph.
    /// CoreText looks ahead through the remaining string at every break.
    /// Bound that work on long answers. Retry the final, possibly incomplete
    /// line with its continuation so a buffer edge never becomes a break.
    pub fn line_ends(&self, text: &str, width: f64) -> Option<Vec<usize>> {
        const WINDOW: usize = 2048;
        let mut ends = Vec::new();
        let (mut start, mut window) = (0usize, WINDOW);
        while start < text.len() {
            let limit = text.floor_char_boundary(start.saturating_add(window));
            self.suggest_lines(&text[start..limit], start, width, &mut ends)?;
            if limit == text.len() {
                break;
            }
            ends.pop();
            let next = ends.last().copied().unwrap_or(0);
            if next == start {
                window = window.saturating_mul(2);
            } else {
                start = next;
                window = WINDOW;
            }
        }
        Some(ends)
    }

    fn suggest_lines(&self, text: &str, base: usize, width: f64, ends: &mut Vec<usize>) -> Option<()> {
        let attributed = self.attributed(text)?;
        let ct = &os_unchecked().ct;
        // SAFETY: the attributed string remains live while the typesetter is in use.
        let setter = unsafe { Cf::take((ct.CTTypesetterCreateWithAttributedString)(attributed.as_ptr()))? };
        let mut chars = text.chars();
        let (mut utf16, mut byte) = (0, 0);
        while byte < text.len() {
            // SAFETY: utf16 is a character boundary inside this typesetter's string.
            let count = unsafe { (ct.CTTypesetterSuggestLineBreak)(setter.as_ptr(), utf16, width) };
            if count <= 0 {
                return None;
            }
            let next = utf16 + count;
            while utf16 < next {
                let c = chars.next()?;
                utf16 += c.len_utf16() as isize;
                byte += c.len_utf8();
            }
            if utf16 != next {
                return None;
            }
            ends.push(base + byte);
        }
        Some(())
    }
}

/// kCTLineTruncationEnd: what does not fit is cut from the end.
const TRUNCATE_END: u32 = 1;

/// Text shaped by CoreText into one line: its glyphs, positioned, in a font
/// and in the fonts the system falls back to for what that one lacks.
#[derive(Debug)]
pub struct Line {
    line: Cf,
}

impl Line {
    /// How far it moves the pen, and how far it reaches above and below the
    /// baseline, in points.
    pub fn bounds(&self) -> (f64, f64, f64) {
        let (mut ascent, mut descent) = (0.0, 0.0);
        // SAFETY: a live line; the leading is not asked for.
        let advance = unsafe { (os_unchecked().ct.CTLineGetTypographicBounds)(self.line.as_ptr(), &mut ascent, &mut descent, std::ptr::null_mut()) };
        (advance, ascent, descent)
    }

    /// The line cut off at its end to fit `width` points, an ellipsis in
    /// place of what was cut; the line itself if it fits; none where not
    /// even the ellipsis does, which CoreText answers with no line.
    pub fn truncated(self, width: f64, font: &Font) -> Option<Line> {
        if self.bounds().0 <= width {
            return Some(self);
        }
        let os = os_unchecked();
        let token = font.line("\u{2026}")?;
        // SAFETY: two live lines; kCTLineTruncationEnd cuts at the end. A
        // Create function's result is owned.
        let line = unsafe { Cf::take((os.ct.CTLineCreateTruncatedLine)(self.line.as_ptr(), width, TRUNCATE_END, token.line.as_ptr())) };
        line.map(|line| Line { line })
    }

    /// Whether any of its glyphs is drawn in color, as emoji are.
    pub fn has_color_glyphs(&self) -> bool {
        let os = os_unchecked();
        // SAFETY: the line owns its runs and each run its attributes, read
        // while the line lives; a run's font is a CTFont.
        unsafe {
            let runs = (os.ct.CTLineGetGlyphRuns)(self.line.as_ptr());
            (0..(os.cf.CFArrayGetCount)(runs)).any(|i| {
                let attributes = (os.ct.CTRunGetAttributes)((os.cf.CFArrayGetValueAtIndex)(runs, i));
                let font = (os.cf.CFDictionaryGetValue)(attributes, os.ct.kCTFontAttributeName);
                !font.is_null() && (os.ct.CTFontGetSymbolicTraits)(font) & TRAIT_COLOR_GLYPHS != 0
            })
        }
    }

    /// Draws it with its pen where `context` has its origin, in the color
    /// things are filled with there.
    ///
    /// # Safety
    /// `context` must be a live context of CoreGraphics.
    pub(crate) unsafe fn ink(&self, context: CFTypeRef) {
        let os = os_unchecked();
        // SAFETY: the caller's context, and a live line.
        unsafe {
            (os.cg.CGContextSetTextPosition)(context, 0., 0.);
            (os.ct.CTLineDraw)(self.line.as_ptr(), context);
        }
    }

    /// Draws it into a bitmap `width` by `height` pixels, `scale` pixels to
    /// a point, with its pen `pen` pixels right of the bitmap's left edge and
    /// above its bottom edge. What falls outside the bitmap is cut off.
    pub fn draw(&self, width: usize, height: usize, scale: f64, pen: (f64, f64), color: bool) -> Bitmap {
        let os = os_unchecked();
        // SAFETY: a live context and line.
        let data = canvas(width, height, scale, color, |c| unsafe {
            (os.cg.CGContextSetTextPosition)(c, pen.0 / scale, pen.1 / scale);
            (os.ct.CTLineDraw)(self.line.as_ptr(), c);
        });
        let (left, top) = ((-pen.0).round() as i32, (height as f64 - pen.1).round() as i32);
        match data {
            Some(data) => Bitmap { width, height, left, top, color, data },
            None => Bitmap { color, ..Bitmap::default() },
        }
    }
}

impl Line {
    /// Draws it as `draw` does, into a color bitmap, its text in `rgb`: for
    /// a line with color glyphs, which a single color cannot draw.
    pub fn draw_colored(&self, width: usize, height: usize, scale: f64, pen: (f64, f64), rgb: [f64; 3]) -> Bitmap {
        let os = os_unchecked();
        // SAFETY: a live context and line.
        let data = canvas(width, height, scale, true, |c| unsafe {
            (os.cg.CGContextSetRGBFillColor)(c, rgb[0], rgb[1], rgb[2], 1.0);
            (os.cg.CGContextSetTextPosition)(c, pen.0 / scale, pen.1 / scale);
            (os.ct.CTLineDraw)(self.line.as_ptr(), c);
        });
        let (left, top) = ((-pen.0).round() as i32, (height as f64 - pen.1).round() as i32);
        match data {
            Some(data) => Bitmap { width, height, left, top, color: true, data },
            None => Bitmap { color: true, ..Bitmap::default() },
        }
    }
}

/// Draws into a new bitmap `width` by `height` pixels, `scale` pixels to a
/// point, and returns its pixels, rows top to bottom: coverage, as white on
/// black, or color, premultiplied over transparent.
fn canvas(width: usize, height: usize, scale: f64, color: bool, draw: impl FnOnce(CFTypeRef)) -> Option<Vec<u8>> {
    let os = os_unchecked();
    let bytes = if color { 4 } else { 1 };
    // SAFETY: CoreGraphics allocates the bitmap; the color spaces are
    // released by `Cf`, the context keeps its own reference.
    let context = unsafe {
        let space = if color {
            Cf::take((os.cg.CGColorSpaceCreateWithName)(os.cg.kCGColorSpaceSRGB))
        } else {
            Cf::take((os.cg.CGColorSpaceCreateDeviceGray)())
        }?;
        let info = if color { ALPHA_PREMULTIPLIED_FIRST | BYTE_ORDER_32_LITTLE } else { ALPHA_NONE };
        Cf::take((os.cg.CGBitmapContextCreate)(std::ptr::null_mut(), width, height, 8, 0, space.as_ptr(), info))
    }?;
    let c = context.as_ptr();
    // SAFETY: a live bitmap context of this size.
    unsafe {
        let whole = CGRect { origin: CGPoint::default(), size: CGSize { width: width as f64, height: height as f64 } };
        if color {
            (os.cg.CGContextClearRect)(c, whole);
        } else {
            // Coverage is white drawn on black.
            (os.cg.CGContextSetGrayFillColor)(c, 0.0, 1.0);
            (os.cg.CGContextFillRect)(c, whole);
            (os.cg.CGContextSetGrayFillColor)(c, 1.0, 1.0);
        }
        (os.cg.CGContextSetShouldAntialias)(c, true);
        (os.cg.CGContextSetAllowsFontSmoothing)(c, false);
        (os.cg.CGContextSetShouldSmoothFonts)(c, false);
        (os.cg.CGContextSetAllowsFontSubpixelPositioning)(c, false);
        (os.cg.CGContextSetShouldSubpixelPositionFonts)(c, false);
        (os.cg.CGContextSetAllowsFontSubpixelQuantization)(c, false);
        (os.cg.CGContextSetShouldSubpixelQuantizeFonts)(c, false);
        (os.cg.CGContextScaleCTM)(c, scale, scale);
    }
    draw(c);
    // SAFETY: the context's pixels, `stride` bytes a row.
    unsafe {
        let stride = (os.cg.CGBitmapContextGetBytesPerRow)(c);
        let pixels = (os.cg.CGBitmapContextGetData)(c).cast::<u8>();
        let mut data = Vec::with_capacity(width * height * bytes);
        for row in 0..height {
            data.extend_from_slice(std::slice::from_raw_parts(pixels.add(row * stride), width * bytes));
        }
        Some(data)
    }
}

/// The frameworks, loaded already: a `Font` exists only once they are.
fn os_unchecked() -> &'static crate::frameworks::Os {
    crate::frameworks::loaded()
}

#[cfg(test)]
mod tests {
    use super::Font;
    use std::sync::Barrier;

    /// A file of Windows begins with a byte order mark, and so does the line of it
    /// that a window shows: macOS took the mark away, and a font given to a letter
    /// that was not there ended the App.
    #[test]
    fn a_text_that_begins_with_a_byte_order_mark_is_drawn_and_broken_into_lines() {
        let font = Font::monospaced(13.).unwrap();
        for text in ["\u{feff}using System;", "\u{feff}", "\u{feff}\u{feff}x", "x\u{feff}y", "\u{fffe}x", ""] {
            // More than once: what lies behind a string is not always the same.
            for _ in 0..200 {
                assert!(font.line(text).is_some(), "{text:?}");
            }
        }
        let text = format!("\u{feff}{}", "using System; ".repeat(40));
        assert_eq!(font.line_ends(&text, 200.).unwrap().last(), Some(&text.len()));
    }

    #[test]
    fn simultaneous_windows_can_reopen_the_system_monospace_font() {
        drop(Font::monospaced(13.).unwrap());
        let start = Barrier::new(8);
        std::thread::scope(|scope| {
            let requests: Vec<_> = (0..8)
                .map(|_| {
                    scope.spawn(|| {
                        let mut unavailable = 0;
                        for round in 0..40 {
                            start.wait();
                            let size = if round < 20 { 13.0 } else { 15.5 };
                            unavailable += usize::from(Font::monospaced(size).is_err());
                        }
                        unavailable
                    })
                })
                .collect();
            let unavailable = requests.into_iter().map(|r| r.join().unwrap()).sum::<usize>();
            assert_eq!(unavailable, 0);
        });
    }
}
