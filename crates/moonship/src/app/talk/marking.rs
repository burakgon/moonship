//! A picture marked before it goes (0.29), in the chat's place: boxes,
//! arrows, a pen, numbered pins, words and covers, in one of six inks.
//! The marks are drawn as the browser's screenshot editor draws its own
//! (`browser/Review.m`, `browser/Markup.h`): a white edge around each, its
//! size from the picture's, a tap with a box or an arrow a pin, a cover
//! black over whole pixels, a hundred marks at most. Done keeps the marked
//! picture as a new one in the field, in the place of the one marked; a
//! picture of the conversation marked goes to the field as a copy.

use super::text;
use super::view::{Frame, Talk};
use crate::app::{
    attached::File,
    card::{Paint, tint},
    glyphs::Style,
    look,
    renderer::{self, Align, Mark},
    sidebar::Rect,
    text_keys,
    theme::Theme,
};
use desktop::window::{Event, KeyKind, MouseKind, Pointer, View, modifiers};
use std::fmt::Write as _;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, mpsc};

const ESCAPE: u16 = 0x35;
const RETURN: u16 = 0x24;
const ENTER: u16 = 0x4c;
const DELETE: u16 = 0x33;
/// The bar over the picture, and the tools under it: in one row, or in
/// two where the pane is narrower than `NARROW`.
const BAR: f64 = 52.;
const ROW: f64 = 30.;
const NARROW: f64 = 640.;
/// The most marks, as the browser's editor keeps.
pub const MOST: usize = 100;
/// The largest picture marked, in pixels, and the longest side of the copy
/// it is shown from.
const LARGEST: usize = 40 << 20;
const WORK: usize = 2048;
/// The words' size and a pin's number's, in points of a picture 950
/// pixels on its longer side.
const WORDS: f64 = 18.;
const NUMBER: f64 = 12.;
const BOLD: f64 = 0.4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Box,
    Arrow,
    Pen,
    Pin,
    Words,
    Cover,
}

/// Each tool: its name, its key, and what it does, said in the bar.
const TOOLS: [(Tool, &str, &str, &str); 6] = [
    (Tool::Box, "Box", "b", "Drag a box around what you mean; a click puts a numbered pin."),
    (Tool::Arrow, "Arrow", "a", "Drag from where the arrow starts to what it shows; a click puts a pin."),
    (Tool::Pen, "Pen", "p", "Drag to draw freely."),
    (Tool::Pin, "Pin", "n", "Click to put a numbered pin, to name in the message."),
    (Tool::Words, "Words", "t", "Click where the words go and type them; ↩ ends them."),
    (Tool::Cover, "Cover", "c", "Drag over what nobody should see: it is black in the picture that goes."),
];

/// Cover stands apart from the others, after the inks they draw with: it is
/// black whatever the ink. The browser's editor has the same order.
const COVER: usize = TOOLS.len() - 1;

/// The inks, the browser's red first.
pub const INKS: [(&str, [u8; 3]); 6] =
    [("Red", [0xe6, 0x14, 0x30]), ("Yellow", [0xff, 0xcc, 0x00]), ("Green", [0x30, 0xc0, 0x50]), ("Blue", [0x0a, 0x84, 0xff]), ("White", [0xff, 0xff, 0xff]), ("Black", [0, 0, 0])];

/// One mark, where it is on the picture in its own pixels.
#[derive(Debug, Clone)]
struct Stroke {
    tool: Tool,
    ink: usize,
    points: Vec<(f64, f64)>,
    words: String,
}

/// The picture read: its pixels, red, green, blue and alpha multiplied by
/// alpha, upright; and a copy no larger than `WORK` on a side, to show.
struct Loaded {
    width: usize,
    height: usize,
    full: Vec<u8>,
    work: (usize, usize, Vec<u8>),
}

/// What the pointer finds there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Spot {
    Tool(usize),
    Ink(usize),
    Undo,
    Redo,
    Cancel,
    Done,
    Picture,
    Beside,
}

/// Keys of the pictures shown, apart from the thumbnails' hashes.
static SHOWN: AtomicU64 = AtomicU64::new(0x6d61_726b_0000_0000);

pub struct Marking {
    pub name: String,
    /// The file of the field it takes the place of; none for a picture of
    /// the conversation, whose marked copy is added.
    replaces: Option<PathBuf>,
    coming: Option<mpsc::Receiver<Result<Loaded, String>>>,
    loaded: Option<Arc<Loaded>>,
    why: Option<String>,
    marks: Vec<Stroke>,
    undone: Vec<Stroke>,
    drawing: Option<Stroke>,
    typing: Option<Stroke>,
    /// How many bytes at the end of the words being typed an input method
    /// still composes: seen, and not typed yet.
    composed: usize,
    tool: Tool,
    ink: usize,
    /// The picture given to the renderer with the marks on it, and whether
    /// the marks changed since.
    shown: Option<u64>,
    stale: bool,
    hover: Option<Spot>,
    pressed: Option<Spot>,
    /// Esc was pressed once with marks made: once more leaves them.
    leaving: bool,
    keeping: Option<mpsc::Receiver<Result<PathBuf, String>>>,
    /// Its window's, another once the chat went there.
    pub(super) waker: desktop::window::Waker,
}

impl Drop for Marking {
    fn drop(&mut self) {
        if let Some(key) = self.shown {
            renderer::forget_pictures(&[key]);
        }
    }
}

/// Reads and draws the picture beside the window.
fn load(bytes: impl FnOnce() -> Option<Vec<u8>> + Send + 'static, waker: desktop::window::Waker) -> mpsc::Receiver<Result<Loaded, String>> {
    let (tell, told) = mpsc::channel();
    let _ = std::thread::Builder::new().name("marking".into()).spawn(move || {
        let loaded = (|| {
            let bytes = bytes().ok_or("The picture is no longer there.")?;
            let (width, height, pixels) = desktop::png::render(&bytes, LARGEST).map_err(|_| "This picture cannot be marked: it is too large, or not one Moonship reads.".to_owned())?;
            let (width, height, full) = super::pictures::upright(width, height, pixels, crate::chat::pictures::way(&bytes));
            let work = smaller(width, height, &full, WORK);
            Ok(Loaded { width, height, full, work })
        })();
        let _ = tell.send(loaded);
        waker.wake();
    });
    told
}

