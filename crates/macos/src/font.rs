//! Fonts, through CoreText: their metrics, their glyphs, and glyphs drawn
//! into bitmaps.

use crate::cf::{self, Cf};
use crate::frameworks::{
    ALPHA_NONE, ALPHA_PREMULTIPLIED_FIRST, BYTE_ORDER_32_LITTLE, CFRange, CFTypeRef, CGPoint, CGRect, CGSize,
    TRAIT_BOLD, TRAIT_COLOR_GLYPHS, TRAIT_ITALIC, os,
};
use crate::objc::autoreleasepool;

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
        os()?;
        let class = crate::objc::class(c"NSFont").ok_or("no NSFont")?;
        autoreleasepool(|| {
            // SAFETY: NSFont answers this class method; 0 is the regular
            // weight.
            let font = unsafe { cf::monospaced_system_font(class, size, 0.0) };
            // SAFETY: an autoreleased font, retained before the pool drains;
            // an NSFont is a CTFont.
            let font = unsafe { Cf::retain(font.cast_const().cast()) }.ok_or("no monospaced system font")?;
            Ok(Font { font, size })
        })
    }

    /// The system's font, SF Pro, of a weight from -1 to 1: 0 is regular,
    /// 0.23 medium, 0.3 semibold.
    pub fn system(size: f64, weight: f64) -> Result<Font, String> {
        os()?;
        let class = crate::objc::class(c"NSFont").ok_or("no NSFont")?;
        autoreleasepool(|| {
            // SAFETY: NSFont answers this class method.
            let font = unsafe { cf::system_font(class, size, weight) };
            // SAFETY: an autoreleased font, retained before the pool drains;
            // an NSFont is a CTFont.
            let font = unsafe { Cf::retain(font.cast_const().cast()) }.ok_or("no system font")?;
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

    /// `text` shaped as one line in this font, in the color of whatever it
    /// is drawn into.
    pub fn line(&self, text: &str) -> Option<Line> {
        let os = os_unchecked();
        let string = cf::string(text).ok()?;
        let whole = CFRange { location: 0, length: text.encode_utf16().count() as isize };
        // SAFETY: a new attributed string is given a string, then attributes
        // over its whole range in UTF-16 units; it retains what it is given.
        unsafe {
            let attributed = Cf::take((os.cf.CFAttributedStringCreateMutable)(std::ptr::null(), 0))?;
            let a = attributed.as_ptr();
            (os.cf.CFAttributedStringReplaceString)(a, CFRange { location: 0, length: 0 }, string.as_ptr());
            (os.cf.CFAttributedStringSetAttribute)(a, whole, os.ct.kCTFontAttributeName, self.font.as_ptr());
            (os.cf.CFAttributedStringSetAttribute)(a, whole, os.ct.kCTForegroundColorFromContextAttributeName, os.cf.kCFBooleanTrue);
            Cf::take((os.ct.CTLineCreateWithAttributedString)(a)).map(|line| Line { line })
        }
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
