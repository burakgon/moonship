//! Draws screens with Metal: every cell's background in one pass, then
//! every glyph, line and cursor as a quad over it, with nothing between a
//! cell's color and the pixel's. The images programs put go under the
//! text if their z is below 0, over it otherwise.

use std::collections::HashMap;
use std::sync::mpsc;

use desktop::graphics::{Buffer, Device, Frame, Pipeline, PixelFormat, Target, Texture, bytes_of};
use vt::{Attrs, CursorShape, Underline};

use super::glyphs::{Atlas, Glyph, Glyphs, Style};
use super::icons::Icon;
use super::theme::{Rgb, Rgba, Theme};

#[cfg(target_os = "macos")]
const SHADERS: &str = include_str!("shaders.metal");
#[cfg(target_os = "linux")]
const SHADERS: &str = "";

/// How many frames may be drawn at once: the CPU fills one while the GPU
/// draws another and the display shows a third.
const IN_FLIGHT: usize = 3;

/// The same selection for a drag and for copy mode. The ends can lie
/// outside the rows shown. Only the intersection is drawn.
#[derive(Debug, Clone, Copy)]
pub struct Selection {
    /// The number of the first row shown.
    pub top: u64,
    /// The end the selection started at, as (row, column).
    pub a: (u64, usize),
    /// The end it reaches now, included.
    pub b: (u64, usize),
    /// Which cells between the ends are selected.
    pub shape: vt::Shape,
}

impl Selection {
    fn columns(self, row: usize, cells: &[vt::Cell]) -> Option<std::ops::RangeInclusive<usize>> {
        let row = self.top + row as u64;
        if !(self.a.0.min(self.b.0)..=self.a.0.max(self.b.0)).contains(&row) {
            return None;
        }
        let (start, end) = self.shape.columns(self.a, self.b, row, cells.len());
        let start = start.saturating_sub(usize::from(cells.get(start).is_some_and(|c| c.width() == 0)));
        let end = end + usize::from(cells.get(end).is_some_and(|c| c.width() == 2));
        Some(start..=end)
    }
}

/// A screen to draw, with its top-left corner at a pixel of the target.
#[derive(Debug, Clone, Copy)]
pub struct View<'a> {
    /// The Terminal it shows, whose images it knows by their serials; and
    /// over which of the connections to the Core the screen came, as a Core
    /// rebuilt after a crash numbers images anew.
    pub id: u32,
    pub connection: u64,
    pub screen: &'a vt::Screen,
    /// The screen whose images it shows, and the row of it at the view's
    /// top: the screen itself and 0, or, the history shown scrolled back,
    /// the screen that kept them and a row above its top.
    pub pictures: (&'a vt::Screen, i64),
    pub x: usize,
    pub y: usize,
    /// Whether to draw its cursor.
    pub cursor: bool,
    /// The cell copy mode marks in place of the program's cursor, if shown.
    pub copy_cursor: Option<vt::Cursor>,
    /// Text an input method is composing, drawn over the cells from the
    /// cursor on, underlined, and where its own cursor is, in chars.
    pub composing: (&'a str, usize),
    /// The first and last selected cells, as (row, column).
    pub selection: Option<Selection>,
    /// The link under the pointer with ⌘ held: its cells are underlined.
    pub link: Option<super::pane::Marked>,
    /// The first and last cells of what the find bar found, as (row,
    /// column).
    pub found: Option<((usize, usize), (usize, usize))>,
}

/// Where a label lies in its room: at its start, in its middle or at its
/// end.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Align {
    Start,
    Center,
    End,
}

/// What the App draws around its Terminals, in pixels of the target, in
/// order, before them.
#[derive(Debug, Clone)]
pub enum Mark<'a> {
    /// A rectangle, its corners rounded `radius` pixels.
    Rect { x: i32, y: i32, width: u16, height: u16, radius: u16, color: Rgba },
    /// A rectangle's shadow: its edge fades over `soft` pixels each way.
    Shadow { x: i32, y: i32, width: u16, height: u16, radius: u16, soft: u16, color: Rgba },
    /// Text in one of the App's styles, cut off with an ellipsis to fit
    /// `width` pixels from `x`, or centered in them; its baseline at `y`.
    Label { text: std::borrow::Cow<'a, str>, style: Style, x: i32, y: i32, width: u16, align: Align, color: Rgb },
    /// One of the App's icons, its box's top left at a pixel, in a color.
    Icon { icon: Icon, x: i32, y: i32, color: Rgba },
}

