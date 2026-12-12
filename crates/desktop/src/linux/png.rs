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

pub fn render(bytes: &[u8], most: usize) -> Result<(usize, usize, Vec<u8>), String> {
    let (w, h, mut data) = pixels(bytes, most)?;
    for px in data.as_chunks_mut::<4>().0 {
        let a = u16::from(px[3]);
        for c in &mut px[..3] {
            *c = ((u16::from(*c) * a + 127) / 255) as u8;
        }
    }
    Ok((w, h, data))
}
