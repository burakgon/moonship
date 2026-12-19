//! An SVG drawn as a picture, by AppKit: NSImage reads the file's bytes,
//! and draws them into pixels of a size this side chooses, never more than
//! `side` on either side. Each failure names the call that failed.

use crate::cf::{self, Cf};
use crate::frameworks::{ALPHA_PREMULTIPLIED_LAST, CGPoint, CGRect, CGSize, os};
use crate::objc::{self, Id, Retained, methods};
use std::ffi::c_void;

methods! {
    fn init_with_data(data: Id) -> Id = Instance c"NSImage" c"initWithData:";
    fn image_size() -> CGSize = Instance c"NSImage" c"size";
    fn draw_in_rect(rect: CGRect) = Instance c"NSImage" c"drawInRect:";
    fn graphics_context(context: *mut c_void, flipped: bool) -> Id = Class c"NSGraphicsContext" c"graphicsContextWithCGContext:flipped:";
    fn save_graphics_state() = Class c"NSGraphicsContext" c"saveGraphicsState";
    fn restore_graphics_state() = Class c"NSGraphicsContext" c"restoreGraphicsState";
    fn set_current_context(context: Id) = Class c"NSGraphicsContext" c"setCurrentContext:";
}

/// The picture of an SVG's `bytes`: its width and height in pixels, then
/// its pixels as the screen takes them, red, green, blue and alpha, the
/// colors multiplied by alpha, rows top to bottom. `scale` pixels for each
/// point it says it is, fewer where that is more than `side` on a side.
pub fn render(bytes: &[u8], scale: f64, side: usize) -> Result<(usize, usize, Vec<u8>), String> {
    let os = os()?;
    let data = cf::data(bytes)?;
    let image_class = objc::class(c"NSImage").ok_or("no NSImage")?;
    let context_class = objc::class(c"NSGraphicsContext").ok_or("no NSGraphicsContext")?;
    objc::autoreleasepool(|| {
        // SAFETY: an NSImage this side owns, made from a live CFData, which
        // is toll-free an NSData; read and drawn while it lives.
        unsafe {
            let image = Retained::take(init_with_data(cf::alloc(image_class), data.as_ptr().cast_mut().cast()))
                .ok_or("NSImage initWithData: gave no image")?;
            let CGSize { width: w, height: h } = image_size(image.id());
            if !(w.is_finite() && h.is_finite() && w >= 1. && h >= 1.) {
                return Err(format!("NSImage size: {w} by {h} points"));
            }
            let scale = scale.min(side as f64 / w.max(h));
            let (width, height) = ((w * scale).ceil(), (h * scale).ceil());
            if !(width >= 1. && height >= 1. && width <= side as f64 && height <= side as f64) {
                return Err(format!("NSImage size: {w} by {h} points"));
            }
            let (width, height) = (width as usize, height as usize);
            let length = width.checked_mul(height).and_then(|n| n.checked_mul(4)).ok_or("too many pixels")?;
            let space = Cf::take((os.cg.CGColorSpaceCreateWithName)(os.cg.kCGColorSpaceSRGB)).ok_or("CGColorSpaceCreateWithName gave none")?;
            let mut pixels = vec![0u8; length];
            let context = Cf::take((os.cg.CGBitmapContextCreate)(pixels.as_mut_ptr().cast(), width, height, 8, width * 4, space.as_ptr(), ALPHA_PREMULTIPLIED_LAST))
                .ok_or("CGBitmapContextCreate gave none")?;
            let graphics = graphics_context(context_class, context.as_ptr().cast_mut().cast(), false);
            if graphics.is_null() {
                return Err("NSGraphicsContext graphicsContextWithCGContext:flipped: gave none".to_owned());
            }
            save_graphics_state(context_class);
            set_current_context(context_class, graphics);
            draw_in_rect(image.id(), CGRect { origin: CGPoint { x: 0., y: 0. }, size: CGSize { width: width as f64, height: height as f64 } });
            restore_graphics_state(context_class);
            drop(context);
            Ok((width, height, pixels))
        }
    })
}