/// A screen's place in the target: the shaders' `Grid`, as words.
#[derive(Debug, Clone, Copy)]
struct GridUniforms {
    origin: [f32; 2],
    cell: [f32; 2],
    cols: u32,
    rows: u32,
}

impl GridUniforms {
    fn words(&self) -> [u32; 6] {
        [self.origin[0].to_bits(), self.origin[1].to_bits(), self.cell[0].to_bits(), self.cell[1].to_bits(), self.cols, self.rows]
    }
}

/// A glyph or a rectangle at a pixel: the shaders' `Quad`.
#[derive(Debug, Clone, Copy)]
struct Quad {
    position: [i32; 2],
    size: [u16; 2],
    atlas: [u16; 2],
    color: u32,
    kind: u32,
}

impl Quad {
    /// Its six words, laid out as the shaders' `Quad`: two ints, two
    /// pairs of shorts, two uints.
    fn push(&self, words: &mut Vec<u32>) {
        let pair = |[a, b]: [u16; 2]| u32::from(a) | u32::from(b) << 16;
        words.extend([self.position[0] as u32, self.position[1] as u32, pair(self.size), pair(self.atlas), self.color, self.kind]);
    }
}

const COVERAGE: u32 = 0;
const COLOR: u32 = 1;
const SOLID: u32 = 2;
const ROUNDED: u32 = 3;

/// A part of an image over a rectangle of the target: the shaders'
/// `Picture`, in pixels.
#[derive(Debug, Clone, Copy)]
struct Picture {
    dest: [f32; 4],
    source: [f32; 4],
}

/// An image as a view knows it: by its Terminal, the connection its
/// screen came over, and its serial.
type Key = (u32, u64, u64);

/// Pictures drawn one after another from one image's texture: those of a
/// view's layer, from `first` on in the frame's pictures.
#[derive(Debug, Clone, Copy)]
struct Run {
    image: Key,
    first: usize,
    count: usize,
}

/// An image as the GPU holds it, made from its pixels once: none if they
/// could not be read; and the frame that last drew it.
#[derive(Debug)]
struct Kept {
    texture: Option<Texture>,
    drawn: u64,
}

/// The most bytes of images not in a frame the GPU keeps, so that a
/// Terminal shown again draws without reading its images anew.
const KEPT_UNSHOWN: usize = 128 << 20;

/// An image's pixels as a texture holds them, read, or why not.
type Pixels = Result<(usize, usize, Vec<u8>), String>;

/// Reads PNGs on a thread of its own, as a large one takes tens of
/// milliseconds: the window draws on meanwhile, without it until it is
/// read.
#[derive(Debug)]
struct Reader {
    ask: mpsc::Sender<(Key, Vec<u8>)>,
    read: mpsc::Receiver<(Key, Pixels)>,
}

#[derive(Debug)]
struct Slot {
    colors: Buffer,
    quads: Buffer,
    pictures: Buffer,
    frame: Option<Frame>,
}

#[derive(Debug)]
pub struct Renderer {
    device: Device,
    backgrounds: Pipeline,
    ink: Pipeline,
    images: Pipeline,
    mono: Texture,
    color: Texture,
    slots: Vec<Slot>,
    next: usize,
    /// The times the atlases had been emptied when the textures were made.
    emptied: u64,
    /// Bytes of the atlases sent to their textures.
    uploaded: u64,
    /// The images of the Terminals drawn.
    kept: HashMap<Key, Kept>,
    frames: u64,
    /// Where PNGs are read, if not on this thread.
    reader: Option<Reader>,
}