/// A copy no larger than `most` on a side, each pixel the average of those
/// it covers.
fn smaller(width: usize, height: usize, pixels: &[u8], most: usize) -> (usize, usize, Vec<u8>) {
    if width <= most && height <= most {
        return (width, height, pixels.to_vec());
    }
    let by = most as f64 / width.max(height) as f64;
    let (w, h) = (((width as f64 * by).round() as usize).max(1), ((height as f64 * by).round() as usize).max(1));
    let mut out = vec![0u8; w * h * 4];
    for ty in 0..h {
        let (y0, y1) = (ty * height / h, ((ty + 1) * height / h).max(ty * height / h + 1).min(height));
        for tx in 0..w {
            let (x0, x1) = (tx * width / w, ((tx + 1) * width / w).max(tx * width / w + 1).min(width));
            let mut sum = [0u32; 4];
            for y in y0..y1 {
                for px in pixels[(y * width + x0) * 4..(y * width + x1) * 4].as_chunks::<4>().0 {
                    for (total, &c) in sum.iter_mut().zip(px) {
                        *total += u32::from(c);
                    }
                }
            }
            let n = ((y1 - y0) * (x1 - x0)) as u32;
            for (c, total) in sum.iter().enumerate() {
                out[(ty * w + tx) * 4 + c] = (total / n) as u8;
            }
        }
    }
    (w, h, out)
}

/// The size of the marks on a picture so large, in its pixels, as the
/// browser's editor has it.
fn unit(width: usize, height: usize) -> f64 {
    (width.max(height) as f64 / 950.).max(1.)
}

/// How much of each pixel of a part of a picture a mark covers.
#[derive(Debug)]
struct Mask {
    x: i64,
    y: i64,
    width: usize,
    height: usize,
    cover: Vec<u8>,
}

impl Mask {
    /// Over the points, and `reach` pixels around them, within a picture
    /// so large.
    fn around(points: &[(f64, f64)], reach: f64, bound: (usize, usize)) -> Option<Mask> {
        let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
        for &(x, y) in points {
            (x0, y0, x1, y1) = (x0.min(x - reach), y0.min(y - reach), x1.max(x + reach), y1.max(y + reach));
        }
        let (x0, y0) = (x0.floor().max(0.) as i64, y0.floor().max(0.) as i64);
        let (x1, y1) = (x1.ceil().min(bound.0 as f64) as i64, y1.ceil().min(bound.1 as f64) as i64);
        (x1 > x0 && y1 > y0).then(|| {
            let (width, height) = ((x1 - x0) as usize, (y1 - y0) as usize);
            Mask { x: x0, y: y0, width, height, cover: vec![0; width * height] }
        })
    }

    fn put(&mut self, x: usize, y: usize, cover: f64) {
        let at = y * self.width + x;
        let c = (cover.clamp(0., 1.) * 255.).round() as u8;
        if self.cover[at] < c {
            self.cover[at] = c;
        }
    }

    /// The pixels within `x0..x1`, `y0..y1` of the picture that lie in it.
    fn span(&self, x0: f64, y0: f64, x1: f64, y1: f64) -> (std::ops::Range<usize>, std::ops::Range<usize>) {
        let clip = |lo: f64, hi: f64, at: i64, len: usize| {
            let lo = crate::between(lo.floor() as i64 - at, 0, len as i64) as usize;
            let hi = crate::between(hi.ceil() as i64 - at, 0, len as i64) as usize;
            lo..hi.max(lo)
        };
        (clip(x0, x1, self.x, self.width), clip(y0, y1, self.y, self.height))
    }

    /// A line `width` across with round ends.
    fn line(&mut self, a: (f64, f64), b: (f64, f64), width: f64) {
        let r = width / 2. + 1.;
        let (xs, ys) = self.span(a.0.min(b.0) - r, a.1.min(b.1) - r, a.0.max(b.0) + r, a.1.max(b.1) + r);
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let length = dx * dx + dy * dy;
        for y in ys {
            for x in xs.clone() {
                let (px, py) = ((self.x + x as i64) as f64 + 0.5, (self.y + y as i64) as f64 + 0.5);
                let t = if length > 0. { (((px - a.0) * dx + (py - a.1) * dy) / length).clamp(0., 1.) } else { 0. };
                let d = (px - a.0 - t * dx).hypot(py - a.1 - t * dy);
                self.put(x, y, width / 2. + 0.5 - d);
            }
        }
    }

    /// A disc.
    fn disc(&mut self, c: (f64, f64), radius: f64) {
        let (xs, ys) = self.span(c.0 - radius - 1., c.1 - radius - 1., c.0 + radius + 1., c.1 + radius + 1.);
        for y in ys {
            for x in xs.clone() {
                let (px, py) = ((self.x + x as i64) as f64 + 0.5, (self.y + y as i64) as f64 + 0.5);
                self.put(x, y, radius + 0.5 - (px - c.0).hypot(py - c.1));
            }
        }
    }

    /// A rectangle, its edges covering the part of a pixel they do.
    fn rect(&mut self, x0: f64, y0: f64, x1: f64, y1: f64) {
        let (xs, ys) = self.span(x0, y0, x1, y1);
        for y in ys {
            let py = (self.y + y as i64) as f64;
            let cy = (y1.min(py + 1.) - y0.max(py)).clamp(0., 1.);
            for x in xs.clone() {
                let px = (self.x + x as i64) as f64;
                self.put(x, y, cy * (x1.min(px + 1.) - x0.max(px)).clamp(0., 1.));
            }
        }
    }

    /// The same, grown by `reach` pixels each way: an edge around it.
    fn grown(&self, reach: usize) -> Mask {
        let (width, height) = (self.width + 2 * reach, self.height + 2 * reach);
        let mut out = Mask { x: self.x - reach as i64, y: self.y - reach as i64, width, height, cover: vec![0; width * height] };
        let r = reach as i64;
        let offsets: Vec<(i64, i64)> = (-r..=r).flat_map(|dy| (-r..=r).map(move |dx| (dx, dy))).filter(|(dx, dy)| dx * dx + dy * dy <= r * r + r).collect();
        for y in 0..self.height {
            for x in 0..self.width {
                let c = self.cover[y * self.width + x];
                if c == 0 {
                    continue;
                }
                for &(dx, dy) in &offsets {
                    let at = ((y as i64 + r + dy) as usize) * width + (x as i64 + r + dx) as usize;
                    if out.cover[at] < c {
                        out.cover[at] = c;
                    }
                }
            }
        }
        out
    }
}

/// Words drawn, bold, `size` pixels high, their middle left at `at`; and
/// how far they reach to the right.
fn words(text: &str, size: f64, at: (f64, f64), middle: bool) -> Option<(Mask, f64)> {
    let font = desktop::font::Font::system(WORDS, BOLD).ok()?;
    let line = font.line(text)?;
    let (advance, ascent, descent) = line.bounds();
    let k = size / WORDS;
    let (width, height) = ((advance * k).ceil() as usize + 2, ((ascent + descent) * k).ceil() as usize + 2);
    let drawn = line.draw(width, height, k, (1., descent * k + 1.), false);
    if drawn.width != width || drawn.height != height || drawn.data.len() != width * height {
        return None;
    }
    let left = if middle { at.0 - advance * k / 2. } else { at.0 } - 1.;
    let top = at.1 - height as f64 / 2.;
    Some((Mask { x: left.round() as i64, y: top.round() as i64, width, height, cover: drawn.data }, advance * k))
}

