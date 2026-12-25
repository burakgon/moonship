//! PNG files, through ImageIO.

use std::path::Path;

use crate::cf::{self, Cf};
use crate::frameworks::{ALPHA_INFO_MASK, ALPHA_NONE_SKIP_FIRST, ALPHA_PREMULTIPLIED_LAST, BYTE_ORDER_32_LITTLE, BYTE_ORDER_MASK, CGPoint, CGRect, CGSize, os};

/// Writes an opaque image, its pixels blue, green, red and one ignored
/// byte, rows top to bottom, as an sRGB PNG.
pub fn write(path: &Path, width: usize, height: usize, bgrx: &[u8]) -> Result<(), String> {
    assert_eq!(bgrx.len(), width * height * 4, "one pixel of four bytes for each");
    let os = os()?;
    let url = cf::url(path)?;
    let kind = cf::string("public.png")?;
    // SAFETY: the provider reads `bgrx`, which outlives the image: the
    // image is written before this returns, and released with its provider.
    unsafe {
        let space = Cf::take((os.cg.CGColorSpaceCreateWithName)(os.cg.kCGColorSpaceSRGB)).ok_or("no sRGB")?;
        let provider = Cf::take((os.cg.CGDataProviderCreateWithData)(
            std::ptr::null_mut(),
            bgrx.as_ptr().cast(),
            bgrx.len(),
            std::ptr::null(),
        ))
        .ok_or("cannot read the pixels")?;
        let info = ALPHA_NONE_SKIP_FIRST | BYTE_ORDER_32_LITTLE;
        let image = Cf::take((os.cg.CGImageCreate)(
            width,
            height,
            8,
            32,
            width * 4,
            space.as_ptr(),
            info,
            provider.as_ptr(),
            std::ptr::null(),
            false,
            0,
        ))
        .ok_or("cannot make the image")?;
        let destination = Cf::take((os.io.CGImageDestinationCreateWithURL)(url.as_ptr(), kind.as_ptr(), 1, std::ptr::null()))
            .ok_or_else(|| format!("cannot write {}", path.display()))?;
        (os.io.CGImageDestinationAddImage)(destination.as_ptr(), image.as_ptr(), std::ptr::null());
        if !(os.io.CGImageDestinationFinalize)(destination.as_ptr()) {
            return Err(format!("cannot write {}", path.display()));
        }
    }
    Ok(())
}

/// An image as `render` gives one, in the bytes of a PNG.
pub fn encode(width: usize, height: usize, rgba: &[u8]) -> Result<Vec<u8>, String> {
    if rgba.len() != width * height * 4 || rgba.is_empty() {
        return Err("incomplete image".into());
    }
    let os = os()?;
    let kind = cf::string("public.png")?;
    // SAFETY: as in `write`; the data the image is written into is read
    // within its length once that is done.
    unsafe {
        let space = Cf::take((os.cg.CGColorSpaceCreateWithName)(os.cg.kCGColorSpaceSRGB)).ok_or("no sRGB")?;
        let provider = Cf::take((os.cg.CGDataProviderCreateWithData)(std::ptr::null_mut(), rgba.as_ptr().cast(), rgba.len(), std::ptr::null())).ok_or("cannot read the pixels")?;
        let image = Cf::take((os.cg.CGImageCreate)(width, height, 8, 32, width * 4, space.as_ptr(), ALPHA_PREMULTIPLIED_LAST, provider.as_ptr(), std::ptr::null(), false, 0)).ok_or("cannot make the image")?;
        let data = Cf::take((os.cf.CFDataCreateMutable)(std::ptr::null(), 0)).ok_or("cannot hold the image")?;
        let destination = Cf::take((os.io.CGImageDestinationCreateWithData)(data.as_ptr(), kind.as_ptr(), 1, std::ptr::null())).ok_or("cannot write the image")?;
        (os.io.CGImageDestinationAddImage)(destination.as_ptr(), image.as_ptr(), std::ptr::null());
        if !(os.io.CGImageDestinationFinalize)(destination.as_ptr()) {
            return Err("cannot write the image".into());
        }
        let (bytes, length) = ((os.cf.CFDataGetBytePtr)(data.as_ptr()), (os.cf.CFDataGetLength)(data.as_ptr()));
        if bytes.is_null() || length <= 0 {
            return Err("cannot write the image".into());
        }
        Ok(std::slice::from_raw_parts(bytes, length as usize).to_vec())
    }
}

/// Writes an image held in `bytes`, of any kind ImageIO reads, as a PNG.
pub fn convert(bytes: &[u8], path: &Path) -> Result<(), String> {
    let os = os()?;
    let (data, url, kind) = (cf::data(bytes)?, cf::url(path)?, cf::string("public.png")?);
    // SAFETY: owned results of Create functions, each used while it lives.
    unsafe {
        let source = Cf::take((os.io.CGImageSourceCreateWithData)(data.as_ptr(), std::ptr::null())).ok_or("cannot read the image")?;
        let image = Cf::take((os.io.CGImageSourceCreateImageAtIndex)(source.as_ptr(), 0, std::ptr::null())).ok_or("no image")?;
        let destination = Cf::take((os.io.CGImageDestinationCreateWithURL)(url.as_ptr(), kind.as_ptr(), 1, std::ptr::null()))
            .ok_or_else(|| format!("cannot write {}", path.display()))?;
        (os.io.CGImageDestinationAddImage)(destination.as_ptr(), image.as_ptr(), std::ptr::null());
        if !(os.io.CGImageDestinationFinalize)(destination.as_ptr()) {
            return Err(format!("cannot write {}", path.display()));
        }
    }
    Ok(())
}