impl Renderer {
    pub fn new() -> Result<Renderer, String> {
        let device = Device::new()?;
        let library = device.library(SHADERS)?;
        let backgrounds = device.pipeline(&library, "whole", "backgrounds", PixelFormat::Bgra8, false)?;
        let ink = device.pipeline(&library, "place", "ink", PixelFormat::Bgra8, true)?;
        let images = device.pipeline(&library, "picture", "image", PixelFormat::Bgra8, true)?;
        let (mono, color) = (device.texture(PixelFormat::R8, 1, 1, false)?, device.texture(PixelFormat::Bgra8, 1, 1, false)?);
        let mut slots = Vec::new();
        for _ in 0..IN_FLIGHT {
            slots.push(Slot { colors: device.buffer(64 << 10)?, quads: device.buffer(256 << 10)?, pictures: device.buffer(4 << 10)?, frame: None });
        }
        Ok(Renderer { device, backgrounds, ink, images, mono, color, slots, next: 0, emptied: 0, uploaded: 0, kept: HashMap::new(), frames: 0, reader: None })
    }

    /// Bytes of the atlases sent to the GPU so far.
    pub fn uploaded(&self) -> u64 {
        self.uploaded
    }

    /// From now on reads PNGs on a thread of its own, calling `wake` as
    /// each is read, for the window to take it in.
    pub fn read_aside(&mut self, wake: impl Fn() + Send + 'static) {
        let (ask, asked) = mpsc::channel::<(Key, Vec<u8>)>();
        let (answer, read) = mpsc::channel();
        std::thread::spawn(move || {
            for (key, png) in asked {
                if answer.send((key, desktop::png::render(&png, vt::IMAGE_BYTES / 4))).is_err() {
                    return;
                }
                wake();
            }
        });
        self.reader = Some(Reader { ask, read });
    }

    pub fn reads_aside(&self) -> bool {
        self.reader.is_some()
    }

    /// Takes in the PNGs read meanwhile, as textures to draw; whether there
    /// were any.
    pub fn take_read(&mut self) -> bool {
        let Some(reader) = &self.reader else { return false };
        let mut any = false;
        while let Ok((key, pixels)) = reader.read.try_recv() {
            if let Some(kept) = self.kept.get_mut(&key) {
                kept.texture = picture_texture(&self.device, pixels);
                any = true;
            }
        }
        any
    }

    pub fn device(&self) -> &Device {
        &self.device
    }