/// The ink of a mark's edge: white, but around white.
fn edge_of(ink: usize) -> [u8; 4] {
    if ink == 4 { [0, 0, 0, 0x99] } else { [0xff, 0xff, 0xff, 0xdb] }
}

fn ink(ink: usize) -> [u8; 4] {
    let [r, g, b] = INKS.get(ink).map_or(INKS[0].1, |i| i.1);
    [r, g, b, 0xff]
}

/// What each mark puts over the picture, in its order, on a copy `by`
/// times its size: a picture `size` pixels, its marks of `unit`.
fn layers<'a>(marks: impl Iterator<Item = &'a Stroke>, by: f64, unit: f64, size: (usize, usize)) -> Vec<(Mask, [u8; 4])> {
    let mut out = Vec::new();
    let u = unit * by;
    let mut pins = 0;
    for mark in marks {
        let points: Vec<(f64, f64)> = mark.points.iter().map(|&(x, y)| (x * by, y * by)).collect();
        let (Some(&a), Some(&b)) = (points.first(), points.last()) else { continue };
        match mark.tool {
            Tool::Cover => {
                // Over whole pixels of the picture, never less than a few.
                let (full_w, full_h) = (size.0 as f64 / by, size.1 as f64 / by);
                let least = (full_w.min(full_h) * 0.025).round().max(4.);
                let span = |s: f64, e: f64, limit: f64| {
                    let (lo, hi) = (s.min(e).floor(), s.max(e).ceil());
                    let length = least.min(limit).max(hi - lo);
                    let at = ((lo + hi - length) / 2.).floor().min(limit - length).max(0.);
                    (at, length)
                };
                let (x, w) = span(a.0 / by, b.0 / by, full_w);
                let (y, h) = span(a.1 / by, b.1 / by, full_h);
                let (x0, y0, x1, y1) = (x * by, y * by, (x + w) * by, (y + h) * by);
                if let Some(mut m) = Mask::around(&[(x0, y0), (x1, y1)], 1., size) {
                    m.rect(x0, y0, x1, y1);
                    out.push((m, [0, 0, 0, 0xff]));
                }
            }
            Tool::Pin => {
                pins += 1;
                if let Some(mut edge) = Mask::around(&[a], 14.5 * u, size) {
                    edge.disc(a, 13.5 * u);
                    out.push((edge, [0xff, 0xff, 0xff, 0xff]));
                }
                if let Some(mut face) = Mask::around(&[a], 13. * u, size) {
                    face.disc(a, 12. * u);
                    out.push((face, ink(mark.ink)));
                }
                if let Some((number, _)) = words(&pins.to_string(), NUMBER * u, a, true) {
                    out.push((number, if matches!(mark.ink, 1 | 4) { [0, 0, 0, 0xff] } else { [0xff, 0xff, 0xff, 0xff] }));
                }
            }
            Tool::Words => {
                if mark.words.is_empty() {
                    continue;
                }
                if let Some((drawn, _)) = words(&mark.words, WORDS * u, a, false) {
                    out.push((drawn.grown((1.5 * u).round().max(1.) as usize), edge_of(mark.ink)));
                    out.push((drawn, ink(mark.ink)));
                }
            }
            Tool::Box | Tool::Arrow | Tool::Pen => {
                let mut lines: Vec<((f64, f64), (f64, f64))> = Vec::new();
                match mark.tool {
                    Tool::Box => {
                        let (x0, y0, x1, y1) = (a.0.min(b.0), a.1.min(b.1), a.0.max(b.0), a.1.max(b.1));
                        lines.extend([((x0, y0), (x1, y0)), ((x1, y0), (x1, y1)), ((x1, y1), (x0, y1)), ((x0, y1), (x0, y0))]);
                    }
                    _ => {
                        lines.extend(points.windows(2).map(|w| (w[0], w[1])));
                        if points.len() == 1 {
                            lines.push((a, a));
                        }
                        if mark.tool == Tool::Arrow {
                            let angle = (b.1 - a.1).atan2(b.0 - a.0);
                            let length = ((b.1 - a.1).hypot(b.0 - a.0) * 0.45).min(16. * u);
                            for side in [-1., 1.] {
                                lines.push((b, (b.0 - length * (angle + side * 0.48).cos(), b.1 - length * (angle + side * 0.48).sin())));
                            }
                        }
                    }
                }
                let ends: Vec<(f64, f64)> = lines.iter().flat_map(|&(a, b)| [a, b]).collect();
                for (width, color) in [(5. * u, edge_of(mark.ink)), (3. * u, ink(mark.ink))] {
                    if let Some(mut m) = Mask::around(&ends, width / 2. + 1., size) {
                        for &(a, b) in &lines {
                            m.line(a, b, width);
                        }
                        out.push((m, color));
                    }
                }
            }
        }
    }
    out
}

/// Lays a mask's ink over pixels, red, green, blue and alpha multiplied
/// by alpha.
fn blend(pixels: &mut [u8], width: usize, height: usize, mask: &Mask, rgba: [u8; 4]) {
    let alpha = f64::from(rgba[3]) / 255.;
    for my in 0..mask.height {
        let y = mask.y + my as i64;
        if y < 0 || y >= height as i64 {
            continue;
        }
        for mx in 0..mask.width {
            let x = mask.x + mx as i64;
            let c = mask.cover[my * mask.width + mx];
            if x < 0 || x >= width as i64 || c == 0 {
                continue;
            }
            let a = alpha * f64::from(c) / 255.;
            let at = (y as usize * width + x as usize) * 4;
            for i in 0..3 {
                pixels[at + i] = (f64::from(rgba[i]) * a + f64::from(pixels[at + i]) * (1. - a)).round() as u8;
            }
            pixels[at + 3] = (255. * a + f64::from(pixels[at + 3]) * (1. - a)).round() as u8;
        }
    }
}

/// Pixels made opaque over white, blue, green, red and a byte unused, as
/// a PNG is written from.
fn opaque(pixels: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(pixels.len());
    for px in pixels.as_chunks::<4>().0 {
        let under = 255 - px[3];
        out.extend_from_slice(&[px[2].saturating_add(under), px[1].saturating_add(under), px[0].saturating_add(under), 0xff]);
    }
    out
}

