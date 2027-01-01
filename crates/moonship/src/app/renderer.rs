//! Draws screens with Metal: every cell's background in one pass, then
//! every glyph, line and cursor as a quad over it, with nothing between a
//! cell's color and the pixel's. The images programs put go under the
//! text if their z is below 0, over it otherwise.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, mpsc};

use desktop::graphics::{Buffer, Device, Frame, Pipeline, PixelFormat, Target, Texture, bytes_of};
use vt::{Attrs, CursorShape, Underline};

use super::glyphs::{Atlas, Glyph, Glyphs, Size, Style};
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

/// The first and last cells of some text shown, as (row, column).
pub type Cells = ((usize, usize), (usize, usize));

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
    pub(super) grid: Grid,
    /// Whether all of it lies under something drawn over it: nothing of it
    /// is laid out.
    pub covered: bool,
    /// Whether to draw its cursor.
    pub cursor: bool,
    /// An inactive split keeps its place without showing a second insertion cursor.
    pub focused: bool,
    /// The cell copy mode marks in place of the program's cursor, if shown.
    pub copy_cursor: Option<vt::Cursor>,
    /// Text an input method is composing, drawn over the cells from the
    /// cursor on, underlined, and where its own cursor is, in chars.
    pub composing: (&'a str, usize),
    /// The first and last selected cells, as (row, column).
    pub selection: Option<Selection>,
    /// The link under the pointer with ⌘ held: its cells are underlined.
    pub link: Option<super::pane::Marked>,
    /// What the find bar found, and every place in the rows shown that the
    /// text it looks for is in, in their order.
    pub found: Option<Cells>,
    pub lit: &'a [Cells],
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
    /// Clip the following overlay marks to a scrollable area. None
    /// restores the whole window for the next layer.
    Clip(Option<super::sidebar::Rect>),
    /// A rectangle, its corners rounded `radius` pixels.
    Rect { x: i32, y: i32, width: u16, height: u16, radius: u16, color: Rgba },
    /// A rectangle's shadow: its edge fades over `soft` pixels each way.
    Shadow { x: i32, y: i32, width: u16, height: u16, radius: u16, soft: u16, color: Rgba },
    /// Text in one of the App's styles, cut off with an ellipsis to fit
    /// `width` pixels from `x`, or centered in them; its baseline at `y`.
    Label { text: std::borrow::Cow<'a, str>, style: Style, size: Size, x: i32, y: i32, width: u16, align: Align, color: Rgb },
    /// One of the App's icons in a square of `side` pixels, its top left at
    /// a pixel, in a color.
    Icon { icon: Icon, side: u16, x: i32, y: i32, color: Rgba },
    /// A picture given by `give_picture`, over a rectangle of pixels, in
    /// its turn among the marks over the views. Nothing where it is not
    /// given yet.
    Picture { key: u64, x: i32, y: i32, width: u16, height: u16 },
    /// The edge of a rectangle whose corners are `radius` pixels round:
    /// a line `line` pixels wide just inside it, what it holds left as it is.
    Edge { x: i32, y: i32, width: u16, height: u16, radius: u16, line: u16, color: Rgba },
    /// A curve with round ends, in pixels, drawn with a pen `pen` pixels
    /// wide.
    Curve { curve: super::curve::Curve, pen: f64, color: Rgba },
    /// One of the frame's views, by its place among them, in its turn among
    /// the marks over the views and not under them: a Terminal on a card.
    View(usize),
    /// Where a page is that an agent drew: its picture, if there is one, is
    /// the mark before. Nothing is drawn for it here. The window has it live
    /// there as long as nothing drawn later lies over it (`webs.rs`).
    Page { spot: u32, x: i32, y: i32, width: u16, height: u16 },
    /// Where a device's screen is, which another program draws over all that
    /// the window draws (`window/devices/over.rs`): what is drawn later over
    /// this place is cut out of it.
    Glass { x: i32, y: i32, width: u16, height: u16 },
}

/// The window's own pictures, by key: their pixels as a texture takes
/// them, red, green, blue and alpha multiplied by alpha, read and scaled
/// beside the window, never in a frame.
type Given = HashMap<u64, Arc<(usize, usize, Vec<u8>)>>;
static GIVEN: Mutex<Option<Given>> = Mutex::new(None);

/// Gives a picture's pixels, for `Mark::Picture` to draw.
pub fn give_picture(key: u64, width: usize, height: usize, pixels: Vec<u8>) {
    if pixels.len() == width * height * 4 {
        GIVEN.lock().unwrap_or_else(std::sync::PoisonError::into_inner).get_or_insert_default().insert(key, Arc::new((width, height, pixels)));
    }
}

/// Lets go of pictures given: their pixels, and their textures as soon as
/// a frame does not draw them.
pub fn forget_pictures(keys: &[u64]) {
    if let Some(given) = GIVEN.lock().unwrap_or_else(std::sync::PoisonError::into_inner).as_mut() {
        for key in keys {
            given.remove(key);
        }
    }
}

/// Whether a picture was given.
pub fn has_picture(key: u64) -> bool {
    GIVEN.lock().unwrap_or_else(std::sync::PoisonError::into_inner).as_ref().is_some_and(|given| given.contains_key(&key))
}

fn given(key: u64) -> Option<Arc<(usize, usize, Vec<u8>)>> {
    GIVEN.lock().unwrap_or_else(std::sync::PoisonError::into_inner).as_ref()?.get(&key).cloned()
}

/// Where a picture's key is among the images the renderer keeps: apart
/// from every Terminal's.
fn own(key: u64) -> Key {
    (u32::MAX, 0, key)
}

/// What comes between the quads over the views, at a quad's place.
#[derive(Debug, Clone, Copy)]
enum Between {
    Clip(Option<super::sidebar::Rect>),
    /// A picture, by its key and where.
    Picture(u64, [i32; 4]),
    /// One of the frame's pictures, ready to draw.
    Drawn(usize, Key),
    /// One of the frame's views, by its place among them.
    View(usize),
}

/// Map the program's cells into this Pane. Only the interacting window
/// gets to size the program. Other windows can draw the same screen at
/// their own scale, including while a resize is in flight.
#[derive(Debug, Clone, Copy)]
pub(super) struct Grid {
    origin: [f32; 2],
    cell: [f32; 2],
    cols: u32,
    rows: u32,
}

impl Grid {
    pub fn fit(
        at: (usize, usize),
        room: (usize, usize),
        cell: (usize, usize),
        size: (u16, u16),
    ) -> Grid {
        let (cols, rows) = (u32::from(size.0), u32::from(size.1));
        let (width, height) = (cols as usize * cell.0, rows as usize * cell.1);
        let mut grid = Grid {
            origin: [at.0 as f32, at.1 as f32],
            cell: [cell.0 as f32, cell.1 as f32],
            cols,
            rows,
        };
        // Keep the user's font and the top left pixel exactly as they are
        // when the program already has the right number of whole cells.
        if room.0 / cell.0 == cols as usize && room.1 / cell.1 == rows as usize {
            return grid;
        }
        // Preserve the aspect ratio, including for full-screen applications
        // that have positioned text and images at specific cells. Limit the
        // magnification of a very small Split in a much larger window.
        let ratio = (room.0 as f64 / width as f64)
            .min(room.1 as f64 / height as f64)
            .min(2.0);
        let w = crate::between((width as f64 * ratio).round() as usize, 1, room.0.max(1));
        let h = crate::between((height as f64 * ratio).round() as usize, 1, room.1.max(1));
        grid.origin[0] += (room.0.saturating_sub(w) / 2) as f32;
        grid.origin[1] += (room.1.saturating_sub(h) / 2) as f32;
        grid.cell = [w as f32 / cols as f32, h as f32 / rows as f32];
        grid
    }

    // Find the first pixel whose center samples this cell in the
    // background shader. Half-pixel ties belong to the next cell. Use
    // the same division as hit testing even at inexact fractional scales.
    fn edge(self, axis: usize, index: usize) -> i32 {
        let step = self.cell[axis];
        let first = (index as f32 * step) as i32;
        let before = (first as f32 + 0.5) / step < index as f32;
        self.origin[axis] as i32 + first + i32::from(before)
    }

    pub fn x(self, col: usize) -> i32 {
        self.edge(0, col)
    }

    pub fn y(self, row: usize) -> i32 {
        self.edge(1, row)
    }

    /// Where the row begins that something laid over all from `y` down would
    /// cut in half; `y` itself where it cuts none.
    pub fn whole_over(self, y: i32) -> i32 {
        let row = usize::from(self.cell_at(0., f64::from(y - 1)).1);
        if self.y(row + 1) <= y { y } else { self.y(row).min(y) }
    }

    fn zoom(self, cell: (usize, usize)) -> f32 {
        self.cell[1] / cell.1 as f32
    }

    pub fn cursor(self, vt::Cursor { col, row }: vt::Cursor) -> (usize, usize, usize, usize) {
        let (x, y) = (self.x(col), self.y(row));
        (
            x as usize,
            y as usize,
            (self.x(col + 1) - x).max(1) as usize,
            (self.y(row + 1) - y).max(1) as usize,
        )
    }

    /// The background shaders sample the center of each pixel. At a
    /// fractional cell boundary its left edge can be in the previous cell.
    pub fn position(self, x: f64, y: f64) -> (f32, f32) {
        let axis = |i: usize, at: f64| (at.floor() as f32 + 0.5 - self.origin[i]) / self.cell[i];
        (axis(0, x), axis(1, y))
    }

    pub fn cell_at(self, x: f64, y: f64) -> (u16, u16) {
        let (col, row) = self.position(x, y);
        (
            (col as u16).min(self.cols as u16 - 1),
            (row as u16).min(self.rows as u16 - 1),
        )
    }

    /// Pixel reports use the program's pixel dimensions. Clamp the space
    /// around a fitted screen just as we clamp drags beyond its last cell.
    pub fn pixel_at(self, x: f64, y: f64, cell: (usize, usize)) -> (u32, u32) {
        let axis = |i: usize, at: f64, pixels: usize, count: u32| {
            let offset = at - f64::from(self.origin[i]);
            let pixel = offset * pixels as f64 / f64::from(self.cell[i]);
            (pixel as u32).min(count * pixels as u32 - 1)
        };
        (axis(0, x, cell.0, self.cols), axis(1, y, cell.1, self.rows))
    }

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
const EDGE: u32 = 4;
const CURVE: u32 = 5;
/// The quad after a curve's, which holds the rest of its points and draws
/// nothing.
const POINTS: u32 = 6;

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
    pub fn draw(
        &mut self,
        target: Target<'_>,
        size: (usize, usize),
        clear: Rgb,
        theme: &Theme,
        glyphs: &mut Glyphs,
        marks: &[Mark<'_>],
        views: &[View<'_>],
        over: &[Mark<'_>],
    ) -> Result<&Frame, String> {
        let mut colors: Vec<u32> = Vec::new();
        let mut grids = Vec::new();
        let mut quads: Vec<Quad> = Vec::new();
        // How many quads are drawn before the views' text, and before the
        // marks over the views.
        let (mut under_views, mut under_over) = (0, 0);
        let mut clips = Vec::new();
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
            for view in views {
                let (offset, start, mut grid) = (colors.len(), quads.len(), view.grid);
                if view.covered {
                    grid.cols = 0;
                } else {
                    layout(view, theme, glyphs, &mut colors, &mut quads);
                }
                grids.push((offset, grid, start..quads.len()));
            }
            under_over = quads.len();
            clips.clear();
            for mark in over {
                match mark {
                    Mark::Clip(rect) => clips.push((quads.len(), Between::Clip(*rect))),
                    &Mark::Picture { key, x, y, width, height } => clips.push((quads.len(), Between::Picture(key, [x, y, i32::from(width), i32::from(height)]))),
                    &Mark::View(at) => clips.push((quads.len(), Between::View(at))),
                    _ => draw_mark(mark, glyphs, &mut quads),
                }
            }
        }
        // The images each view shows, in two layers, under the text and
        // over it, each in the order drawn.
        self.frames += 1;
        let mut pictures: Vec<Picture> = Vec::new();
        let mut layers: Vec<[Vec<Run>; 2]> = Vec::new();
        for view in views {
            layers.push(if view.covered { Default::default() } else { self.pictures(view, glyphs.cell, &mut pictures) });
        }
        // The window's own pictures, after the views', each in its place.
        for (_, between) in &mut clips {
            let Between::Picture(key, [x, y, width, height]) = *between else { continue };
            let (frames, device) = (self.frames, &self.device);
            let kept = self.kept.entry(own(key)).or_insert_with(|| Kept { texture: None, drawn: frames });
            // A device's screen has another picture with every frame.
            if !desktop::glass::fill(key, device, &mut kept.texture)
                && kept.texture.is_none()
                && let Some(pixels) = given(key)
            {
                let (w, h, data) = &*pixels;
                kept.texture = picture_texture(device, Ok((*w, *h, data.clone())));
            }
            kept.drawn = frames;
            let Some(texture) = &kept.texture else { continue };
            *between = Between::Drawn(pictures.len(), own(key));
            pictures.push(Picture { dest: [x as f32, y as f32, width as f32, height as f32], source: [0.0, 0.0, texture.width as f32, texture.height as f32] });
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
        // Every layer of a Pane is clipped to the same grid, and one that
        // stands among the marks over the views to the clip it is in too.
        let bounds = |i: usize, clip: Option<super::sidebar::Rect>| {
            let (x, y, width, height) = within(grids[i].1, size)?;
            let Some(r) = clip else { return Some((x, y, width, height)) };
            let edge = |n: i32| n.max(0) as usize;
            let (left, top) = (x.max(edge(r.x)), y.max(edge(r.y)));
            let (right, bottom) = ((x + width).min(edge(r.x + r.width)), (y + height).min(edge(r.y + r.height)));
            (left < right && top < bottom).then(|| (left, top, right - left, bottom - top))
        };
        let above: Vec<usize> = clips.iter().filter_map(|(_, between)| if let Between::View(at) = between { Some(*at) } else { None }).collect();
        // The views under the marks, or one of those among them.
        let which = |one: Option<usize>| -> Vec<usize> {
            match one {
                Some(at) => (at..grids.len()).take(1).collect(),
                None => (0..grids.len()).filter(|at| !above.contains(at)).collect(),
            }
        };
        let draw_layer = |e: &mut desktop::graphics::Encoder, layer: usize, one: Option<usize>, clip: Option<super::sidebar::Rect>| {
            if pictures.is_empty() {
                return;
            }
            e.pipeline(images);
            e.vertex_bytes(0, bytes_of(&viewport));
            for i in which(one) {
                let Some((x, y, width, height)) = bounds(i, clip) else { continue };
                let runs = &layers[i];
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
        let draw_views = |e: &mut desktop::graphics::Encoder, one: Option<usize>, clip: Option<super::sidebar::Rect>| {
            e.pipeline(backgrounds);
            for i in which(one) {
                let (offset, grid, _) = grids[i];
                let Some((x, y, width, height)) = bounds(i, clip) else { continue };
                e.scissor(x, y, width, height);
                e.fragment_bytes(0, bytes_of(&grid.words()));
                e.fragment_buffer(1, slot_colors, offset * 4);
                e.triangles(3, 1);
            }
            e.scissor(0, 0, size.0, size.1);
            draw_layer(e, 0, one, clip);
            for i in which(one) {
                let Some((x, y, width, height)) = bounds(i, clip) else { continue };
                e.scissor(x, y, width, height);
                draw_ink(e, grids[i].2.clone());
            }
            e.scissor(0, 0, size.0, size.1);
            draw_layer(e, 1, one, clip);
        };
        // Leaves the target's part that `clip` is as the one drawn in;
        // whether it has none.
        let clipped = |e: &mut desktop::graphics::Encoder, clip: Option<super::sidebar::Rect>| {
            let Some(r) = clip else {
                e.scissor(0, 0, size.0, size.1);
                return false;
            };
            let x = (r.x.max(0) as usize).min(size.0);
            let y = (r.y.max(0) as usize).min(size.1);
            let right = ((r.x + r.width).max(0) as usize).min(size.0);
            let bottom = ((r.y + r.height).max(0) as usize).min(size.1);
            let none = right <= x || bottom <= y;
            if !none {
                e.scissor(x, y, right - x, bottom - y);
            }
            none
        };
        let frame = self
            .device
            .frame(target, [clear[0], clear[1], clear[2], 1.0], |e| {
                draw_ink(e, 0..under_views);
                draw_views(e, None, None);
                let mut start = under_over;
                // Nothing is drawn in a clip of no room, until the next.
                let (mut hidden, mut clip) = (false, None);
                for &(end, between) in &clips {
                    if start < end && !hidden {
                        draw_ink(e, start..end);
                    }
                    start = end;
                    match between {
                        Between::Clip(now) => {
                            clip = now;
                            hidden = clipped(e, clip);
                        }
                        Between::View(at) if !hidden => {
                            draw_views(e, Some(at), clip);
                            clipped(e, clip);
                        }
                        Between::Drawn(at, key) if !hidden => {
                            let Some(texture) = kept.get(&key).and_then(|kept| kept.texture.as_ref()) else { continue };
                            e.pipeline(images);
                            e.vertex_bytes(0, bytes_of(&viewport));
                            e.vertex_buffer(1, slot_pictures, at * PICTURE_BYTES);
                            e.fragment_texture(0, texture);
                            e.strips(4, 1);
                        }
                        Between::Drawn(..) | Between::Picture(..) | Between::View(_) => {}
                    }
                }
                if !hidden {
                    draw_ink(e, start..quads.len());
                }
            })?;
        Ok(slot.frame.insert(frame))
    }

    /// The key of an image `view` draws in this frame, read into a texture
    /// the first time it is drawn.
    fn image(&mut self, view: &View<'_>, image: &vt::Image) -> Key {
        let key = (view.id, view.connection, image.serial);
        let (frames, device, reader) = (self.frames, &self.device, &self.reader);
        // A PNG is read aside, if it may be, and drawn once it is; the
        // rest are as quick to take as to copy.
        let kept = self.kept.entry(key).or_insert_with(|| match (reader, image.format) {
            (Some(reader), vt::ImageFormat::Png) => {
                let _ = reader.ask.send((key, image.data.clone()));
                Kept { texture: None, drawn: frames }
            }
            _ => Kept { texture: picture_texture(device, pixels(image)), drawn: frames },
        });
        kept.drawn = frames;
        key
    }

    /// The pictures a view shows, added to `pictures`, as runs of each
    /// layer: under the text, over it.
    fn pictures(
        &mut self,
        view: &View<'_>,
        cell: (usize, usize),
        pictures: &mut Vec<Picture>,
    ) -> [Vec<Run>; 2] {
        let mut layers: [Vec<Run>; 2] = [Vec::new(), Vec::new()];
        let mut lay = |layer: usize, image: Key, picture: Picture| {
            let runs = &mut layers[layer];
            match runs.last_mut() {
                Some(run) if run.image == image && run.first + run.count == pictures.len() => run.count += 1,
                _ => runs.push(Run { image, first: pictures.len(), count: 1 }),
            }
            pictures.push(picture);
        };
        let [sx_grid, sy_grid] = view.grid.origin;
        let (screen, first) = view.pictures;
        // Kitty dimensions and offsets are in the pixels reported to
        // the program, which may belong to another display or font.
        let (cw, ch) = screen
            .cell_pixels()
            .map(|(w, h)| (usize::from(w), usize::from(h)))
            .unwrap_or(cell);
        let (cw, ch) = (cw as f32, ch as f32);
        let (zx, zy) = (view.grid.cell[0] / cw, view.grid.cell[1] / ch);
        for placed in screen.placements_from(first) {
            let key = self.image(view, placed.image);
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
            let x = sx_grid + placed.col as f32 * view.grid.cell[0] + dx * zx;
            let y = sy_grid + placed.row as f32 * view.grid.cell[1] + dy * zy;
            lay(usize::from(placed.z >= 0), key, Picture { dest: [x, y, width * zx, height * zy], source: [sx, sy, sw, sh] });
        }
        // And those shown on the cells the program printed for them, which
        // have no text of their own.
        let [cw, ch] = view.grid.cell;
        for held in screen.held(view.screen) {
            let Some(([x, y, width, height], source)) = held.lies((cw, ch)) else { continue };
            let key = self.image(view, held.image);
            lay(0, key, Picture { dest: [sx_grid + held.col as f32 * cw + x, sy_grid + held.row as f32 * ch + y, width, height], source });
        }
        layers
    }

    /// Lets go the textures of images this frame did not draw, the least
    /// lately drawn first, past what is kept of them.
    fn forget_unshown(&mut self) {
        let frames = self.frames;
        // The window's own pictures are kept only while on screen.
        self.kept.retain(|key, kept| key.0 != u32::MAX || kept.drawn == frames);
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
fn within(grid: Grid, size: (usize, usize)) -> Option<(usize, usize, usize, usize)> {
    let (x, y) = (grid.origin[0] as usize, grid.origin[1] as usize);
    if x >= size.0 || y >= size.1 {
        return None;
    }
    let width = ((grid.cell[0] * grid.cols as f32).round() as usize).min(size.0 - x);
    let height = ((grid.cell[1] * grid.rows as f32).round() as usize).min(size.1 - y);
    (width > 0 && height > 0).then_some((x, y, width, height))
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

/// Every cell's background, and the quads drawn over them.
fn layout(view: &View<'_>, theme: &Theme, glyphs: &mut Glyphs, colors: &mut Vec<u32>, quads: &mut Vec<Quad>) {
    let screen = view.screen;
    let (cols, rows) = screen.size();
    let modes = screen.modes();
    let cursor = view.copy_cursor.unwrap_or_else(|| screen.cursor());
    let shape = if view.copy_cursor.is_some() { CursorShape::Block } else { modes.cursor_shape.unwrap_or(CursorShape::Block) };
    let (composing, selected) = view.composing;
    let show_cursor = view.copy_cursor.is_some() || view.cursor && modes.cursor_visible && composing.is_empty();
    let grid = view.grid;
    let zoom = grid.zoom(glyphs.cell);
    let scaled = |pixels: usize| ((pixels as f32 * zoom).round() as i32).max(1);
    let stroke = |(offset, width): (usize, usize)| (scaled(offset), scaled(width) as u16);
    let (top, thick) = stroke(glyphs.underline);
    let (strike, weight) = stroke(glyphs.strike);
    let cursor_width = scaled((glyphs.cell.0 / 8).max(2)) as u16;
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
    // The places lit begin in their order and can lie over each other: the
    // furthest end of those that began by a cell tells whether it is in one.
    let (mut lit, mut lit_to) = (view.lit.iter().peekable(), None);
    for row in 0..usize::from(rows) {
        let y = grid.y(row);
        let ch = grid.y(row + 1) - y;
        let line = screen.line(row);
        let selected = view.selection.and_then(|selection| selection.columns(row, line));
        for col in 0..usize::from(cols) {
            while let Some((_, last)) = lit.next_if(|(first, _)| *first <= (row, col)) {
                lit_to = lit_to.max(Some(*last));
            }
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
            } else if lit_to >= Some((row, col)) {
                bg = theme.found_too(bg);
            }
            if view.found.is_some_and(|(first, last)| (first..=last).contains(&(row, col))) {
                (fg, bg) = theme.found();
            }
            let at_cursor = show_cursor && row == cursor.row && col == cursor.col;
            if at_cursor && view.focused && shape == CursorShape::Block {
                (fg, bg) = (theme.background, theme.cursor);
            }
            colors.push(pack(bg));
            let x = grid.x(col);
            let cw = grid.x(col + 1) - x;
            if cw == 0 || ch == 0 {
                continue;
            }
            let pixels = (cw as usize, ch as usize);
            // The second half of a wide character has no text: its first
            // half draws it.
            let text = screen.text(&cell);
            if !matches!(text, "" | " ") && !vt::is_placeholder(text) && !style.attrs.contains(Attrs::HIDDEN) {
                let (bold, italic) = (style.attrs.contains(Attrs::BOLD), style.attrs.contains(Attrs::ITALIC));
                // A symbol wider than its cell may go on into a blank after it
                // (a wide character's second half is one, so it has its two).
                let next = (col + 1 < usize::from(cols)).then(|| line.get(col + 1).copied().unwrap_or(vt::Cell::BLANK));
                let room = if next.is_some_and(|next| matches!(screen.text(&next), "" | " ")) { 2 } else { cell.width() };
                if let Some(g) = glyphs.text_at(pixels, text, cell.width(), room, bold, italic) {
                    quads.push(place(&g, x, y, pack(fg)));
                }
            }
            let line_color = pack(theme.color(style.underline_color, fg));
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
                quads.push(solid(x, y + strike, cw as u16, weight, pack(fg)));
            }
            if style.attrs.contains(Attrs::OVERLINE) {
                quads.push(solid(x, y, cw as u16, thick, pack(fg)));
            }
            if at_cursor && !view.focused {
                // Preserve the glyph underneath and never cover an entire
                // cell when a remote grid has been scaled down to fit.
                if cw >= 3 && ch >= 3 {
                    let ink = pack(theme.chrome.secondary);
                    let edge = (cw.min(ch) / 8).clamp(1, 2);
                    for dy in [0, ch - edge] {
                        quads.push(solid(x, y + dy, cw as u16, edge as u16, ink));
                    }
                    for dx in [0, cw - edge] {
                        quads.push(solid(x + dx, y, edge as u16, ch as u16, ink));
                    }
                }
            } else if at_cursor {
                let bar = cursor_width;
                match shape {
                    CursorShape::Block => {}
                    CursorShape::Bar => quads.push(solid(x, y, bar, ch as u16, pack(theme.cursor))),
                    CursorShape::Underline => quads.push(solid(x, y + ch - i32::from(bar), cw as u16, bar, pack(theme.cursor))),
                }
            }
        }
    }
    if !composing.is_empty() {
        let y = grid.y(cursor.row);
        let ch = (grid.y(cursor.row + 1) - y).max(1);
        for &(col, cluster, width) in &composed {
            let x = grid.x(col);
            let cw = (grid.x(col + 1) - x).max(1);
            if let Some(g) = glyphs.text_at(
                (cw as usize, ch as usize),
                cluster,
                width,
                width,
                false,
                false,
            ) {
                quads.push(place(&g, x, y, pack(theme.foreground)));
            }
            quads.push(solid(x, y + top, (width as i32 * cw) as u16, thick, pack(theme.foreground)));
        }
        let bar_x = grid.x(bar.unwrap_or(end));
        quads.push(solid(bar_x, y, cursor_width, ch as u16, pack(theme.cursor)));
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
        Mark::Label { text, style, size, x, y, width, align, color } => {
            if let Some(g) = glyphs.label(text, (*style, *size), usize::from(*width), *color) {
                let spare = (i32::from(*width) - i32::from(g.width)).max(0);
                let x = match align {
                    Align::Start => *x,
                    Align::Center => x + spare / 2,
                    Align::End => x + spare,
                };
                quads.push(place(&g, x, *y, pack(*color)));
            }
        }
        &Mark::Edge { x, y, width, height, radius, line, color } => {
            quads.push(Quad { position: [x, y], size: [width, height], atlas: [radius, line.max(1)], color: u32::from_le_bytes(color), kind: EDGE });
        }
        &Mark::Curve { curve, pen, color } => quads.extend(curve_quads(&curve, pen, color)),
        Mark::Clip(_) | Mark::Picture { .. } | Mark::View(_) | Mark::Page { .. } | Mark::Glass { .. } => {}
        &Mark::Icon { icon, side, x, y, color } => {
            if let Some(g) = glyphs.icon(icon, side) {
                quads.push(place(&g, x, y, u32::from_le_bytes(color)));
            }
        }
    }
}

/// A curve in the boxes round all its pen covers, on whole pixels. Every
/// pixel of a box is asked how far the curve is from it, so a long one has
/// some, side by side along its longer way, each only as high as the curve is
/// there: no two of them share a pixel, and together they paint what one
/// round all of it would.
///
/// Two quads tell of each: its points from the box's corner, in eighths of a
/// pixel, half of them in the first and half in the one after it.
fn curve_quads(curve: &super::curve::Curve, pen: f64, color: Rgba) -> Vec<Quad> {
    use super::curve::Point;
    const PIECES: usize = 48;
    const SHORT: f64 = 32.;
    let ((left, top), (right, bottom)) = curve.bounds();
    let out = pen / 2. + 1.;
    let across = right - left >= bottom - top;
    let ((start, end), high) = if across { ((left, right), bottom - top) } else { ((top, bottom), right - left) };
    let (start, end) = ((start - out).floor() as i32, (end + out).ceil() as i32);
    let count = if high < SHORT { 1 } else { ((f64::from(end - start) / SHORT) as i32).clamp(1, 12) };
    let points: Vec<Point> = (0..=PIECES).map(|n| curve.at(n as f64 / PIECES as f64)).collect();
    let (along, beside) = (|p: Point| if across { p.0 } else { p.1 }, |p: Point| if across { p.1 } else { p.0 });
    let span = |a: f64, b: f64| (a.min(b), a.max(b));
    // Between two of its points it is at most this far from the line that
    // joins them.
    let slack = 1.;
    let mut quads = Vec::with_capacity(2 * count as usize);
    for n in 0..count {
        let (from, to) = (start + (end - start) * n / count, start + (end - start) * (n + 1) / count);
        let (first, last) = (f64::from(from) - out - slack, f64::from(to) + out + slack);
        let mut sides: Option<(f64, f64)> = None;
        for pair in points.windows(2) {
            let (least, most) = span(along(pair[0]), along(pair[1]));
            if most >= first && least <= last {
                let (low, high) = span(beside(pair[0]), beside(pair[1]));
                sides = Some(sides.map_or((low, high), |sides| (sides.0.min(low), sides.1.max(high))));
            }
        }
        let Some((low, high)) = sides else { continue };
        let (low, high) = ((low - out - slack).floor() as i32, (high + out + slack).ceil() as i32);
        let (corner, size) = if across { ([from, low], [to - from, high - low]) } else { ([low, from], [high - low, to - from]) };
        let eighths = |at: f64, corner: i32| ((at - f64::from(corner)) * 8.).round().clamp(i16::MIN.into(), i16::MAX.into()) as i16 as u16;
        let pair = |(x, y): Point| [eighths(x, corner[0]), eighths(y, corner[1])];
        let word = |[x, y]: [u16; 2]| (u32::from(x) | u32::from(y) << 16) as i32;
        quads.extend([
            Quad { position: corner, size: size.map(|side| side.clamp(0, u16::MAX.into()) as u16), atlas: pair(curve.from), color: u32::from_le_bytes(color), kind: CURVE | ((pen * 8.).round() as u32) << 8 },
            Quad { position: [word(pair(curve.out)), word(pair(curve.into))], size: pair(curve.to), atlas: [0, 0], color: 0, kind: POINTS },
        ]);
    }
    quads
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

#[cfg(test)]
mod grid_tests {
    use super::Grid;
    use super::super::curve::Curve;

    /// A curve's points come out of its two quads as the shaders take them
    /// out, no more than a sixteenth of a pixel from where they were; of its
    /// boxes no two share a pixel, and they hold every one its pen covers.
    #[test]
    fn a_curve_is_told_to_the_shaders_whole_in_boxes_that_do_not_meet() {
        let down = Curve { from: (120.5, 300.), out: (120.5, 460.), into: (1801., 420.), to: (1801., 610.) };
        let over = Curve { from: (90., 88.), out: (90., 10.), into: (700., 10.), to: (700., 88.) };
        for (curve, pen) in [(down, 2.), (down, 4.), (over, 3.), (over, 20.), (Curve::line((40., 10.), (40., 190.)), 4.), (Curve::line((10., 10.), (17., 12.)), 4.)] {
            let quads = super::curve_quads(&curve, pen, [1, 2, 3, 4]);
            let mut boxes = Vec::new();
            for pair in quads.chunks(2) {
                let [first, rest] = pair else { panic!("{} quads", quads.len()) };
                assert_eq!((first.kind & 255, rest.kind, f64::from(first.kind >> 8) / 8.), (super::CURVE, super::POINTS, pen));
                let short = |n: u16| f64::from(n as i16) / 8.;
                let point = |[x, y]: [u16; 2]| (short(x) + f64::from(first.position[0]), short(y) + f64::from(first.position[1]));
                let packed = |word: i32| point([word as u32 as u16, (word as u32 >> 16) as u16]);
                let told = [point(first.atlas), packed(rest.position[0]), packed(rest.position[1]), point(rest.size)];
                for (told, real) in told.into_iter().zip([curve.from, curve.out, curve.into, curve.to]) {
                    assert!((told.0 - real.0).abs() <= 1. / 16. && (told.1 - real.1).abs() <= 1. / 16., "{told:?} {real:?}");
                }
                let [x, y] = first.position;
                boxes.push((x, y, x + i32::from(first.size[0]), y + i32::from(first.size[1])));
            }
            for (n, a) in boxes.iter().enumerate() {
                for b in &boxes[n + 1..] {
                    assert!(a.2 <= b.0 || b.2 <= a.0 || a.3 <= b.1 || b.3 <= a.1, "{a:?} {b:?}");
                }
            }
            for step in 0..=2000 {
                let (x, y) = curve.at(f64::from(step) / 2000.);
                let far = pen as i32 / 2 + 2;
                for (dx, dy) in (-far..=far).flat_map(|dx| (-far..=far).map(move |dy| (dx, dy))) {
                    let pixel = (x.floor() as i32 + dx, y.floor() as i32 + dy);
                    if curve.covers(pixel, pen) > 0. {
                        assert!(boxes.iter().any(|b| pixel.0 >= b.0 && pixel.0 < b.2 && pixel.1 >= b.1 && pixel.1 < b.3), "{pixel:?} of {curve:?}");
                    }
                }
            }
            let painted: i64 = boxes.iter().map(|b| i64::from(b.2 - b.0) * i64::from(b.3 - b.1)).sum();
            // A thin line of a long way leaves most of its frame alone.
            let ((left, top), (right, bottom)) = curve.bounds();
            assert!(boxes.len() == 1 || pen > 4. || (painted as f64) < (right - left) * (bottom - top) * 0.55, "{painted} pixels of {curve:?}");
        }
    }

    #[test]
    fn ink_pointer_and_cursor_use_the_same_fractional_cells() {
        for (room, size) in [
            ((385, 712), (164, 57)),
            ((1536, 964), (45, 27)),
            ((340, 216), (80, 24)),
            ((7, 3), (1024, 512)),
        ] {
            let grid = Grid::fit((13, 17), room, (10, 21), size);
            let (right, bottom) = (grid.x(size.0.into()), grid.y(size.1.into()));
            assert!(right <= 13 + room.0 as i32 && bottom <= 17 + room.1 as i32);
            for x in grid.x(0)..right {
                let (col, _) = grid.cell_at(x.into(), 0.0);
                assert!(
                    grid.x(col.into()) <= x && x < grid.x(usize::from(col) + 1),
                    "{room:?} x={x} col={col}"
                );
            }
            for y in grid.y(0)..bottom {
                let (_, row) = grid.cell_at(0.0, y.into());
                assert!(
                    grid.y(row.into()) <= y && y < grid.y(usize::from(row) + 1),
                    "{room:?} y={y} row={row}"
                );
            }
            assert_eq!(grid.pixel_at(-999.0, -999.0, (9, 18)), (0, 0));
            assert_eq!(
                grid.pixel_at(5000.0, 5000.0, (9, 18)),
                (u32::from(size.0) * 9 - 1, u32::from(size.1) * 18 - 1)
            );
        }
    }

    #[test]
    fn what_lies_over_the_foot_leaves_whole_rows_above_it() {
        for (room, size) in [((410, 501), (45, 27)), ((385, 712), (164, 57)), ((340, 216), (80, 24))] {
            let grid = Grid::fit((13, 17), room, (9, 18), size);
            let tops: Vec<i32> = (0..=usize::from(size.1)).map(|row| grid.y(row)).collect();
            for y in 0..17 + room.1 as i32 {
                let from = grid.whole_over(y);
                let cut = tops.windows(2).find(|row| row[0] < y && y < row[1]);
                assert_eq!(from, cut.map_or(y, |row| row[0]), "{room:?} y={y}");
            }
        }
    }

    #[test]
    fn a_natural_grid_keeps_its_exact_font_and_never_moves_to_center_leftover_pixels() {
        let grid = Grid::fit((7, 11), (410, 501), (9, 18), (45, 27));
        assert_eq!((grid.x(0), grid.y(0)), (7, 11));
        assert_eq!(
            grid.cursor(vt::Cursor { col: 44, row: 26 }),
            (403, 479, 9, 18)
        );
    }
}