    /// The last view, when a Helper, floats over the others. Its card
    /// covers their text and images, then its grid covers its card. Clip
    /// it to its room even while the Core answers a resize.
    /// Records a frame that draws `marks`, then `views`, then `over` them,
    /// into `target`, `size` pixels, cleared to `clear`. Commit it to draw
    /// it. Marks never cover a view's cells: the cells' backgrounds are
    /// drawn over them.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(&mut self, target: Target<'_>, size: (usize, usize), clear: Rgb, theme: &Theme, glyphs: &mut Glyphs, marks: &[Mark<'_>], views: &[View<'_>], popup: Option<(&[Mark<'_>], (usize, usize))>, over: &[Mark<'_>]) -> Result<&Frame, String> {
        let mut colors: Vec<u32> = Vec::new();
        let mut grids = Vec::new();
        let mut quads: Vec<Quad> = Vec::new();
        // How many quads are drawn before the views' text, and before the
        // marks over the views.
        let (mut under_views, mut under_over) = (0, 0);
        let ordinary = views.len() - usize::from(popup.is_some());
        let mut card = 0..0;
        glyphs.begin_frame();
        let emptied = glyphs.emptied;
        for pass in 0..2 {
            if pass == 1 {
                if glyphs.emptied == emptied {
                    break;
                }
                // The atlases filled up and were emptied: lay out again,
                // drawing into them only what this frame shows.
                (colors, grids, quads) = (Vec::new(), Vec::new(), Vec::new());
            }
            for mark in marks {
                draw_mark(mark, glyphs, &mut quads);
            }
            under_views = quads.len();
            for (i, view) in views.iter().enumerate() {
                if i == ordinary && let Some((marks, _)) = popup {
                    let start = quads.len();
                    for mark in marks {
                        draw_mark(mark, glyphs, &mut quads);
                    }
                    card = start..quads.len();
                }
                grids.push((colors.len(), view_grid(view, glyphs)));
                layout(view, theme, glyphs, &mut colors, &mut quads);
            }
            under_over = quads.len();
            for mark in over {
                draw_mark(mark, glyphs, &mut quads);
            }
        }
        // The images each view shows, in two layers, under the text and
        // over it, each in the order drawn.
        self.frames += 1;
        let mut pictures: Vec<Picture> = Vec::new();
        let mut layers: Vec<[Vec<Run>; 2]> = Vec::new();
        for view in views {
            layers.push(self.pictures(view, glyphs.cell, &mut pictures));
        }
        self.forget_unshown();
        // Emptied atlases put new glyphs where earlier frames, perhaps not
        // yet drawn, find others: they go to new textures, and those frames
        // keep the old.
        let fresh = std::mem::replace(&mut self.emptied, glyphs.emptied) != glyphs.emptied;
        self.uploaded += upload(&self.device, &mut self.mono, &mut glyphs.mono, PixelFormat::R8, fresh)?;
        self.uploaded += upload(&self.device, &mut self.color, &mut glyphs.color, PixelFormat::Bgra8, fresh)?;
        let index = self.next;
        self.next = (self.next + 1) % IN_FLIGHT;
        let slot = &mut self.slots[index];
        #[cfg(target_os = "macos")]
        if let Some(frame) = slot.frame.take() {
            frame.wait();
        }
        let mut quad_words = Vec::with_capacity(quads.len() * 6);
        for quad in &quads {
            quad.push(&mut quad_words);
        }
        let picture_words: Vec<u32> = pictures.iter().flat_map(|p| p.dest.iter().chain(&p.source).map(|f| f.to_bits())).collect();
        let color_bytes = bytes_of(&colors);
        let quad_bytes = bytes_of(&quad_words);
        let picture_bytes = bytes_of(&picture_words);
        if slot.colors.len() < color_bytes.len() {
            slot.colors = self.device.buffer(color_bytes.len().next_power_of_two())?;
        }
        if slot.quads.len() < quad_bytes.len() {
            slot.quads = self.device.buffer(quad_bytes.len().next_power_of_two())?;
        }
        if slot.pictures.len() < picture_bytes.len() {
            slot.pictures = self.device.buffer(picture_bytes.len().next_power_of_two())?;
        }
        slot.colors.write(color_bytes);
        slot.quads.write(quad_bytes);
        slot.pictures.write(picture_bytes);
        let clear = clear.map(|c| f64::from(c) / 255.0);
        let (backgrounds, ink, images, mono, color, kept) = (&self.backgrounds, &self.ink, &self.images, &self.mono, &self.color, &self.kept);
        let (slot_colors, slot_quads, slot_pictures) = (&slot.colors, &slot.quads, &slot.pictures);
        let viewport = [(size.0 as f32).to_bits(), (size.1 as f32).to_bits()];
        // A layer of each view's images, each kept to its view.
        let bounds = |i: usize| {
            let (_, grid) = grids[i];
            let (x, y, mut w, mut h) = within(grid, size)?;
            if i == ordinary && let Some((_, (width, height))) = popup {
                w = w.min(width);
                h = h.min(height);
            }
            (w > 0 && h > 0).then_some((x, y, w, h))
        };
        let draw_layer = |e: &mut desktop::graphics::Encoder, layer: usize, range: std::ops::Range<usize>| {
            if pictures.is_empty() {
                return;
            }
            e.pipeline(images);
            e.vertex_bytes(0, bytes_of(&viewport));
            for i in range {
                let runs = &layers[i];
                let Some((x, y, width, height)) = bounds(i) else { continue };
                e.scissor(x, y, width, height);
                for run in &runs[layer] {
                    let Some(texture) = kept.get(&run.image).and_then(|kept| kept.texture.as_ref()) else { continue };
                    e.vertex_buffer(1, slot_pictures, run.first * PICTURE_BYTES);
                    e.fragment_texture(0, texture);
                    e.strips(4, run.count);
                }
            }
            e.scissor(0, 0, size.0, size.1);
        };
        let draw_ink = |e: &mut desktop::graphics::Encoder, quads: std::ops::Range<usize>| {
            if quads.is_empty() {
                return;
            }
            e.pipeline(ink);
            e.vertex_bytes(0, bytes_of(&viewport));
            e.vertex_buffer(1, slot_quads, quads.start * QUAD_BYTES);
            e.fragment_texture(0, mono);
            e.fragment_texture(1, color);
            e.strips(4, quads.len());
        };
        let draw_views = |e: &mut desktop::graphics::Encoder, range: std::ops::Range<usize>, text, clip| {
            e.pipeline(backgrounds);
            for i in range.clone() {
                let (offset, grid) = grids[i];
                let Some((x, y, width, height)) = bounds(i) else { continue };
                e.scissor(x, y, width, height);
                e.fragment_bytes(0, bytes_of(&grid.words()));
                e.fragment_buffer(1, slot_colors, offset * 4);
                e.triangles(3, 1);
            }
            e.scissor(0, 0, size.0, size.1);
            draw_layer(e, 0, range.clone());
            if let Some((x, y, width, height)) = clip {
                e.scissor(x, y, width, height);
            }
            draw_ink(e, text);
            if clip.is_some() {
                e.scissor(0, 0, size.0, size.1);
            }
            draw_layer(e, 1, range);
        };
        let frame = self.device.frame(target, [clear[0], clear[1], clear[2], 1.0], |e| {
            draw_ink(e, 0..under_views);
            let end = if popup.is_some() { card.start } else { under_over };
            draw_views(e, 0..ordinary, under_views..end, None);
            if popup.is_some() {
                draw_ink(e, card.clone());
                if let Some(clip) = bounds(ordinary) {
                    draw_views(e, ordinary..views.len(), card.end..under_over, Some(clip));
                }
            }
            draw_ink(e, under_over..quads.len());
        })?;
        Ok(slot.frame.insert(frame))
    }

    /// The pictures a view shows, added to `pictures`, as runs of each
    /// layer: under the text, over it. An image is read into a texture the
    /// first time it is drawn.
    fn pictures(&mut self, view: &View<'_>, (cw, ch): (usize, usize), pictures: &mut Vec<Picture>) -> [Vec<Run>; 2] {
        let mut layers: [Vec<Run>; 2] = [Vec::new(), Vec::new()];
        let (cw, ch) = (cw as f32, ch as f32);
        let (screen, first) = view.pictures;
        for placed in screen.placements_from(first) {
            let key = (view.id, view.connection, placed.image.serial);
            let (frames, device, reader) = (self.frames, &self.device, &self.reader);
            // A PNG is read aside, if it may be, and drawn once it is; the
            // rest are as quick to take as to copy.
            let kept = self.kept.entry(key).or_insert_with(|| match (reader, placed.image.format) {
                (Some(reader), vt::ImageFormat::Png) => {
                    let _ = reader.ask.send((key, placed.image.data.clone()));
                    Kept { texture: None, drawn: frames }
                }
                _ => Kept { texture: picture_texture(device, pixels(placed.image)), drawn: frames },
            });
            kept.drawn = frames;
            let [sx, sy, sw, sh] = placed.source.map(|n| n as f32);
            let (dx, dy) = (placed.offset.0 as f32, placed.offset.1 as f32);
            // As big as its pixels, or as the cells it was asked to fit in,
            // less how far into the first it starts.
            let (width, height) = match placed.fit {
                (0, 0) => (sw, sh),
                (c, 0) => {
                    let width = (c as f32 * cw - dx).max(1.0);
                    (width, width * sh / sw)
                }
                (0, r) => {
                    let height = (r as f32 * ch - dy).max(1.0);
                    (height * sw / sh, height)
                }
                (c, r) => ((c as f32 * cw - dx).max(1.0), (r as f32 * ch - dy).max(1.0)),
            };
            let (x, y) = (view.x as f32 + placed.col as f32 * cw + dx, view.y as f32 + placed.row as f32 * ch + dy);
            let runs = &mut layers[usize::from(placed.z >= 0)];
            match runs.last_mut() {
                Some(run) if run.image == key && run.first + run.count == pictures.len() => run.count += 1,
                _ => runs.push(Run { image: key, first: pictures.len(), count: 1 }),
            }
            pictures.push(Picture { dest: [x, y, width, height], source: [sx, sy, sw, sh] });
        }
        layers
    }

    /// Lets go the textures of images this frame did not draw, the least
    /// lately drawn first, past what is kept of them.
    fn forget_unshown(&mut self) {
        let frames = self.frames;
        let bytes = |kept: &Kept| kept.texture.as_ref().map_or(0, |t| t.width * t.height * 4);
        let mut unshown: Vec<(Key, u64, usize)> = self.kept.iter().filter(|(_, kept)| kept.drawn != frames).map(|(&key, kept)| (key, kept.drawn, bytes(kept))).collect();
        let mut total: usize = unshown.iter().map(|&(_, _, bytes)| bytes).sum();
        unshown.sort_by_key(|&(_, drawn, _)| drawn);
        for (key, _, bytes) in unshown {
            if total <= KEPT_UNSHOWN {
                break;
            }
            self.kept.remove(&key);
            total -= bytes;
        }
    }
}