/// A marked picture's name, from the one marked: once "marked", however
/// often.
pub fn marked_name(name: &str) -> String {
    let stem = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
    let stem = stem.strip_suffix(" marked").unwrap_or(stem);
    format!("{} marked.png", if stem.is_empty() { "Picture" } else { stem })
}

/// Where its parts are.
struct Places {
    title: Rect,
    cancel: Rect,
    done: Rect,
    tools: Vec<Rect>,
    inks: Vec<Rect>,
    undo: Rect,
    redo: Rect,
    picture: Rect,
}

fn places(frame: &Frame, size: (usize, usize)) -> Places {
    let (room, px) = (frame.room, |v: f64| (v * frame.scale).round() as i32);
    let button = |label: &str| px(text::wide(Style::Heading, label) + 24.);
    let done = Rect { x: room.x + room.width - px(12.) - button("Done"), y: room.y + px((BAR - 28.) / 2.), width: button("Done"), height: px(28.) };
    let cancel = Rect { x: done.x - px(8.) - button("Cancel"), width: button("Cancel"), ..done };
    let title = Rect { x: room.x + px(20.), width: (cancel.x - px(12.) - room.x - px(20.)).max(0), ..done };
    // The tools that draw, the inks, Cover, then Undo and Redo: in one row
    // where they go, all but the first under them where they do not.
    let tool = |label: &str| px(text::wide(Style::Message, label) + 22.);
    let tools_wide: i32 = TOOLS[..COVER].iter().map(|t| tool(t.1)).sum::<i32>() + px(4.);
    let inks_wide = px(INKS.len() as f64 * 26. - 2.);
    let cover_wide = tool(TOOLS[COVER].1) + px(4.);
    let undo_wide = tool("Undo") + px(4.) + tool("Redo");
    let (after, gap) = (inks_wide + cover_wide + undo_wide, px(20.));
    let narrow = room.width < px(NARROW) || tools_wide + after + 3 * gap > room.width - px(24.);
    let rows = if narrow { 2. } else { 1. };
    let foot = px(rows * (ROW + 10.) + 14.);
    let bottom = room.y + room.height - foot + px(7.);
    let (tools_x, inks_x, inks_y, gap) = if narrow {
        let gap = gap.min((room.width - px(16.) - after) / 2).max(px(6.));
        (room.x + (room.width - tools_wide) / 2, room.x + (room.width - after - 2 * gap) / 2, bottom + px(ROW + 10.), gap)
    } else {
        let x = room.x + (room.width - tools_wide - after - 3 * gap) / 2;
        (x, x + tools_wide + gap, bottom, gap)
    };
    let inks = (0..INKS.len()).map(|n| Rect { x: inks_x + px(n as f64 * 26.), y: inks_y + px((ROW - 24.) / 2.), width: px(24.), height: px(24.) }).collect();
    let cover_x = inks_x + inks_wide + gap;
    let mut tools = Vec::new();
    let mut x = tools_x + px(2.);
    for (n, t) in TOOLS.iter().enumerate() {
        let (x_of, y) = if n == COVER { (cover_x + px(2.), inks_y) } else { (x, bottom) };
        tools.push(Rect { x: x_of, y: y + px(2.), width: tool(t.1), height: px(ROW - 4.) });
        x += tool(t.1);
    }
    let undo = Rect { x: cover_x + cover_wide + gap, y: inks_y, width: tool("Undo"), height: px(ROW) };
    let redo = Rect { x: undo.x + undo.width + px(4.), width: tool("Redo"), ..undo };
    let side = px(if room.width < px(NARROW) { 12. } else { 24. });
    let canvas = Rect { x: room.x + side, y: room.y + px(BAR), width: (room.width - 2 * side).max(1), height: (room.height - px(BAR) - foot - px(4.)).max(1) };
    // As large as goes, and no larger than a point for each of its pixels.
    let (w, h) = (size.0.max(1) as f64, size.1.max(1) as f64);
    let by = (f64::from(canvas.width) / w).min(f64::from(canvas.height) / h).min(frame.scale);
    let (width, height) = ((w * by).round().max(1.) as i32, (h * by).round().max(1.) as i32);
    let picture = Rect { x: canvas.x + (canvas.width - width) / 2, y: canvas.y + (canvas.height - height) / 2, width, height };
    Places { title, cancel, done, tools, inks, undo, redo, picture }
}

impl Marking {
    fn new(name: String, replaces: Option<PathBuf>, coming: mpsc::Receiver<Result<Loaded, String>>, waker: desktop::window::Waker) -> Marking {
        Marking {
            name,
            replaces,
            coming: Some(coming),
            loaded: None,
            why: None,
            marks: Vec::new(),
            undone: Vec::new(),
            drawing: None,
            typing: None,
            composed: 0,
            tool: Tool::Box,
            ink: 0,
            shown: None,
            stale: true,
            hover: None,
            pressed: None,
            leaving: false,
            keeping: None,
            waker,
        }
    }

    fn size(&self) -> (usize, usize) {
        self.loaded.as_ref().map_or((1, 1), |l| (l.width, l.height))
    }

    /// Every mark, the one being made too.
    fn all(&self) -> impl Iterator<Item = &Stroke> {
        self.marks.iter().chain(&self.drawing).chain(&self.typing)
    }

    fn count(&self) -> usize {
        self.marks.len() + usize::from(self.drawing.is_some()) + usize::from(self.typing.is_some())
    }

    /// What the bar says.
    fn hint(&self) -> String {
        let tool = TOOLS.iter().find(|t| t.0 == self.tool).map_or("", |t| t.3);
        match () {
            () if let Some(why) = &self.why => why.clone(),
            () if self.keeping.is_some() => "Keeping the marked picture…".to_owned(),
            () if self.loaded.is_none() => "Reading the picture…".to_owned(),
            () if self.leaving => "Esc again leaves without the marks; ↩ keeps them.".to_owned(),
            () if self.typing.is_some() => "Type the words; ↩ ends them, Esc lets them go.".to_owned(),
            () if self.marks.len() >= MOST => format!("{MOST} marks: undo one to add more."),
            () => tool.to_owned(),
        }
    }

    fn end_words(&mut self) {
        self.compose("");
        if let Some(typing) = self.typing.take()
            && !typing.words.trim().is_empty()
        {
            self.marks.push(typing);
            self.undone.clear();
        }
        self.stale = true;
    }

    /// Adds to the words being typed, before what is still composed: one
    /// line, as long as a line of the picture goes.
    fn write(&mut self, text: &str) {
        let Some(typing) = &mut self.typing else { return };
        let line: String = text.lines().next().unwrap_or_default().chars().filter(|c| !c.is_control() && !matches!(c, '\u{f700}'..='\u{f8ff}')).collect();
        if typing.words.chars().count() + line.chars().count() <= 200 {
            typing.words.insert_str(typing.words.len() - self.composed, &line);
            self.stale = true;
        }
    }