/// Reads an 8-bit image: its width, height and pixels, red, green, blue
/// and alpha, rows top to bottom, as stored, with no color conversion.
pub fn read(path: &Path) -> Result<(usize, usize, Vec<u8>), String> {
    let os = os()?;
    let url = cf::url(path)?;
    // SAFETY: an owned result of a Create function.
    let source = unsafe { Cf::take((os.io.CGImageSourceCreateWithURL)(url.as_ptr(), std::ptr::null())) }.ok_or_else(|| format!("cannot read {}", path.display()))?;
    pixels(&source).map_err(|reason| format!("{}: {reason}", path.display()))
}

/// The pixels of an 8-bit image held in `bytes`, as `read` gives them: of
/// a PNG, or of any other image ImageIO reads.
pub fn decode(bytes: &[u8]) -> Result<(usize, usize, Vec<u8>), String> {
    let os = os()?;
    let data = cf::data(bytes)?;
    // SAFETY: an owned result of a Create function.
    let source = unsafe { Cf::take((os.io.CGImageSourceCreateWithData)(data.as_ptr(), std::ptr::null())) }.ok_or("cannot read the image")?;
    pixels(&source)
}

/// The pixels of an image held in `bytes`, of any kind ImageIO reads, as
/// a window draws them: red, green, blue and alpha, the colors multiplied
/// by alpha, in sRGB, rows top to bottom. Grey images, images from a
/// palette, of sixteen bits a channel, are drawn into these as into any
/// other; none of more than `most` pixels is.
pub fn render(bytes: &[u8], most: usize) -> Result<(usize, usize, Vec<u8>), String> {
    let os = os()?;
    let data = cf::data(bytes)?;
    // SAFETY: owned results of Create functions; the context draws into
    // `pixels`, which holds its rows whole and outlives it.
    unsafe {
        let source = Cf::take((os.io.CGImageSourceCreateWithData)(data.as_ptr(), std::ptr::null())).ok_or("cannot read the image")?;
        let image = Cf::take((os.io.CGImageSourceCreateImageAtIndex)(source.as_ptr(), 0, std::ptr::null())).ok_or("no image")?;
        let (width, height) = ((os.cg.CGImageGetWidth)(image.as_ptr()), (os.cg.CGImageGetHeight)(image.as_ptr()));
        if width == 0 || height == 0 || width.saturating_mul(height) > most {
            return Err(format!("an image of {width} by {height} pixels"));
        }
        let space = Cf::take((os.cg.CGColorSpaceCreateWithName)(os.cg.kCGColorSpaceSRGB)).ok_or("no sRGB")?;
        let mut pixels = vec![0u8; width * height * 4];
        let context = Cf::take((os.cg.CGBitmapContextCreate)(pixels.as_mut_ptr().cast(), width, height, 8, width * 4, space.as_ptr(), ALPHA_PREMULTIPLIED_LAST))
            .ok_or("cannot draw the image")?;
        let rect = CGRect { origin: CGPoint { x: 0.0, y: 0.0 }, size: CGSize { width: width as f64, height: height as f64 } };
        (os.cg.CGContextDrawImage)(context.as_ptr(), rect, image.as_ptr());
        drop(context);
        Ok((width, height, pixels))
    }
}

/// The first image of an image source, as `read` gives it.
fn pixels(source: &Cf) -> Result<(usize, usize, Vec<u8>), String> {
    let os = os()?;
    // SAFETY: owned results of Create and Copy functions, read within
    // their lengths.
    unsafe {
        let image = Cf::take((os.io.CGImageSourceCreateImageAtIndex)(source.as_ptr(), 0, std::ptr::null())).ok_or("no image")?;
        let i = image.as_ptr();
        let (width, height) = ((os.cg.CGImageGetWidth)(i), (os.cg.CGImageGetHeight)(i));
        let (bits, component, stride) = ((os.cg.CGImageGetBitsPerPixel)(i), (os.cg.CGImageGetBitsPerComponent)(i), (os.cg.CGImageGetBytesPerRow)(i));
        let info = (os.cg.CGImageGetBitmapInfo)(i);
        if component != 8 || (bits != 24 && bits != 32) {
            return Err(format!("{bits} bits a pixel, {component} a component"));
        }
        let data = Cf::take((os.cg.CGDataProviderCopyData)((os.cg.CGImageGetDataProvider)(i))).ok_or("no pixels")?;
        let bytes = std::slice::from_raw_parts((os.cf.CFDataGetBytePtr)(data.as_ptr()), (os.cf.CFDataGetLength)(data.as_ptr()) as usize);
        let alpha = info & ALPHA_INFO_MASK;
        let little = info & BYTE_ORDER_MASK == BYTE_ORDER_32_LITTLE;
        // Where red, green, blue and alpha are among a pixel's bytes.
        let order: [usize; 4] = match (bits, alpha, little) {
            (24, ..) => [0, 1, 2, 3],
            // Alpha, or a byte skipped, first.
            (_, 2 | 4 | 6, false) => [1, 2, 3, 0],
            (_, 2 | 4 | 6, true) => [2, 1, 0, 3],
            // Alpha, or a byte skipped, last.
            (_, _, false) => [0, 1, 2, 3],
            (_, _, true) => [3, 2, 1, 0],
        };
        let opaque = matches!(alpha, 0 | 5 | 6);
        let size = bits / 8;
        let mut rgba = Vec::with_capacity(width * height * 4);
        for row in 0..height {
            for col in 0..width {
                let p = &bytes[row * stride + col * size..][..size];
                rgba.extend_from_slice(&[p[order[0]], p[order[1]], p[order[2]], if opaque || size == 3 { 255 } else { p[order[3]] }]);
            }
        }
        Ok((width, height, rgba))
    }
}
