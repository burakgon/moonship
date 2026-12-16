//! Pictures sent with a message, or about to be, as thumbnails: read and
//! scaled on a thread of their own, never in a frame, given to the
//! renderer, and let go of with the chat.

use crate::app::renderer;
use std::collections::HashSet;
use std::hash::{Hash, Hasher};
use std::path::PathBuf;
use std::sync::mpsc;

/// The most pixels of a picture read for a thumbnail.
const MOST: usize = 64 << 20;

/// A thumbnail to make: of the picture at `path`, `width` by `height`
/// pixels, its corners rounded `radius` pixels.
struct Job {
    key: u64,
    path: PathBuf,
    width: usize,
    height: usize,
    radius: f64,
}

#[derive(Default)]
pub struct Pictures {
    ask: Option<mpsc::Sender<Job>>,
    done: Option<mpsc::Receiver<(u64, bool)>>,
    /// The thumbnails asked for, and those that could not be made.
    asked: HashSet<u64>,
    failed: HashSet<u64>,
    made: usize,
}

/// The key of a thumbnail of the picture at `path`, so large.
pub fn key(path: &str, width: usize, height: usize) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (path, width, height).hash(&mut h);
    h.finish()
}

impl Pictures {
    /// The thumbnail of the picture at `path`, `width` by `height` pixels:
    /// its key once it can be drawn; asked for if it was not. None while
    /// it is being made, or when it cannot be.
    pub fn want(&mut self, waker: &desktop::window::Waker, path: &str, width: usize, height: usize, radius: f64) -> Option<u64> {
        let key = key(path, width, height);
        if self.failed.contains(&key) || width == 0 || height == 0 {
            return None;
        }
        if self.asked.insert(key) {
            if self.ask.is_none() {
                let (ask, asked) = mpsc::channel::<Job>();
                let (answer, done) = mpsc::channel();
                let waker = waker.clone();
                std::thread::spawn(move || {
                    for job in asked {
                        let made = std::fs::read(&job.path).ok().and_then(|bytes| thumbnail(&bytes, job.width, job.height, job.radius));
                        let ok = made.is_some();
                        if let Some(pixels) = made {
                            renderer::give_picture(job.key, job.width, job.height, pixels);
                        }
                        if answer.send((job.key, ok)).is_err() {
                            return;
                        }
                        waker.wake();
                    }
                });
                (self.ask, self.done) = (Some(ask), Some(done));
            }
            if let Some(ask) = &self.ask {
                let _ = ask.send(Job { key, path: PathBuf::from(path), width, height, radius });
            }
            return None;
        }
        renderer::has_picture(key).then_some(key)
    }

    /// How many thumbnails were asked for, made, and could not be.
    pub fn counts(&self) -> (usize, usize, usize) {
        (self.asked.len(), self.made, self.failed.len())
    }

    /// Takes in what was made meanwhile; whether to draw again.
    pub fn poll(&mut self) -> bool {
        let Some(done) = &self.done else { return false };
        let mut any = false;
        while let Ok((key, ok)) = done.try_recv() {
            if ok {
                self.made += 1;
            } else {
                self.failed.insert(key);
            }
            any = true;
        }
        any
    }

}

impl Drop for Pictures {
    fn drop(&mut self) {
        let keys: Vec<u64> = self.asked.iter().copied().collect();
        renderer::forget_pictures(&keys);
    }
}

/// A picture's pixels made `width` by `height`: the middle of it, as much
/// as fills that shape, each pixel the average of those it covers, its
/// corners rounded `radius` pixels; red, green, blue and alpha multiplied
/// by alpha, as a texture takes them.
pub fn thumbnail(bytes: &[u8], width: usize, height: usize, radius: f64) -> Option<Vec<u8>> {
    let (sw, sh, source) = desktop::png::render(bytes, MOST).ok()?;
    if sw == 0 || sh == 0 {
        return None;
    }
    // As much of the middle as has the thumbnail's shape.
    let (cw, ch) = if sw * height > sh * width { ((sh * width / height).max(1), sh) } else { (sw, (sw * height / width).max(1)) };
    let (ox, oy) = ((sw - cw) / 2, (sh - ch) / 2);
    let mut out = vec![0u8; width * height * 4];
    for ty in 0..height {
        let y0 = oy + ty * ch / height;
        let y1 = (oy + (ty + 1) * ch / height).max(y0 + 1).min(sh);
        for tx in 0..width {
            let x0 = ox + tx * cw / width;
            let x1 = (ox + (tx + 1) * cw / width).max(x0 + 1).min(sw);
            let mut sum = [0u32; 4];
            for y in y0..y1 {
                let row = &source[(y * sw + x0) * 4..(y * sw + x1) * 4];
                for px in row.as_chunks::<4>().0 {
                    for (total, &c) in sum.iter_mut().zip(px) {
                        *total += u32::from(c);
                    }
                }
            }
            let n = ((y1 - y0) * (x1 - x0)) as u32;
            let at = (ty * width + tx) * 4;
            for (c, total) in sum.iter().enumerate() {
                out[at + c] = (total / n) as u8;
            }
        }
    }
    round(&mut out, width, height, radius);
    Some(out)
}

/// Makes the corners round: what lies outside goes clear, its edge soft.
fn round(pixels: &mut [u8], width: usize, height: usize, radius: f64) {
    let r = radius.min(width as f64 / 2.).min(height as f64 / 2.);
    if r <= 0. {
        return;
    }
    let span = r.ceil() as usize;
    for y in 0..span.min(height) {
        for x in 0..span.min(width) {
            // How far the pixel's middle lies outside the corner's circle.
            let (dx, dy) = (r - (x as f64 + 0.5), r - (y as f64 + 0.5));
            let cover = (r - (dx * dx + dy * dy).sqrt() + 0.5).clamp(0., 1.);
            if cover >= 1. {
                continue;
            }
            for (cx, cy) in [(x, y), (width - 1 - x, y), (x, height - 1 - y), (width - 1 - x, height - 1 - y)] {
                let at = (cy * width + cx) * 4;
                for c in 0..4 {
                    pixels[at + c] = (f64::from(pixels[at + c]) * cover).round() as u8;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corners_go_clear_and_the_middle_stays() {
        let mut pixels = vec![255u8; 20 * 10 * 4];
        round(&mut pixels, 20, 10, 4.);
        assert_eq!(pixels[3], 0, "the very corner is clear");
        assert_eq!(pixels[(5 * 20 + 10) * 4 + 3], 255, "the middle is whole");
        let edge = pixels[(4 * 20) * 4 + 3];
        assert_eq!(edge, 255, "past the radius, the edge is whole");
    }
}