    /// Shows what an input method composes at the end of the words being
    /// typed, in the place of what it composed before.
    fn compose(&mut self, text: &str) {
        let Some(typing) = &mut self.typing else { return };
        if self.composed + text.len() > 0 {
            typing.words.truncate(typing.words.len() - self.composed);
            typing.words.push_str(text);
            self.composed = text.len();
            self.stale = true;
        }
    }

    fn undo(&mut self) {
        self.composed = 0;
        if self.typing.take().is_some() {
        } else if let Some(mark) = self.marks.pop() {
            self.undone.push(mark);
        }
        self.stale = true;
    }

    fn redo(&mut self) {
        self.end_words();
        if let Some(mark) = self.undone.pop() {
            self.marks.push(mark);
        }
        self.stale = true;
    }

    fn choose(&mut self, tool: Tool) {
        self.end_words();
        self.tool = tool;
    }

    fn choose_ink(&mut self, n: usize) {
        self.ink = n.min(INKS.len() - 1);
        if let Some(typing) = &mut self.typing {
            typing.ink = self.ink;
            self.stale = true;
        }
    }

    /// The picture's pixel under a point of the window, within it.
    fn on_picture(&self, places: &Places, x: f64, y: f64) -> (f64, f64) {
        let (w, h) = self.size();
        let r = places.picture;
        let px = crate::between((x - f64::from(r.x)) * w as f64 / f64::from(r.width.max(1)), 0., w as f64);
        let py = crate::between((y - f64::from(r.y)) * h as f64 / f64::from(r.height.max(1)), 0., h as f64);
        (px, py)
    }

    fn spot(&self, places: &Places, x: f64, y: f64) -> Spot {
        let on = |r: &Rect| r.contains(x, y);
        if let Some(n) = places.tools.iter().position(on) {
            return Spot::Tool(n);
        }
        if let Some(n) = places.inks.iter().position(on) {
            return Spot::Ink(n);
        }
        match () {
            () if on(&places.undo) => Spot::Undo,
            () if on(&places.redo) => Spot::Redo,
            () if on(&places.cancel) => Spot::Cancel,
            () if on(&places.done) => Spot::Done,
            () if on(&places.picture) => Spot::Picture,
            () => Spot::Beside,
        }
    }

    /// The picture with its marks, given to the renderer anew where they
    /// changed: its key.
    fn show(&mut self) -> Option<u64> {
        let loaded = self.loaded.clone()?;
        if self.stale || self.shown.is_none() {
            let (ww, wh, base) = &loaded.work;
            let mut pixels = base.clone();
            let by = *ww as f64 / loaded.width.max(1) as f64;
            for (mask, rgba) in layers(self.all(), by, unit(loaded.width, loaded.height), (*ww, *wh)) {
                blend(&mut pixels, *ww, *wh, &mask, rgba);
            }
            let key = SHOWN.fetch_add(1, Ordering::Relaxed);
            renderer::give_picture(key, *ww, *wh, pixels);
            if let Some(old) = self.shown.replace(key) {
                renderer::forget_pictures(&[old]);
            }
            self.stale = false;
        }
        self.shown
    }

    /// Draws the marks on the whole picture and writes it, beside the
    /// window.
    fn keep(&mut self) {
        self.end_words();
        let Some(loaded) = self.loaded.clone() else { return };
        let (width, height) = (loaded.width, loaded.height);
        // The words are drawn here: fonts are the window's.
        let layers = layers(self.marks.iter(), 1., unit(width, height), (width, height));
        let (tell, told) = mpsc::channel();
        let waker = self.waker.clone();
        let _ = std::thread::Builder::new().name("marked".into()).spawn(move || {
            let kept = (|| {
                let mut pixels = loaded.full.clone();
                for (mask, rgba) in &layers {
                    blend(&mut pixels, width, height, mask, *rgba);
                }
                let path = super::chips::kept_path("marked", "png").ok_or("The marked picture could not be kept: there is no room for it.")?;
                desktop::png::write(&path, width, height, &opaque(&pixels)).map_err(|why| format!("The marked picture could not be kept: {why}."))?;
                Ok(path)
            })();
            let _ = tell.send(kept);
            waker.wake();
        });
        self.keeping = Some(told);
        self.why = None;
    }
}

impl Talk {
    /// Marks the picture of the field `n` up, in the chat's place.
    pub fn mark_up_file(&mut self, n: usize) {
        let Some(file) = self.composer.files.get(n).filter(|f| f.picture() && !f.there && !f.jpeg_comes()) else { return };
        let path = file.path.clone();
        let read = path.clone();
        let coming = load(move || std::fs::read(read).ok(), self.waker.clone());
        self.marking = Some(Box::new(Marking::new(file.name.clone(), Some(path), coming, self.waker.clone())));
    }

    /// Marks a copy of a picture of the conversation up, for the field.
    pub fn mark_up_bytes(&mut self, name: String, bytes: Arc<Vec<u8>>) {
        let coming = load(move || Some(bytes.to_vec()), self.waker.clone());
        self.marking = Some(Box::new(Marking::new(name, None, coming, self.waker.clone())));
    }

    /// Takes what came of the picture marked: whether to draw again.
    pub fn marking_poll(&mut self) -> bool {
        let Some(marking) = &mut self.marking else { return false };
        let mut changed = false;
        if let Some(coming) = &marking.coming
            && let Ok(loaded) = coming.try_recv()
        {
            marking.coming = None;
            match loaded {
                Ok(loaded) => marking.loaded = Some(Arc::new(loaded)),
                Err(why) => marking.why = Some(why),
            }
            marking.stale = true;
            changed = true;
        }
        let kept = marking.keeping.as_ref().and_then(|k| k.try_recv().ok());
        match kept {
            Some(Ok(path)) => {
                let (name, replaces) = (marked_name(&marking.name), marking.replaces.clone());
                self.marking = None;
                self.marked(&path, name, replaces);
                return true;
            }
            Some(Err(why)) => {
                marking.keeping = None;
                marking.why = Some(why);
                changed = true;
            }
            None => {}
        }
        changed
    }

    /// The marked picture in the field, where the one marked was.
    fn marked(&mut self, path: &std::path::Path, name: String, replaces: Option<PathBuf>) {
        let Some(mut file) = File::of(&path.to_string_lossy()) else {
            self.composer.warning = Some("The marked picture could not be read back.".to_owned());
            return;
        };
        file.name = name;
        file.kind = "image/png".into();
        let at = replaces.and_then(|was| self.composer.files.iter().position(|f| f.path == was && !f.there));
        let was = at.map(|at| self.composer.files.remove(at));
        // It stands where that stood in the words, too.
        file.mark = was.as_ref().and_then(|was| was.mark.clone());
        let before = self.composer.files.len();
        let goes = self.attach_file(file);
        match (at, was) {
            // Refused: the one marked stays.
            (Some(at), Some(was)) if !goes => self.composer.files.insert(at.min(before), was),
            (Some(at), _) => {
                if let Some(new) = self.composer.files.pop() {
                    self.composer.files.insert(at.min(self.composer.files.len()), new);
                }
            }
            (None, _) if goes => self.composer.place_file(),
            _ => {}
        }
        self.composer.keep();
        self.say_draft(false);
    }