/// The bytes of a quad and of a picture in their buffers.
const QUAD_BYTES: usize = 6 * 4;
const PICTURE_BYTES: usize = 8 * 4;

/// Where a screen lies within the target, if it does: its left, top,
/// width and height in pixels, cut to the target.
fn within(grid: GridUniforms, size: (usize, usize)) -> Option<(usize, usize, usize, usize)> {
    let (x, y) = (grid.origin[0] as usize, grid.origin[1] as usize);
    if x >= size.0 || y >= size.1 {
        return None;
    }
    let width = (grid.cell[0] as usize * grid.cols as usize).min(size.0 - x);
    let height = (grid.cell[1] as usize * grid.rows as usize).min(size.1 - y);
    Some((x, y, width, height))
}

/// An image's pixels as a texture holds them: four bytes each, red, green,
/// blue and alpha, the colors multiplied by alpha as the shaders lay them
/// over what is drawn.
fn pixels(image: &vt::Image) -> Pixels {
    let (width, height) = (image.width as usize, image.height as usize);
    let premultiplied = |c: u8, a: u8| ((u16::from(c) * u16::from(a) + 127) / 255) as u8;
    match image.format {
        vt::ImageFormat::Rgb => Ok((width, height, image.data.as_chunks::<3>().0.iter().flat_map(|&[r, g, b]| [r, g, b, 255]).collect())),
        vt::ImageFormat::Rgba => Ok((width, height, image.data.as_chunks::<4>().0.iter().flat_map(|&[r, g, b, a]| [premultiplied(r, a), premultiplied(g, a), premultiplied(b, a), a]).collect())),
        vt::ImageFormat::Png => desktop::png::render(&image.data, vt::IMAGE_BYTES / 4),
    }
}

