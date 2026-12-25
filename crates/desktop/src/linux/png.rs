//! The simplified libpng interface. Check dimensions before allocating.
use super::*;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

#[repr(C)]
struct Image {
    opaque: Ptr,
    version: u32,
    width: u32,
    height: u32,
    format: u32,
    flags: u32,
    entries: u32,
    error: u32,
    message: [c_char; 64],
}

impl Image {
    fn new() -> Self {
        Self {
            version: 1,
            ..unsafe { std::mem::zeroed() }
        }
    }
    fn reason(&self) -> String {
        unsafe { text(self.message.as_ptr()) }
    }
}

impl Drop for Image {
    fn drop(&mut self) {
        unsafe { png_image_free(self) };
    }
}

library!(c"libpng16.so.16",
    png_image_begin_read_from_memory(image: *mut Image, data: *const u8, size: usize) -> i32;
    png_image_finish_read(image: *mut Image, background: Ptr, buf: *mut u8, stride: i32, palette: Ptr) -> i32;
    png_image_free(image: *mut Image);
    png_image_write_to_file(image: *mut Image, name: *const c_char, convert: i32, buf: *const u8, stride: i32, palette: Ptr) -> i32;
    png_image_write_to_memory(image: *mut Image, memory: *mut u8, size: *mut usize, convert: i32, buf: *const u8, stride: i32, palette: Ptr) -> i32;
);

pub fn write(path: &Path, width: usize, height: usize, bgrx: &[u8]) -> Result<(), String> {
    let mut image = Image::new();
    image.width = width.try_into().map_err(|_| "image too wide")?;
    image.height = height.try_into().map_err(|_| "image too tall")?;
    image.format = 0x12; // PNG_FORMAT_BGR
    if width.checked_mul(height).and_then(|n| n.checked_mul(4)) != Some(bgrx.len()) {
        return Err("incomplete image".into());
    }
    let mut bgr = Vec::with_capacity(width * height * 3);
    for pixel in bgrx.as_chunks::<4>().0 {
        bgr.extend_from_slice(&pixel[..3]);
    }
    let filename = CString::new(path.as_os_str().as_bytes()).map_err(|_| "invalid file name")?;
    // SAFETY: bgr contains exactly width * height RGB triples.
    if unsafe { png_image_write_to_file(&mut image, filename.as_ptr(), 0, bgr.as_ptr(), 0, ptr::null_mut()) } == 0 {
        return Err(image.reason());
    }
    Ok(())
}

/// An image as `render` gives one, in the bytes of a PNG.
pub fn encode(width: usize, height: usize, rgba: &[u8]) -> Result<Vec<u8>, String> {
    let mut image = Image::new();
    image.width = width.try_into().map_err(|_| "image too wide")?;
    image.height = height.try_into().map_err(|_| "image too tall")?;
    image.format = 3; // PNG_FORMAT_RGBA
    if rgba.is_empty() || width.checked_mul(height).and_then(|n| n.checked_mul(4)) != Some(rgba.len()) {
        return Err("incomplete image".into());
    }
    // A PNG's colors are not multiplied by how much is seen of them.
    let mut plain = rgba.to_vec();
    for px in plain.as_chunks_mut::<4>().0 {
        let a = u32::from(px[3]);
        if a != 0 && a != 255 {
            for c in &mut px[..3] {
                *c = ((u32::from(*c) * 255 + a / 2) / a).min(255) as u8;
            }
        }
    }
    // More than it can take where nothing in it gets shorter.
    let mut size = rgba.len() + rgba.len() / 50 + height + 4096;
    let mut out = vec![0; size];
    // SAFETY: `plain` holds exactly width * height pixels of four bytes, and
    // `out` as many as `size` says.
    if unsafe { png_image_write_to_memory(&raw mut image, out.as_mut_ptr(), &raw mut size, 0, plain.as_ptr(), 0, ptr::null_mut()) } == 0 {
        return Err(image.reason());
    }
    out.truncate(size);
    Ok(out)
}

pub fn read(path: &Path) -> Result<(usize, usize, Vec<u8>), String> {
    decode(&std::fs::read(path).map_err(|e| e.to_string())?)
}

pub fn decode(bytes: &[u8]) -> Result<(usize, usize, Vec<u8>), String> {
    pixels(bytes, 128 << 20)
}