    /// What the person does while a picture is marked: whether it was for
    /// it.
    pub fn mark_input(&mut self, view: View, frame: &Frame, event: &Event) -> bool {
        let Some(marking) = self.marking.as_deref_mut() else { return false };
        let places = places(frame, marking.size());
        let busy = marking.keeping.is_some() || marking.loaded.is_none();
        let mut close = false;
        match &*text_keys::made(event) {
            Event::Mouse(m) => {
                let spot = marking.spot(&places, m.x, m.y);
                match m.kind {
                    MouseKind::Moved => {
                        desktop::window::set_pointer(match spot {
                            Spot::Picture if marking.tool == Tool::Words => Pointer::Text,
                            Spot::Picture | Spot::Beside => Pointer::Arrow,
                            _ => Pointer::Link,
                        });
                        if marking.hover == Some(spot) {
                            return true;
                        }
                        marking.hover = Some(spot);
                    }
                    MouseKind::Down if m.button == 0 => {
                        marking.pressed = Some(spot);
                        marking.leaving = false;
                        if spot == Spot::Beside {
                            marking.end_words();
                        }
                        if spot == Spot::Picture && !busy {
                            marking.end_words();
                            if marking.marks.len() < MOST {
                                let at = marking.on_picture(&places, m.x, m.y);
                                let stroke = Stroke { tool: marking.tool, ink: marking.ink, points: vec![at], words: String::new() };
                                match marking.tool {
                                    Tool::Words => marking.typing = Some(stroke),
                                    Tool::Pin => {
                                        marking.marks.push(stroke);
                                        marking.undone.clear();
                                    }
                                    _ => marking.drawing = Some(stroke),
                                }
                                marking.stale = true;
                            }
                        }
                    }
                    MouseKind::Dragged => {
                        let at = marking.on_picture(&places, m.x, m.y);
                        let Some(drawing) = &mut marking.drawing else { return true };
                        if drawing.tool == Tool::Pen {
                            // A point for each pixel of the screen it moved.
                            let step = marking.loaded.as_ref().map_or(1., |l| l.width as f64 / f64::from(places.picture.width.max(1)));
                            if drawing.points.last().is_none_or(|last| (last.0 - at.0).hypot(last.1 - at.1) >= 2. * step) {
                                drawing.points.push(at);
                            }
                        } else {
                            drawing.points.truncate(1);
                            drawing.points.push(at);
                        }
                        marking.stale = true;
                    }
                    MouseKind::Up if m.button == 0 => {
                        let pressed = marking.pressed.take();
                        if let Some(mut drawing) = marking.drawing.take() {
                            let (Some(&a), Some(&b)) = (drawing.points.first(), drawing.points.last()) else { return true };
                            // A tap is a pin, as in the browser's editor.
                            let screen = f64::from(places.picture.width.max(1)) / marking.size().0.max(1) as f64;
                            if matches!(drawing.tool, Tool::Box | Tool::Arrow) && (a.0 - b.0).hypot(a.1 - b.1) * screen < 3. * frame.scale {
                                drawing.tool = Tool::Pin;
                                drawing.points.truncate(1);
                            }
                            marking.marks.push(drawing);
                            marking.undone.clear();
                            marking.stale = true;
                        } else if pressed == Some(spot) {
                            match spot {
                                Spot::Tool(n) => marking.choose(TOOLS[n.min(TOOLS.len() - 1)].0),
                                Spot::Ink(n) => marking.choose_ink(n),
                                Spot::Undo => marking.undo(),
                                Spot::Redo => marking.redo(),
                                Spot::Cancel => close = true,
                                Spot::Done if !busy => {
                                    if marking.count() == 0 {
                                        close = true;
                                    } else {
                                        marking.keep();
                                    }
                                }
                                Spot::Done | Spot::Picture | Spot::Beside => {}
                            }
                        }
                    }
                    _ => return true,
                }
            }
            Event::Key(k) if k.kind == Some(KeyKind::Down) && !k.composing => {
                let primary = k.modifiers & modifiers::COMMAND != 0 || cfg!(target_os = "linux") && k.modifiers & modifiers::CONTROL != 0;
                let shift = k.modifiers & modifiers::SHIFT != 0;
                let base = k.base.to_ascii_lowercase();
                let leaving = std::mem::take(&mut marking.leaving);
                marking.compose("");
                if let Some(typing) = &mut marking.typing {
                    match k.code {
                        ESCAPE => {
                            marking.typing = None;
                            marking.stale = true;
                        }
                        RETURN | ENTER => marking.end_words(),
                        DELETE => {
                            let left = typing.words.len() - vt::graphemes(&typing.words).last().map_or(0, str::len);
                            typing.words.truncate(left);
                            marking.stale = true;
                        }
                        _ if primary && base == "z" => marking.undo(),
                        // What a key types comes with it.
                        _ if !primary && k.modifiers & modifiers::CONTROL == 0 => marking.write(&k.text),
                        _ => return true,
                    }
                } else {
                    match k.code {
                        ESCAPE if busy || marking.marks.is_empty() || leaving => close = true,
                        ESCAPE => marking.leaving = true,
                        RETURN | ENTER if !busy => {
                            if marking.marks.is_empty() {
                                close = true;
                            } else {
                                marking.keep();
                            }
                        }
                        // ⇧⌘Z: ⌘Y is Resume a Conversation's, in the File
                        // menu.
                        _ if primary && base == "z" && shift => marking.redo(),
                        _ if primary && base == "z" => marking.undo(),
                        _ if primary || k.modifiers & (modifiers::CONTROL | modifiers::OPTION) != 0 => return true,
                        _ => {
                            if let Some(tool) = TOOLS.iter().find(|t| t.2 == base) {
                                marking.choose(tool.0);
                            } else if let Some(n) = base.parse::<usize>().ok().filter(|n| (1..=INKS.len()).contains(n)) {
                                marking.choose_ink(n - 1);
                            } else {
                                return true;
                            }
                        }
                    }
                }
            }
            Event::Text(text) | Event::Paste(text) => marking.write(text),
            Event::Marked { text, .. } => marking.compose(text),
            Event::Key(_) | Event::Scroll(_) | Event::Copy => return true,
            _ => return false,
        }
        if close {
            self.marking = None;
        }
        view.request_frame();
        true
    }