/// A texture of an image's pixels; none if they could not be read.
fn picture_texture(device: &Device, pixels: Pixels) -> Option<Texture> {
    let (width, height, pixels) = pixels.map_err(|reason| eprintln!("moonship: cannot read an image: {reason}")).ok()?;
    let texture = device.texture(PixelFormat::Rgba8, width, height, false).ok()?;
    texture.write(0, 0, width, height, &pixels);
    Some(texture)
}

fn view_grid(view: &View<'_>, glyphs: &Glyphs) -> GridUniforms {
    let (cols, rows) = view.screen.size();
    GridUniforms {
        origin: [view.x as f32, view.y as f32],
        cell: [glyphs.cell.0 as f32, glyphs.cell.1 as f32],
        cols: u32::from(cols),
        rows: u32::from(rows),
    }
}

/// Every cell's background, and the quads drawn over them.
fn layout(view: &View<'_>, theme: &Theme, glyphs: &mut Glyphs, colors: &mut Vec<u32>, quads: &mut Vec<Quad>) {
    let screen = view.screen;
    let (cols, rows) = screen.size();
    let modes = screen.modes();
    let cursor = view.copy_cursor.unwrap_or_else(|| screen.cursor());
    let shape = if view.copy_cursor.is_some() { CursorShape::Block } else { modes.cursor_shape.unwrap_or(CursorShape::Block) };
    let (composing, selected) = view.composing;
    let show_cursor = view.copy_cursor.is_some() || view.cursor && modes.cursor_visible && composing.is_empty();
    let (cw, ch) = (glyphs.cell.0 as i32, glyphs.cell.1 as i32);
    // Text being composed covers the cells from the cursor on, up to the
    // end of its row; its own cursor is after `selected` chars of it.
    let (mut composed, mut end, mut bar, mut chars) = (Vec::new(), cursor.col, None, 0);
    for cluster in vt::graphemes(composing) {
        let width = vt::cluster_width(cluster).max(1);
        if bar.is_none() && chars >= selected {
            bar = Some(end);
        }
        if end + width > usize::from(cols) {
            break;
        }
        composed.push((end, cluster, width));
        (end, chars) = (end + width, chars + cluster.chars().count());
    }
    let covered = |row: usize, col: usize| row == cursor.row && (cursor.col..end).contains(&col);
    for row in 0..usize::from(rows) {
        let line = screen.line(row);
        let selected = view.selection.and_then(|selection| selection.columns(row, line));
        for col in 0..usize::from(cols) {
            if covered(row, col) {
                colors.push(pack(theme.background));
                continue;
            }
            let cell = line.get(col).copied().unwrap_or(vt::Cell::BLANK);
            let style = cell.style;
            let mut fg = theme.color(style.fg, theme.foreground);
            let mut bg = theme.color(style.bg, theme.background);
            if style.attrs.contains(Attrs::INVERSE) != modes.reverse_video {
                std::mem::swap(&mut fg, &mut bg);
            }
            if style.attrs.contains(Attrs::DIM) {
                fg = mix(fg, bg, 0.5);
            }
            if selected.as_ref().is_some_and(|cols| cols.contains(&col)) {
                bg = theme.selection;
            }
            if view.found.is_some_and(|(first, last)| (first..=last).contains(&(row, col))) {
                (fg, bg) = theme.found();
            }
            let at_cursor = show_cursor && row == cursor.row && col == cursor.col;
            if at_cursor && shape == CursorShape::Block {
                (fg, bg) = (theme.background, theme.cursor);
            }
            colors.push(pack(bg));
            let (x, y) = (view.x as i32 + col as i32 * cw, view.y as i32 + row as i32 * ch);
            // The second half of a wide character has no text: its first
            // half draws it.
            let text = screen.text(&cell);
            if !matches!(text, "" | " ") && !style.attrs.contains(Attrs::HIDDEN) {
                let (bold, italic) = (style.attrs.contains(Attrs::BOLD), style.attrs.contains(Attrs::ITALIC));
                // A symbol wider than its cell may go on into a blank after it
                // (a wide character's second half is one, so it has its two).
                let next = (col + 1 < usize::from(cols)).then(|| line.get(col + 1).copied().unwrap_or(vt::Cell::BLANK));
                let room = if next.is_some_and(|next| matches!(screen.text(&next), "" | " ")) { 2 } else { cell.width() };
                if let Some(g) = glyphs.text(text, cell.width(), room, bold, italic) {
                    quads.push(place(&g, x, y, pack(fg)));
                }
            }
            let line_color = pack(theme.color(style.underline_color, fg));
            let (top, thick) = (glyphs.underline.0 as i32, glyphs.underline.1 as u16);
            match style.underline {
                Underline::None if view.link.is_some_and(|link| link.covers(&style, row, col)) => {
                    quads.push(solid(x, y + top, cw as u16, thick, line_color));
                }
                Underline::None => {}
                Underline::Double => {
                    quads.push(solid(x, y + top, cw as u16, thick, line_color));
                    quads.push(solid(x, (y + top + 2 * i32::from(thick)).min(y + ch - i32::from(thick)), cw as u16, thick, line_color));
                }
                _ => quads.push(solid(x, y + top, cw as u16, thick, line_color)),
            }
            if style.attrs.contains(Attrs::STRIKE) {
                quads.push(solid(x, y + glyphs.strike.0 as i32, cw as u16, glyphs.strike.1 as u16, pack(fg)));
            }
            if style.attrs.contains(Attrs::OVERLINE) {
                quads.push(solid(x, y, cw as u16, thick, pack(fg)));
            }
            if at_cursor {
                let bar = (glyphs.cell.0 / 8).max(2) as u16;
                match shape {
                    CursorShape::Block => {}
                    CursorShape::Bar => quads.push(solid(x, y, bar, ch as u16, pack(theme.cursor))),
                    CursorShape::Underline => quads.push(solid(x, y + ch - i32::from(bar), cw as u16, bar, pack(theme.cursor))),
                }
            }
        }
    }
    if !composing.is_empty() {
        let (top, thick) = (glyphs.underline.0 as i32, glyphs.underline.1 as u16);
        let y = view.y as i32 + cursor.row as i32 * ch;
        for &(col, cluster, width) in &composed {
            let x = view.x as i32 + col as i32 * cw;
            if let Some(g) = glyphs.text(cluster, width, width, false, false) {
                quads.push(place(&g, x, y, pack(theme.foreground)));
            }
            quads.push(solid(x, y + top, (width as i32 * cw) as u16, thick, pack(theme.foreground)));
        }
        let bar_x = view.x as i32 + bar.unwrap_or(end) as i32 * cw;
        quads.push(solid(bar_x, y, (glyphs.cell.0 / 8).max(2) as u16, ch as u16, pack(theme.cursor)));
    }
}

