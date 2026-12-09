//! Fonts, through CoreText: their metrics, their glyphs, and glyphs drawn
//! into bitmaps.

use crate::cf::{self, Cf};
use crate::frameworks::{
    ALPHA_NONE, ALPHA_PREMULTIPLIED_FIRST, BYTE_ORDER_32_LITTLE, CFRange, CGPoint, CGRect, CGSize, TRAIT_BOLD,
    TRAIT_COLOR_GLYPHS, TRAIT_ITALIC, os,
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

    /// A font by its PostScript or family name, if installed.
    pub fn named(name: &str, size: f64) -> Result<Option<Font>, String> {
        let os = os()?;
        let name = cf::string(name)?;
        // SAFETY: a string and a size; null asks for no transform.
        let font = unsafe { (os.ct.CTFontCreateWithName)(name.as_ptr(), size, std::ptr::null()) };
        // SAFETY: a Create function's result is owned.
        Ok(unsafe { Cf::take(font) }.map(|font| Font { font, size }))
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

    /// The font that draws `text` best, this one if it can.
    pub fn fallback(&self, text: &str) -> Font {
        let made = (|| {
            let os = os().ok()?;
            let string = cf::string(text).ok()?;
            let length = text.encode_utf16().count() as isize;
            // SAFETY: a live font, a string, and its whole range in UTF-16
            // units.
            let font = unsafe { (os.ct.CTFontCreateForString)(self.font.as_ptr(), string.as_ptr(), CFRange { location: 0, length }) };
            // SAFETY: a Create function's result is owned.
            unsafe { Cf::take(font) }
        })();
        made.map_or_else(|| self.clone(), |font| Font { font, size: self.size })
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
        let os = os_unchecked();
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
        let bytes = if color { 4 } else { 1 };
        // SAFETY: CoreGraphics allocates the bitmap; the color spaces are
        // released by `Cf`, the context keeps its own reference.
        let context = unsafe {
            let space = if color {
                Cf::take((os.cg.CGColorSpaceCreateWithName)(os.cg.kCGColorSpaceSRGB))
            } else {
                Cf::take((os.cg.CGColorSpaceCreateDeviceGray)())
            };
            let Some(space) = space else { return Bitmap { color, ..Bitmap::default() } };
            let info = if color { ALPHA_PREMULTIPLIED_FIRST | BYTE_ORDER_32_LITTLE } else { ALPHA_NONE };
            Cf::take((os.cg.CGBitmapContextCreate)(std::ptr::null_mut(), width, height, 8, 0, space.as_ptr(), info))
        };
        let Some(context) = context else { return Bitmap { color, ..Bitmap::default() } };
        let c = context.as_ptr();
        // SAFETY: a live bitmap context of this size.
        let data = unsafe {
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
            let pen = CGPoint { x: -f64::from(left) / scale, y: -f64::from(bottom) / scale };
            (os.ct.CTFontDrawGlyphs)(self.font.as_ptr(), &glyph, &pen, 1, c);
            let stride = (os.cg.CGBitmapContextGetBytesPerRow)(c);
            let pixels = (os.cg.CGBitmapContextGetData)(c).cast::<u8>();
            let mut data = Vec::with_capacity(width * height * bytes);
            for row in 0..height {
                data.extend_from_slice(std::slice::from_raw_parts(pixels.add(row * stride), width * bytes));
            }
            data
        };
        Bitmap { width, height, left, top, color, data }
    }
}

/// The frameworks, loaded already: a `Font` exists only once they are.
fn os_unchecked() -> &'static crate::frameworks::Os {
    crate::frameworks::loaded()
}