fn pixels(bytes: &[u8], most: usize) -> Result<(usize, usize, Vec<u8>), String> {
    let mut image = Image::new();
    // SAFETY: input stays alive through png_image_finish_read.
    if unsafe { png_image_begin_read_from_memory(&mut image, bytes.as_ptr(), bytes.len()) } == 0 {
        return Err(image.reason());
    }
    let (w, h) = (image.width as usize, image.height as usize);
    if w == 0 || h == 0 || w.saturating_mul(h) > most.min(isize::MAX as usize / 4) {
        return Err(format!("image too large ({w} × {h})"));
    }
    // A 16-bit PNG without a profile is sRGB, as are Moonship's colors.
    image.flags |= 4; // PNG_IMAGE_FLAG_16BIT_sRGB
    image.format = 3; // PNG_FORMAT_RGBA
    let mut data = vec![0; w * h * 4];
    // SAFETY: the default stride is w * 4.
    if unsafe { png_image_finish_read(&mut image, ptr::null_mut(), data.as_mut_ptr(), 0, ptr::null_mut()) } == 0 {
        return Err(image.reason());
    }
    Ok((w, h, data))
}

library!(c"libgdk_pixbuf-2.0.so.0",
    gdk_pixbuf_loader_new() -> Ptr;
    gdk_pixbuf_loader_write(loader: Ptr, data: *const u8, size: usize, error: Ptr) -> i32;
    gdk_pixbuf_loader_close(loader: Ptr, error: Ptr) -> i32;
    gdk_pixbuf_loader_get_pixbuf(loader: Ptr) -> Ptr;
    gdk_pixbuf_get_width(image: Ptr) -> i32;
    gdk_pixbuf_get_height(image: Ptr) -> i32;
    gdk_pixbuf_get_rowstride(image: Ptr) -> i32;
    gdk_pixbuf_get_n_channels(image: Ptr) -> i32;
    gdk_pixbuf_get_bits_per_sample(image: Ptr) -> i32;
    gdk_pixbuf_read_pixels(image: Ptr) -> *const u8;
);

library!(c"libgobject-2.0.so.0",
    g_object_unref(object: Ptr);
);

/// The pixels of a picture that is no PNG, by the library every GTK program
/// brings along; none where there is none.
fn others(bytes: &[u8], most: usize) -> Result<(usize, usize, Vec<u8>), String> {
    if super::handle(c"libgdk_pixbuf-2.0.so.0") == 0 || super::handle(c"libgobject-2.0.so.0") == 0 {
        return Err("this computer has nothing that reads such a picture".into());
    }
    let none = ptr::null_mut();
    // SAFETY: the loader owns its picture, whose pixels are read, within the
    // rows it says it has, before the loader is let go of.
    unsafe {
        let loader = gdk_pixbuf_loader_new();
        let written = gdk_pixbuf_loader_write(loader, bytes.as_ptr(), bytes.len(), none) != 0;
        let closed = gdk_pixbuf_loader_close(loader, none) != 0;
        let image = if written && closed { gdk_pixbuf_loader_get_pixbuf(loader) } else { none };
        let read = || {
            if image.is_null() {
                return Err("not a picture that can be read".to_owned());
            }
            let (w, h) = (gdk_pixbuf_get_width(image).max(0) as usize, gdk_pixbuf_get_height(image).max(0) as usize);
            let (stride, channels) = (gdk_pixbuf_get_rowstride(image).max(0) as usize, gdk_pixbuf_get_n_channels(image) as usize);
            if w == 0 || h == 0 || w.saturating_mul(h) > most || !matches!(channels, 3 | 4) || gdk_pixbuf_get_bits_per_sample(image) != 8 || stride < w * channels {
                return Err(format!("a picture of {w} by {h} pixels"));
            }
            let from = gdk_pixbuf_read_pixels(image);
            let mut data = Vec::with_capacity(w * h * 4);
            for y in 0..h {
                let row = std::slice::from_raw_parts(from.add(y * stride), w * channels);
                for px in row.chunks_exact(channels) {
                    data.extend_from_slice(&[px[0], px[1], px[2], if channels == 4 { px[3] } else { 255 }]);
                }
            }
            Ok((w, h, data))
        };
        let pixels = read();
        g_object_unref(loader);
        pixels
    }
}

pub fn render(bytes: &[u8], most: usize) -> Result<(usize, usize, Vec<u8>), String> {
    let (w, h, mut data) = if bytes.starts_with(b"\x89PNG") { pixels(bytes, most)? } else { others(bytes, most)? };
    for px in data.as_chunks_mut::<4>().0 {
        let a = u16::from(px[3]);
        for c in &mut px[..3] {
            *c = ((u16::from(*c) * a + 127) / 255) as u8;
        }
    }
    Ok((w, h, data))
}