fn draw_mark(mark: &Mark<'_>, glyphs: &mut Glyphs, quads: &mut Vec<Quad>) {
    match mark {
        &Mark::Rect { x, y, width, height, radius, color } => {
            quads.push(Quad { position: [x, y], size: [width, height], atlas: [radius, 0], color: u32::from_le_bytes(color), kind: ROUNDED });
        }
        &Mark::Shadow { x, y, width, height, radius, soft, color } => {
            let (w, h) = (width.saturating_add(2 * soft), height.saturating_add(2 * soft));
            quads.push(Quad { position: [x - i32::from(soft), y - i32::from(soft)], size: [w, h], atlas: [radius, soft], color: u32::from_le_bytes(color), kind: ROUNDED });
        }
        Mark::Label { text, style, x, y, width, align, color } => {
            if let Some(g) = glyphs.label(text, *style, usize::from(*width), *color) {
                let spare = (i32::from(*width) - i32::from(g.width)).max(0);
                let x = match align {
                    Align::Start => *x,
                    Align::Center => x + spare / 2,
                    Align::End => x + spare,
                };
                quads.push(place(&g, x, *y, pack(*color)));
            }
        }
        &Mark::Icon { icon, x, y, color } => {
            if let Some(g) = glyphs.icon(icon) {
                quads.push(place(&g, x, y, u32::from_le_bytes(color)));
            }
        }
    }
}