    /// Draws the picture being marked. Gives back where words are written on
    /// it, for the input method.
    pub fn paint_marking(&mut self, frame: &Frame, p: &mut Paint<'_, '_>, t: &Theme) -> Option<Rect> {
        let marking = self.marking.as_deref_mut()?;
        let mut caret = None;
        let (c, places) = (&t.chrome, places(frame, marking.size()));
        let px = |v: f64| (v * frame.scale).round() as i32;
        let r = places.picture;
        match marking.show() {
            Some(key) => {
                super::feed::edge(p, r, c.label);
                p.marks.push(Mark::Picture { key, x: r.x, y: r.y, width: r.width as u16, height: r.height as u16 });
                // The caret, after the words being written.
                if let Some(typing) = &marking.typing
                    && let Some(&at) = typing.points.first()
                {
                    let (w, _) = marking.size();
                    let by = f64::from(r.width) / w.max(1) as f64;
                    let u = unit(marking.size().0, marking.size().1) * by;
                    let reach = if typing.words.is_empty() { 0. } else { words(&typing.words, WORDS * u, (0., 0.), false).map_or(0., |(_, wide)| wide) };
                    let high = (WORDS * u * 1.25).round().max(px(12.).into()) as i32;
                    let x = r.x + (at.0 * by + reach).round() as i32 + px(1.);
                    let y = r.y + (at.1 * by).round() as i32 - high / 2;
                    let [cr, cg, cb] = INKS.get(typing.ink).map_or(INKS[0].1, |i| i.1);
                    let at = Rect { x, y, width: px(2.).max(1), height: high.max(1) };
                    p.marks.push(Mark::Rect { x, y, width: at.width as u16, height: at.height as u16, radius: 0, color: [cr, cg, cb, 0xff] });
                    caret = Some(at);
                }
            }
            None => {
                p.fill(r, super::feed::THUMB_RADIUS, tint(c.label, 0x0f));
                let line = Rect { x: frame.room.x, width: frame.room.width, y: r.y + r.height / 2 - px(12.), height: px(24.) };
                p.text(line, &marking.hint(), Style::Entry, Align::Center, c.secondary);
            }
        }
        let hover = marking.hover;
        let lit = |spot: Spot, at: u8| tint(c.label, if hover == Some(spot) { at.saturating_add(0x10) } else { at });
        // The bar: the picture's name and what to do, Cancel and Done;
        // where there is no room for both, the name, or what went wrong.
        let warned = marking.why.is_some() || marking.leaving;
        let warning = if warned { t.status_label("error") } else { c.secondary };
        if places.title.width < px(380.) {
            if warned {
                p.text(places.title, &marking.hint(), Style::Entry, Align::Start, warning);
            } else {
                p.text(places.title, &marking.name, Style::Heading, Align::Start, c.label);
            }
        } else {
            let name_wide = px(text::wide(Style::Heading, &marking.name)) + 2;
            let name = name_wide.min(places.title.width / 3);
            p.text(Rect { width: name, ..places.title }, &marking.name, Style::Heading, Align::Start, c.label);
            let hint = Rect { x: places.title.x + name + px(12.), width: (places.title.width - name - px(12.)).max(0), ..places.title };
            p.text(hint, &marking.hint(), Style::Entry, Align::Start, warning);
        }
        p.fill(places.cancel, 8., lit(Spot::Cancel, 0x0c));
        p.text(places.cancel, "Cancel", Style::Heading, Align::Center, c.label);
        let busy = marking.keeping.is_some() || marking.loaded.is_none();
        let accent = t.blue();
        p.fill(places.done, 8., if busy { tint(c.label, 0x0c) } else { tint(accent, if hover == Some(Spot::Done) { 0xe6 } else { 0xff }) });
        p.text(places.done, "Done", Style::Heading, Align::Center, if busy { c.tertiary } else { [0xff, 0xff, 0xff] });
        // The tools that draw, as one control; the inks; Cover; Undo and
        // Redo.
        for of in [&places.tools[..COVER], &places.tools[COVER..]] {
            let (first, last) = (of[0], of[of.len() - 1]);
            let group = Rect { x: first.x - px(2.), y: first.y - px(2.), width: last.x + last.width - first.x + px(4.), height: first.height + px(4.) };
            look::segment_ground(p, group, t);
        }
        for (n, (&r, tool)) in places.tools.iter().zip(TOOLS).enumerate() {
            if tool.0 == marking.tool {
                look::segment_chosen(p, r, t);
            } else if hover == Some(Spot::Tool(n)) {
                p.fill(r, 6., tint(c.label, 0x10));
            }
            p.text(r, tool.1, Style::Message, Align::Center, c.label);
        }
        for (n, (&r, (_, rgb))) in places.inks.iter().zip(INKS).enumerate() {
            if n == marking.ink {
                p.fill(r, 12., tint(c.label, 0xcc));
                let inner = p.inset(r, 2., 2.);
                p.fill(inner, 10., tint(t.background, 0xff));
            } else if hover == Some(Spot::Ink(n)) {
                p.fill(r, 12., tint(c.label, 0x30));
            }
            let dot = p.inset(r, 4., 4.);
            p.fill(Rect { x: dot.x - px(0.5), y: dot.y - px(0.5), width: dot.width + px(1.), height: dot.height + px(1.) }, 8.5, tint(c.label, 0x40));
            p.fill(dot, 8., tint(rgb, 0xff));
        }
        let (can_undo, can_redo) = (marking.count() > 0, !marking.undone.is_empty());
        for (r, spot, label, can) in [(places.undo, Spot::Undo, "Undo", can_undo), (places.redo, Spot::Redo, "Redo", can_redo)] {
            p.fill(r, 8., if can { lit(spot, 0x0c) } else { tint(c.label, 0x06) });
            p.text(r, label, Style::Message, Align::Center, if can { c.label } else { c.tertiary });
        }
        caret
    }

