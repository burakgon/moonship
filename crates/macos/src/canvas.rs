//! A picture painted from shapes and lines of text, for what comes to the
//! App as a list of them: CoreGraphics and CoreText draw it into pixels this
//! side keeps. Things are placed from its top left corner, Y downwards.

use crate::cf::Cf;
use crate::font::Line;
use crate::frameworks::{ALPHA_PREMULTIPLIED_LAST, CFTypeRef, CGAffineTransform, CGPoint, CGRect, CGSize, loaded, os};

/// kCGLineCapButt, and kCGLineCapRound, which is kCGLineJoinRound too.
const BUTT: i32 = 0;
const ROUND: i32 = 1;

#[derive(Debug)]
pub struct Canvas {
    context: Cf,
    /// What the context draws into: neither read nor moved while it lives.
    pixels: Vec<u8>,
    /// How large it is in the units things are drawn in.
    size: (f64, f64),
}

/// A color of `0xrrggbbaa` in the parts CoreGraphics takes.
fn parts(color: u32) -> [f64; 4] {
    color.to_be_bytes().map(|part| f64::from(part) / 255.)
}

impl Canvas {
    /// Nothing yet, `width` by `height` pixels, `scale` of them to each unit
    /// that things are drawn in.
    pub fn new(width: usize, height: usize, scale: f64) -> Result<Canvas, String> {
        let os = os()?;
        let length = width.checked_mul(height).and_then(|n| n.checked_mul(4)).filter(|n| *n > 0).ok_or("no size to paint in")?;
        let mut pixels = vec![0u8; length];
        // SAFETY: the pixels have as many bytes as the context is told, and
        // outlive it; the color space is let go of here, the context keeps
        // its own hold on it.
        let context = unsafe {
            let space = Cf::take((os.cg.CGColorSpaceCreateWithName)(os.cg.kCGColorSpaceSRGB)).ok_or("CGColorSpaceCreateWithName gave none")?;
            Cf::take((os.cg.CGBitmapContextCreate)(pixels.as_mut_ptr().cast(), width, height, 8, width * 4, space.as_ptr(), ALPHA_PREMULTIPLIED_LAST))
        }
        .ok_or("CGBitmapContextCreate gave none")?;
        let c = context.as_ptr();
        // SAFETY: a live context.
        unsafe {
            (os.cg.CGContextTranslateCTM)(c, 0., height as f64);
            (os.cg.CGContextScaleCTM)(c, scale, -scale);
            (os.cg.CGContextSetLineJoin)(c, ROUND);
            (os.cg.CGContextSetAllowsFontSmoothing)(c, false);
            (os.cg.CGContextSetShouldSmoothFonts)(c, false);
            (os.cg.CGContextSetAllowsFontSubpixelPositioning)(c, true);
            (os.cg.CGContextSetShouldSubpixelPositionFonts)(c, true);
        }
        Ok(Canvas { context, pixels, size: (width as f64 / scale, height as f64 / scale) })
    }

    fn c(&self) -> CFTypeRef {
        self.context.as_ptr()
    }

    pub fn move_to(&mut self, x: f64, y: f64) {
        // SAFETY: a live context.
        unsafe { (loaded().cg.CGContextMoveToPoint)(self.c(), x, y) }
    }

    pub fn line_to(&mut self, x: f64, y: f64) {
        // SAFETY: a live context.
        unsafe { (loaded().cg.CGContextAddLineToPoint)(self.c(), x, y) }
    }

    /// A curve by its two handles and where it ends.
    pub fn curve_to(&mut self, [a, b, c, d, x, y]: [f64; 6]) {
        // SAFETY: a live context.
        unsafe { (loaded().cg.CGContextAddCurveToPoint)(self.c(), a, b, c, d, x, y) }
    }

    pub fn close(&mut self) {
        // SAFETY: a live context.
        unsafe { (loaded().cg.CGContextClosePath)(self.c()) }
    }

    /// Fills what was traced, in a color of `0xrrggbbaa`: it is gone then.
    pub fn fill(&mut self, color: u32) {
        let [r, g, b, a] = parts(color);
        // SAFETY: a live context.
        unsafe {
            (loaded().cg.CGContextSetRGBFillColor)(self.c(), r, g, b, a);
            (loaded().cg.CGContextFillPath)(self.c());
        }
    }

    /// Draws a line along what was traced, dashed where it says how long a
    /// dash is and the gap after it: it is gone then.
    pub fn stroke(&mut self, color: u32, width: f64, dash: Option<[f64; 2]>, round: bool) {
        let ([r, g, b, a], cg, c) = (parts(color), &loaded().cg, self.c());
        let dash = dash.unwrap_or_default();
        let dashes = if dash.iter().all(|part| *part > 0.) { dash.len() } else { 0 };
        // SAFETY: a live context, and as many lengths as are counted.
        unsafe {
            (cg.CGContextSetRGBStrokeColor)(c, r, g, b, a);
            (cg.CGContextSetLineWidth)(c, width);
            (cg.CGContextSetLineCap)(c, if round { ROUND } else { BUTT });
            (cg.CGContextSetLineDash)(c, 0., dash.as_ptr(), dashes);
            (cg.CGContextStrokePath)(c);
        }
    }

    /// Leaves these rectangles, each its left, top, width and height, out of
    /// what is drawn until `whole`.
    pub fn without(&mut self, holes: &[[f64; 4]]) {
        let (cg, c) = (&loaded().cg, self.c());
        let rect = |[x, y, width, height]: [f64; 4]| CGRect { origin: CGPoint { x, y }, size: CGSize { width, height } };
        // SAFETY: a live context; `whole` takes back what is saved here.
        unsafe {
            (cg.CGContextSaveGState)(c);
            // One after another: where two meet, both are left out.
            for hole in holes {
                (cg.CGContextAddRect)(c, rect([-1e4, -1e4, self.size.0 + 2e4, self.size.1 + 2e4]));
                (cg.CGContextAddRect)(c, rect(*hole));
                (cg.CGContextEOClip)(c);
            }
        }
    }

    pub fn whole(&mut self) {
        // SAFETY: a live context, whose state `without` saved.
        unsafe { (loaded().cg.CGContextRestoreGState)(self.c()) }
    }

    /// Draws a line of text with its pen at (`x`, `y`), turned about it by
    /// `turn` degrees clockwise, and `narrow` as wide as it is by itself.
    pub fn text(&mut self, line: &Line, (x, y): (f64, f64), turn: f64, narrow: f64, color: u32) {
        let ([r, g, b, a], cg, c) = (parts(color), &loaded().cg, self.c());
        // SAFETY: a live context and line; its state is as it was after it.
        unsafe {
            (cg.CGContextSaveGState)(c);
            (cg.CGContextSetRGBFillColor)(c, r, g, b, a);
            (cg.CGContextTranslateCTM)(c, x, y);
            if turn != 0. {
                (cg.CGContextRotateCTM)(c, turn.to_radians());
            }
            // Letters stand up in what goes downwards.
            (cg.CGContextScaleCTM)(c, narrow, -1.);
            (cg.CGContextSetTextMatrix)(c, CGAffineTransform { a: 1., d: 1., ..CGAffineTransform::default() });
            line.ink(c);
            (cg.CGContextRestoreGState)(c);
        }
    }

    /// Its pixels, rows top to bottom: red, green, blue and alpha, the
    /// colors multiplied by alpha.
    pub fn pixels(self) -> Vec<u8> {
        let Canvas { context, pixels, .. } = self;
        drop(context);
        pixels
    }
}