/// A glyph, drawn in `color` at a cell's top left.
fn place(g: &Glyph, x: i32, y: i32, color: u32) -> Quad {
    Quad { position: [x + i32::from(g.left), y + i32::from(g.top)], size: [g.width, g.height], atlas: [g.x, g.y], color, kind: if g.color { COLOR } else { COVERAGE } }
}

fn solid(x: i32, y: i32, width: u16, height: u16, color: u32) -> Quad {
    Quad { position: [x, y], size: [width, height], atlas: [0, 0], color, kind: SOLID }
}

/// Red, green, blue and alpha bytes, in that order in memory.
fn pack([r, g, b]: Rgb) -> u32 {
    u32::from_le_bytes([r, g, b, 255])
}

fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    std::array::from_fn(|i| (f32::from(a[i]) * (1.0 - t) + f32::from(b[i]) * t).round() as u8)
}

/// Brings the GPU's copy of an atlas up to date: a texture that has the
/// atlas's other rows gets the rows glyphs were put in, a new one every
/// row. Returns the bytes sent.
fn upload(device: &Device, texture: &mut Texture, atlas: &mut Atlas, format: PixelFormat, fresh: bool) -> Result<u64, String> {
    let Some(rows) = atlas.changed.clone() else { return Ok(0) };
    let rows = if fresh || texture.width != atlas.size {
        *texture = device.texture(format, atlas.size, atlas.size, false)?;
        0..atlas.size
    } else {
        rows
    };
    let row_bytes = atlas.size * atlas.bytes;
    let pixels = &atlas.pixels[rows.start * row_bytes..rows.end * row_bytes];
    texture.write(0, rows.start, atlas.size, rows.len(), pixels);
    atlas.changed = None;
    Ok(pixels.len() as u64)
}