    /// The picture being marked, in words, for the control channel.
    pub fn describe_marking(&self, frame: &Frame, out: &mut String) {
        let Some(marking) = self.marking.as_deref() else { return };
        let places = places(frame, marking.size());
        let r = places.picture;
        let tool = TOOLS.iter().find(|t| t.0 == marking.tool).map_or("", |t| t.1);
        let (w, h) = marking.size();
        let _ = write!(out, "write-markup {} {} {} {} {} {w} × {h} marks {} tool {tool} ink {}", r.x, r.y, r.width, r.height, marking.name, marking.marks.len(), INKS.get(marking.ink).map_or("", |i| i.0));
        if let Some(typing) = &marking.typing {
            let _ = write!(out, " typing {:?}", typing.words);
        }
        let _ = writeln!(out, " says {:?}", marking.hint());
        let mut line = |name: &str, r: Rect, chosen: bool| {
            let _ = writeln!(out, "write-markup-{name} {} {} {} {}{}", r.x, r.y, r.width, r.height, if chosen { " chosen" } else { "" });
        };
        for (n, (r, tool)) in places.tools.iter().zip(TOOLS).enumerate() {
            if n == COVER {
                for (n, (r, ink)) in places.inks.iter().zip(INKS).enumerate() {
                    line(&format!("ink-{}", ink.0.to_ascii_lowercase()), *r, n == marking.ink);
                }
            }
            line(&tool.1.to_ascii_lowercase(), *r, tool.0 == marking.tool);
        }
        line("undo", places.undo, false);
        line("redo", places.redo, false);
        line("cancel", places.cancel, false);
        line("done", places.done, false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stroke(tool: Tool, points: &[(f64, f64)]) -> Stroke {
        Stroke { tool, ink: 0, points: points.to_vec(), words: String::new() }
    }

    fn drawn(marks: &[Stroke], size: (usize, usize)) -> Vec<u8> {
        let mut pixels = [0xff_u8; 4].repeat(size.0 * size.1);
        for (mask, rgba) in layers(marks.iter(), 1., unit(size.0, size.1), size) {
            blend(&mut pixels, size.0, size.1, &mask, rgba);
        }
        pixels
    }

    fn at(pixels: &[u8], width: usize, x: usize, y: usize) -> [u8; 4] {
        let i = (y * width + x) * 4;
        [pixels[i], pixels[i + 1], pixels[i + 2], pixels[i + 3]]
    }

    #[test]
    fn a_box_an_arrow_and_a_cover_are_drawn_where_they_were_dragged_and_nowhere_else() {
        let size = (200, 100);
        let pixels = drawn(&[stroke(Tool::Box, &[(20., 20.), (80., 60.)]), stroke(Tool::Cover, &[(120., 10.), (150., 30.)]), stroke(Tool::Arrow, &[(100., 90.), (180., 90.)])], size);
        // The box's edge in red, white around it, its inside untouched.
        assert_eq!(at(&pixels, size.0, 50, 20), [0xe6, 0x14, 0x30, 0xff]);
        assert_eq!(at(&pixels, size.0, 50, 40), [0xff; 4]);
        assert_eq!(at(&pixels, size.0, 20, 40), [0xe6, 0x14, 0x30, 0xff]);
        // The cover black over whole pixels.
        assert_eq!(at(&pixels, size.0, 120, 10), [0, 0, 0, 0xff]);
        assert_eq!(at(&pixels, size.0, 149, 29), [0, 0, 0, 0xff]);
        assert_eq!(at(&pixels, size.0, 150, 30), [0xff; 4]);
        assert_eq!(at(&pixels, size.0, 119, 20), [0xff; 4]);
        // The arrow, and its head reaching back from its end.
        assert_eq!(at(&pixels, size.0, 140, 90), [0xe6, 0x14, 0x30, 0xff]);
        assert!(at(&pixels, size.0, 172, 85)[1] < 0x80, "{:?}", at(&pixels, size.0, 172, 85));
        assert_eq!(at(&pixels, size.0, 100, 70), [0xff; 4]);
    }

    #[test]
    fn a_cover_dragged_thin_still_hides_a_few_pixels_and_stays_on_the_picture() {
        let size = (400, 300);
        let pixels = drawn(&[stroke(Tool::Cover, &[(398., 150.), (399., 150.)])], size);
        // At least 2.5 % of the shorter side, here 8 pixels, at its edge.
        let black: Vec<usize> = (380..400).filter(|&x| at(&pixels, size.0, x, 150) == [0, 0, 0, 0xff]).collect();
        assert_eq!(black, (392..400).collect::<Vec<_>>());
    }

    /// The browser's editor has Box, Arrow, Pen, Pin and Cover: what the
    /// chat alone has stands between Pin and Cover, in one row or in two.
    #[test]
    fn the_words_and_the_inks_stand_before_cover_and_nothing_stands_on_another() {
        for scale in [1., 2.] {
            let px = |v: f64| (v * scale).round() as i32;
            for width in [366., 420., 639., 640., 680., 900., 1400.] {
                let room = Rect { x: px(20.), y: px(40.), width: px(width), height: px(600.) };
                let none = Rect::default();
                let places = places(&Frame { area: room, room, feed: room, column: room, dock: none, scale, window: scale, head: none, strip: none, line: false, kept: None }, (300, 200));
                let order: Vec<Rect> = places.tools[..COVER].iter().chain(&places.inks).chain([&places.tools[COVER], &places.undo, &places.redo]).copied().collect();
                for pair in order.windows(2) {
                    let (a, b) = (pair[0], pair[1]);
                    let under = b.y - a.y > px(20.);
                    assert!(if under { a.y + a.height <= b.y } else { a.x + a.width <= b.x }, "{width} at {scale}: {order:?}");
                }
                let within = |r: &Rect| r.x >= room.x + px(8.) && r.x + r.width <= room.x + room.width - px(8.) && r.y + r.height <= room.y + room.height;
                assert!(order.iter().all(within), "{width} at {scale}: {order:?}");
                assert!(places.picture.y + places.picture.height <= order[0].y, "{width} at {scale}: {:?}", places.picture);
            }
        }
        assert_eq!(TOOLS.map(|t| t.1), ["Box", "Arrow", "Pen", "Pin", "Words", "Cover"]);
    }

    #[test]
    fn a_marked_picture_is_called_after_the_one_marked_once() {
        assert_eq!(marked_name("Screenshot 2026-12-19.png"), "Screenshot 2026-12-19 marked.png");
        assert_eq!(marked_name("Screenshot 2026-12-19 marked.png"), "Screenshot 2026-12-19 marked.png");
        assert_eq!(marked_name("photo.jpeg"), "photo marked.png");
        assert_eq!(marked_name(".png"), "Picture marked.png");
    }

    #[test]
    fn a_copy_to_show_is_no_larger_than_asked_and_keeps_its_shape() {
        let pixels = [0x80_u8; 4].repeat(3000 * 1000);
        let (w, h, small) = smaller(3000, 1000, &pixels, 2048);
        assert_eq!((w, h), (2048, 683));
        assert_eq!(small.len(), w * h * 4);
        assert!(small.iter().all(|&c| c == 0x80));
        let opaque = opaque(&[0, 0, 0, 0, 0x10, 0x20, 0x30, 0xff]);
        assert_eq!(opaque, [0xff, 0xff, 0xff, 0xff, 0x30, 0x20, 0x10, 0xff]);
    }
}
