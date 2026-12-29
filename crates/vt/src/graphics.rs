//! Images programs send by the kitty graphics protocol: commands in an APC
//! that begins with `G`, `ESC _ G <key>=<value>,… ; <base64> ESC \`. A
//! screen keeps what they send, bounded, and the places they put it, and
//! answers as kitty does. Nothing here keeps time: what came first is
//! counted, so that two screens fed the same bytes hold the same.
//!
//! What each key means, its default, and how kitty and Ghostty differ, is in
//! the research note on the protocol; the choices here are noted where
//! they are made.

use crate::{
    held::{Held, Piece},
    inflate::inflate,
};
use std::collections::{BTreeMap, HashMap};

/// The most bytes of pixels a screen keeps, counted four a pixel as a
/// window draws them: kitty keeps 320 MB; this is some five full screens
/// of a window of 2200 by 1400 pixels.
pub const IMAGE_BYTES: usize = 64 << 20;

/// The most images and places a screen keeps, whatever their bytes: yazi
/// puts one place a cell of its preview.
pub const IMAGES_MAX: usize = 1024;
pub const PLACES_MAX: usize = 16384;

/// The largest width and height of an image, as kitty and Ghostty allow.
pub const SIDE_MAX: u32 = 10_000;

/// What opens each record a snapshot writes of a screen's images, in an
/// APC as the size of cells is: an image, a piece of its data, a place,
/// a box placeholders show an image in, and the count. Private to this engine, which other terminals ignore.
const IMAGE_RECORD: &[u8] = b"moonship:image=";
const DATA_RECORD: &[u8] = b"moonship:data;";
const PLACE_RECORD: &[u8] = b"moonship:place=";
const BOX_RECORD: &[u8] = b"moonship:box=";
const CLOCK_RECORD: &[u8] = b"moonship:clock=";

/// The most bytes of data one record or chunk a snapshot writes carries:
/// their base64 is well within what a string may hold.
const PIECE: usize = 512 << 10;

/// Past every number a record may give: no count reaches it in any
/// screen's life, so a record a program writes cannot bring the count to
/// the end of its range, nor a row past what adding to it allows.
const NUMBER_END: i64 = 1 << 62;

/// A command, as its control data and payload give it; every key's default
/// is kitty's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Command {
    pub action: u8,
    pub quiet: u32,
    pub format: u32,
    pub medium: u8,
    pub compressed: bool,
    /// The image's width and height in pixels, `s` and `v`.
    pub width: u32,
    pub height: u32,
    /// The size of the data once inflated, `S`; its offset in a file, `O`.
    pub size: u32,
    pub more: bool,
    pub id: u32,
    pub number: u32,
    pub placement: u32,
    /// `N=1`: an image to forget first.
    pub transient: bool,
    /// The part of the image shown: `x`, `y`, `w`, `h`.
    pub source: [u32; 4],
    /// Pixels into the first cell, `X` and `Y`.
    pub offset: (u32, u32),
    /// Columns and rows to fit the image in, `c` and `r`.
    pub cells: (u32, u32),
    /// `C=1`: the cursor stays.
    pub stay: bool,
    /// `U=1`: shown where the program prints placeholders.
    pub virtual_place: bool,
    /// `P`, `Q`: relative to another place: refused here.
    pub parent: u32,
    pub z: i32,
    pub delete: u8,
    pub feature: u8,
    pub payload: Vec<u8>,
}

impl Default for Command {
    fn default() -> Self {
        Command {
            action: b't',
            quiet: 0,
            format: 32,
            medium: b'd',
            compressed: false,
            width: 0,
            height: 0,
            size: 0,
            more: false,
            id: 0,
            number: 0,
            placement: 0,
            transient: false,
            source: [0; 4],
            offset: (0, 0),
            cells: (0, 0),
            stay: false,
            virtual_place: false,
            parent: 0,
            z: 0,
            delete: b'a',
            feature: 0,
            payload: Vec::new(),
        }
    }
}

impl Command {
    /// The keys that give this command, as `parse` reads them: each that is
    /// not its default.
    fn keys(&self) -> String {
        let d = Command::default();
        let mut keys: Vec<String> = Vec::new();
        let letters = [(b'a', self.action, d.action), (b't', self.medium, d.medium), (b'd', self.delete, d.delete), (b'e', self.feature, d.feature)];
        for (key, value, default) in letters {
            if value != default {
                keys.push(format!("{}={}", char::from(key), char::from(value)));
            }
        }
        let [x, y, w, h] = self.source;
        let numbers = [
            ('q', self.quiet, d.quiet),
            ('f', self.format, d.format),
            ('s', self.width, 0),
            ('v', self.height, 0),
            ('S', self.size, 0),
            ('m', u32::from(self.more), 0),
            ('i', self.id, 0),
            ('I', self.number, 0),
            ('p', self.placement, 0),
            ('N', u32::from(self.transient), 0),
            ('x', x, 0),
            ('y', y, 0),
            ('w', w, 0),
            ('h', h, 0),
            ('X', self.offset.0, 0),
            ('Y', self.offset.1, 0),
            ('c', self.cells.0, 0),
            ('r', self.cells.1, 0),
            ('C', u32::from(self.stay), 0),
            ('U', u32::from(self.virtual_place), 0),
            ('P', self.parent, 0),
        ];
        keys.extend(numbers.iter().filter(|(_, value, default)| value != default).map(|(key, value, _)| format!("{key}={value}")));
        if self.compressed {
            keys.push("o=z".into());
        }
        if self.z != 0 {
            keys.push(format!("z={}", self.z));
        }
        keys.join(",")
    }
}

/// A command from what follows the `G`, if it is one: keys that are single
/// letters with values of their kind, then the payload in base64, padded or
/// not. A key no version knows is let go, so that a newer program is
/// understood as far as this one can, as Ghostty does; anything else that
/// is not as kitty writes it drops the command, unanswered.
pub(crate) fn parse(data: &[u8]) -> Option<Command> {
    let (control, payload) = match data.iter().position(|&b| b == b';') {
        Some(at) => (&data[..at], &data[at + 1..]),
        None => (data, &data[data.len()..]),
    };
    let mut command = Command { payload: crate::base64(payload)?, ..Command::default() };
    // A comma may end the keys, as kitty takes it, and nothing else.
    let control = control.strip_suffix(b",").unwrap_or(control);
    if control.is_empty() {
        return Some(command);
    }
    for pair in control.split(|&b| b == b',') {
        let [key, b'=', value @ ..] = pair else { return None };
        let character = || match value {
            [c] => Some(*c),
            _ => None,
        };
        let unsigned = || (1..=10).contains(&value.len()).then(|| std::str::from_utf8(value).ok()?.parse::<u32>().ok()).flatten();
        let signed = || std::str::from_utf8(value).ok().filter(|v| !v.is_empty() && !v.starts_with('+'))?.parse::<i32>().ok();
        let c = &mut command;
        match key {
            b'a' => c.action = character().filter(|a| b"tTqpdfac".contains(a))?,
            b'd' => c.delete = character().filter(|d| b"aAcCfFiInNpPqQrRxXyYzZ".contains(d))?,
            b't' => c.medium = character().filter(|t| b"dfst".contains(t))?,
            b'o' => c.compressed = character().filter(|&o| o == b'z').is_some().then_some(true)?,
            b'e' => c.feature = character().filter(u8::is_ascii_alphabetic)?,
            b'q' => c.quiet = unsigned()?,
            b'f' => c.format = unsigned()?,
            b's' => c.width = unsigned()?,
            b'v' => c.height = unsigned()?,
            b'S' => c.size = unsigned()?,
            b'm' => c.more = unsigned()? == 1,
            b'i' => c.id = unsigned()?,
            b'I' => c.number = unsigned()?,
            b'p' => c.placement = unsigned()?,
            b'N' => c.transient = unsigned()? == 1,
            b'x' => c.source[0] = unsigned()?,
            b'y' => c.source[1] = unsigned()?,
            b'w' => c.source[2] = unsigned()?,
            b'h' => c.source[3] = unsigned()?,
            b'X' => c.offset.0 = unsigned()?,
            b'Y' => c.offset.1 = unsigned()?,
            b'c' => c.cells.0 = unsigned()?,
            b'r' => c.cells.1 = unsigned()?,
            b'C' => c.stay = unsigned()? == 1,
            b'U' => c.virtual_place = unsigned()? == 1,
            b'P' => c.parent = unsigned()?,
            b'O' | b'Q' => drop(unsigned()?),
            b'z' => c.z = signed()?,
            b'H' | b'V' => drop(signed()?),
            k if k.is_ascii_alphabetic() => {}
            _ => return None,
        }
    }
    Some(command)
}

/// How an image's pixels are held: as sent, inflated if they were
/// compressed, for the window to draw.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ImageFormat {
    /// Red, green and blue, three bytes a pixel.
    Rgb,
    /// And alpha, four bytes a pixel.
    Rgba,
    /// A PNG file, which the window reads.
    Png,
}

/// An image a program sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Image {
    /// What the screen numbers it by, in the order images came: an image
    /// sent anew under the same id is another.
    pub serial: u64,
    /// The program's number for it, `i`; 0 if it gave none.
    pub id: u32,
    /// `I`, the number the program asked an id for, if it did.
    pub number: u32,
    pub format: ImageFormat,
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
    transient: bool,
    /// When it was last sent or placed, counted, as kitty forgets the least
    /// used first.
    used: u64,
}

impl Image {
    /// The bytes its pixels take as a window draws them.
    fn cost(&self) -> usize {
        self.width as usize * self.height as usize * 4
    }
}

/// An image being sent in chunks.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Loading {
    /// The first chunk's keys, which govern the image, and its payload so
    /// far.
    command: Command,
    data: Vec<u8>,
}

/// An image a snapshot writes in records, its data still coming.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Restoring {
    image: Image,
    /// The bytes its data takes once whole.
    length: usize,
}

/// A place an image is put: where its top left corner is, the cells it
/// covers, the part of it shown, and how far into its first cell it starts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Placement {
    /// The image's serial.
    pub image: u64,
    /// The program's id for the place, `p`; 0 if it gave none.
    pub id: u32,
    /// Its row, counted by the rows its screen has scrolled up, so that a
    /// screen scrolling whole moves no place.
    line: i64,
    pub col: usize,
    pub cols: u32,
    pub rows: u32,
    /// `x`, `y`, `w`, `h`, within the image.
    pub source: [u32; 4],
    /// `X`, `Y`, within the first cell.
    pub offset: (u32, u32),
    /// The columns and rows it was asked to fit in, `c` and `r`: 0 for one
    /// not asked, which the image's own size makes.
    pub fit: (u32, u32),
    pub z: i32,
    /// When it was first put, counted.
    serial: u64,
}

/// A place an image is put, on the screen shown: its row may be above the
/// top, where the rest of it is still on the screen.
#[derive(Debug)]
pub struct Placed<'a> {
    pub image: &'a Image,
    pub id: u32,
    pub row: i64,
    pub col: usize,
    pub cols: u32,
    pub rows: u32,
    pub source: [u32; 4],
    pub offset: (u32, u32),
    pub fit: (u32, u32),
    pub z: i32,
    serial: u64,
}

/// A screen's images and the places they are put; and the image coming in
/// chunks, if one is.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct Images {
    images: HashMap<u64, Image>,
    placements: Vec<Placement>,
    /// The columns and rows an image is fit in where placeholders show it,
    /// `c` and `r`, by its serial and the program's id for the place: 0 for
    /// one not given, which the image's own size makes.
    boxes: BTreeMap<(u64, u32), (u32, u32)>,
    /// How many rows the screen has scrolled up, whole: a place's row is
    /// its `line` less this.
    pub scrolls: i64,
    /// The serial of each image by the program's id.
    ids: HashMap<u32, u64>,
    loading: Option<Loading>,
    /// The chunks of an animation frame, refused, are let go to the last.
    swallowing: bool,
    /// What every image kept costs, as `Image::cost` counts it.
    bytes: usize,
    /// The count everything that comes is numbered and stamped by: one for
    /// the screen, whichever of its screens is shown, never going back, so
    /// that a serial names one image for as long as the screen lasts.
    clock: u64,
    /// An image a snapshot's records bring, its data still coming.
    restoring: Option<Restoring>,
}

/// What a command was answered: none, OK, or an error, its code and what
/// went wrong.
pub(crate) type Answer = Option<Result<(), (&'static str, String)>>;

/// A command's error: its code and what went wrong.
type Error = (&'static str, String);

/// Which places a delete takes.
type Which<'a> = Box<dyn Fn(&Placement) -> bool + 'a>;

impl Images {
    /// The images of another screen of the same terminal, the alternate
    /// screen or one reset: none, counted on from these.
    pub fn after(&self) -> Images {
        Images { clock: self.clock, ..Images::default() }
    }

    /// Counts on from where `other`, the screen shown meanwhile, came to.
    pub fn count_on(&mut self, other: &Images) {
        self.clock = self.clock.max(other.clock);
    }

    /// Every image, in the order they came.
    pub fn images(&self) -> Vec<&Image> {
        let mut images: Vec<&Image> = self.images.values().collect();
        images.sort_by_key(|image| image.serial);
        images
    }

    /// About how many bytes a snapshot writes their data in.
    pub fn written(&self) -> usize {
        self.images.values().map(|image| image.data.len().div_ceil(3) * 4).sum()
    }

    fn tick(&mut self) -> u64 {
        self.clock += 1;
        self.clock
    }

    /// Takes in a transmission, `a=t`, `a=T`, `a=q`, and its chunks: the
    /// command that governs it, which its first chunk was, and once it is
    /// whole the image kept, if it is, or why not; and the reply, if any.
    pub fn transmit(&mut self, command: Command) -> (Command, Result<Option<u64>, Error>, Option<Vec<u8>>) {
        // A direct transmission while one is coming in chunks is its next
        // chunk, whatever its other keys say; its `q` is the one answered,
        // if it gives one: a chunk without keeps the first chunk's, as kitty
        // and Ghostty keep it.
        let (first, data) = match self.loading.take() {
            Some(Loading { command: mut first, mut data }) => {
                data.extend_from_slice(&command.payload);
                if command.quiet != 0 {
                    first.quiet = command.quiet;
                }
                first.more = command.more;
                (first, data)
            }
            None => {
                let data = command.payload.clone();
                (Command { payload: Vec::new(), ..command }, data)
            }
        };
        // Not one byte more than a screen keeps, however it comes.
        if data.len() > IMAGE_BYTES {
            let error = ("ENOMEM", "the image is larger than a screen keeps".to_owned());
            let reply = answer(&first, first.id, Err(error.clone()));
            return (first, Err(error), reply);
        }
        if first.more {
            self.loading = Some(Loading { command: first.clone(), data });
            return (first, Ok(None), None);
        }
        let image = match self.image(&first, data) {
            Ok(image) => image,
            Err(error) => {
                let reply = answer(&first, first.id, Err(error.clone()));
                return (first, Err(error), reply);
            }
        };
        // A query checks the image, and keeps nothing, nor puts an image of
        // its id out of the way.
        if first.action == b'q' {
            let reply = answer(&first, first.id, Ok(()));
            return (first, Ok(None), reply);
        }
        let serial = self.keep(image);
        let id = self.images.get(&serial).map_or(0, |image| image.id);
        let reply = reply(&first, id, Some(Ok(())));
        (first, Ok(Some(serial)), reply)
    }

    /// Whether to let a command go as a chunk of a refused animation frame,
    /// and whether this one starts such chunks.
    pub fn swallow(&mut self, command: &Command) -> bool {
        if self.swallowing {
            self.swallowing = command.more;
            return true;
        }
        if command.action == b'f' && command.more {
            self.swallowing = true;
        }
        false
    }

    /// The image a transmission sent, checked: its format, its size, its
    /// pixels all there, inflated if they were compressed; or why not.
    fn image(&mut self, command: &Command, data: Vec<u8>) -> Result<Image, Error> {
        if command.medium != b'd' {
            return Err(("EINVAL", "only data sent directly is read".into()));
        }
        if command.id != 0 && command.number != 0 {
            return Err(("EINVAL", "an image id and an image number are not both given".into()));
        }
        let format = match command.format {
            24 => ImageFormat::Rgb,
            0 | 32 => ImageFormat::Rgba,
            100 => ImageFormat::Png,
            other => return Err(("EINVAL", format!("format {other} is not read"))),
        };
        // The bytes the pixels take as sent, or for a PNG what it may take
        // at most; trusted no further than a screen keeps.
        let (width, height) = (command.width, command.height);
        let expected = match format {
            ImageFormat::Rgb | ImageFormat::Rgba => {
                if width == 0 || height == 0 {
                    return Err(("EINVAL", "zero width or height".into()));
                }
                if width > SIDE_MAX || height > SIDE_MAX {
                    return Err(("EINVAL", "image too large".into()));
                }
                width as usize * height as usize * if format == ImageFormat::Rgb { 3 } else { 4 }
            }
            ImageFormat::Png => IMAGE_BYTES,
        };
        if expected > IMAGE_BYTES {
            return Err(("ENOMEM", "the image is larger than a screen keeps".into()));
        }
        let data = match command.compressed {
            true => inflate(&data, expected).ok_or(("EINVAL", "the compressed data does not inflate".to_owned()))?,
            false => data,
        };
        let (width, height) = match format {
            ImageFormat::Png => png_size(&data).ok_or(("EBADPNG", "not a PNG image".to_owned()))?,
            _ => (width, height),
        };
        if width == 0 || height == 0 || width > SIDE_MAX || height > SIDE_MAX {
            return Err(("EINVAL", "the image's size is not allowed".into()));
        }
        if format != ImageFormat::Png && data.len() < expected {
            return Err(("ENODATA", format!("Insufficient image data: {} < {expected}", data.len())));
        }
        if format != ImageFormat::Png && data.len() > expected {
            return Err(("EINVAL", format!("image data: {} bytes for {expected}", data.len())));
        }
        let image = Image { serial: 0, id: command.id, number: command.number, format, width, height, data, transient: command.transient, used: 0 };
        if image.cost() > IMAGE_BYTES {
            return Err(("ENOMEM", "the image is larger than a screen keeps".into()));
        }
        Ok(image)
    }

    /// Keeps an image: under its id, in place of one there; under a new id
    /// if it came by number, the lowest one free; forgetting others first
    /// when the screen keeps too many. Its serial.
    fn keep(&mut self, mut image: Image) -> u64 {
        if image.number != 0 {
            image.id = (1..).find(|id| !self.ids.contains_key(id)).unwrap_or(u32::MAX);
        }
        if image.id != 0
            && let Some(serial) = self.ids.remove(&image.id)
        {
            self.forget(serial);
        }
        self.make_room(image.cost());
        image.serial = self.tick();
        image.used = image.serial;
        self.bytes += image.cost();
        if image.id != 0 {
            self.ids.insert(image.id, image.serial);
        }
        let serial = image.serial;
        self.images.insert(serial, image);
        serial
    }

    /// Forgets images until `cost` more fits and one more is kept: as
    /// Ghostty does, those placed nowhere first, transient ones before the
    /// rest, then the least used; the place of an image is not known here,
    /// so all are taken as placed.
    fn make_room(&mut self, cost: usize) {
        while !self.images.is_empty() && (self.bytes + cost > IMAGE_BYTES || self.images.len() >= IMAGES_MAX) {
            let Some(oldest) = self.images.values().min_by_key(|image| (!image.transient, image.used, image.serial)).map(|image| image.serial) else { return };
            self.forget(oldest);
        }
    }

    fn forget(&mut self, serial: u64) {
        if let Some(image) = self.images.remove(&serial) {
            self.bytes -= image.cost();
            if self.ids.get(&image.id) == Some(&serial) {
                self.ids.remove(&image.id);
            }
            self.placements.retain(|p| p.image != serial);
            self.boxes.retain(|&(image, _), _| image != serial);
        }
    }

    /// Whether the image is put anywhere, or may be shown by placeholders.
    fn placed(&self, serial: u64) -> bool {
        self.boxes.range((serial, 0)..=(serial, u32::MAX)).next().is_some() || self.placements.iter().any(|p| p.image == serial)
    }

    /// The image a command names: by its id, or the newest with its
    /// number.
    pub fn named(&self, command: &Command) -> Option<u64> {
        match (command.id, command.number) {
            (0, 0) => None,
            (0, number) => self.images.values().filter(|image| image.number == number).max_by_key(|image| image.serial).map(|image| image.serial),
            (id, _) => self.ids.get(&id).copied(),
        }
    }

    pub fn id_of(&self, serial: u64) -> u32 {
        self.images.get(&serial).map_or(0, |image| image.id)
    }

    /// Puts image `serial` at `(row, col)` as `command` asks: the cells it
    /// covers, which the cursor moves past, or why it cannot be put. Placed
    /// again under its id, a place moves.
    pub fn place(&mut self, serial: u64, command: &Command, (row, col): (usize, usize), cell: Option<(u16, u16)>) -> Result<(u32, u32), Error> {
        let Some(image) = self.images.get_mut(&serial) else { return Err(("ENOENT", "no such image".into())) };
        // Relative to another place, which none is here: refused, rather
        // than drawn where it does not belong.
        if command.parent != 0 {
            return Err(("EINVAL", "relative placements are not supported".into()));
        }
        // Shown where the program prints placeholders, wherever that is.
        if command.virtual_place {
            self.clock += 1;
            image.used = self.clock;
            if self.boxes.len() >= PLACES_MAX {
                self.boxes.pop_first();
            }
            self.boxes.insert((serial, command.placement), command.cells);
            return Ok((0, 0));
        }
        let Some([x, y, width, height]) = shown(image, command.source) else { return Err(("EINVAL", "nothing of the image is shown".into())) };
        // The cells it covers: as many as its pixels take, or as many as
        // asked, with the other as the image's proportions make it; both,
        // and it is stretched, as kitty and Ghostty do. Without the size of
        // cells, only both.
        let (c, r) = command.cells;
        let (cols, rows, offset) = match (cell, c, r) {
            (_, 1.., 1..) => (c, r, cell.map_or((0, 0), |(cw, ch)| (command.offset.0.min(u32::from(cw) - 1), command.offset.1.min(u32::from(ch) - 1)))),
            (None, ..) => return Err(("EINVAL", "the size of cells is not known".into())),
            (Some((cw, ch)), ..) => {
                let (cw, ch) = (u64::from(cw), u64::from(ch));
                let (dx, dy) = (u64::from(command.offset.0).min(cw - 1), u64::from(command.offset.1).min(ch - 1));
                let (sw, sh) = (u64::from(width), u64::from(height));
                let (cols, rows) = match (c, r) {
                    (0, 0) => ((sw + dx).div_ceil(cw), (sh + dy).div_ceil(ch)),
                    (c, 0) => (u64::from(c), ((u64::from(c) * cw + dx) * sh).div_ceil(sw * ch)),
                    (_, r) => (((u64::from(r) * ch + dy) * sw).div_ceil(sh * cw), u64::from(r)),
                };
                (u32::try_from(cols).unwrap_or(u32::MAX), u32::try_from(rows).unwrap_or(u32::MAX), (dx as u32, dy as u32))
            }
        };
        self.clock += 1;
        image.used = self.clock;
        let placement = Placement { image: serial, id: command.placement, line: self.scrolls + row as i64, col, cols, rows, source: [x, y, width, height], offset, fit: command.cells, z: command.z, serial: self.clock };
        // A place given an id, of an image with one, moves when put again.
        let again = (command.placement != 0 && image.id != 0).then(|| self.placements.iter().position(|p| p.image == serial && p.id == command.placement)).flatten();
        match again {
            Some(at) => self.placements[at] = Placement { serial: self.placements[at].serial, ..placement },
            None => {
                if self.placements.len() >= PLACES_MAX {
                    self.placements.remove(0);
                }
                self.placements.push(placement);
            }
        }
        Ok((cols, rows))
    }

    /// Every place on `rows` rows from row `first` of the screen, which is
    /// above its top if negative, in the order they are drawn: by z, then
    /// by image id, then as they came. Rows count from `first`.
    pub fn placements(&self, first: i64, rows: usize) -> Vec<Placed<'_>> {
        let mut placed: Vec<Placed> = self
            .placements
            .iter()
            .filter_map(|p| {
                let row = p.line - self.scrolls - first;
                let image = self.images.get(&p.image)?;
                let placed = Placed { image, id: p.id, row, col: p.col, cols: p.cols, rows: p.rows, source: p.source, offset: p.offset, fit: p.fit, z: p.z, serial: p.serial };
                (row + i64::from(p.rows) > 0 && row < rows as i64).then_some(placed)
            })
            .collect();
        placed.sort_by_key(|p| (p.z, p.image.id, p.serial));
        placed
    }

    /// What of the images placeholders show on `pieces` of a screen, whose
    /// cells are of `cell` pixels: those kept, and sent with a box.
    pub fn held(&self, pieces: &[Piece], cell: Option<(u16, u16)>) -> Vec<Held<'_>> {
        // As big as its pixels where no box was said, as kitty has it.
        let (cw, ch) = cell.map_or((8, 16), |(w, h)| (u32::from(w).max(1), u32::from(h).max(1)));
        let shown = |piece: &Piece| {
            let image = self.images.get(self.ids.get(&piece.image)?)?;
            // Any place of the image, unless one is named: the first of
            // those with an id, or the one without.
            let places = |from: u32| self.boxes.range((image.serial, from)..=(image.serial, u32::MAX)).next();
            let (_, &(c, r)) = match piece.place {
                0 => places(1).or_else(|| places(0))?,
                id => self.boxes.get_key_value(&(image.serial, id))?,
            };
            let fit = (if c == 0 { image.width.div_ceil(cw) } else { c }, if r == 0 { image.height.div_ceil(ch) } else { r });
            Some(Held { image, row: piece.row, col: piece.col, rows: piece.rows, cols: piece.cols, fit, at: piece.at })
        };
        pieces.iter().filter_map(shown).collect()
    }

    /// Whether any image may be shown by placeholders.
    pub fn boxed(&self) -> bool {
        !self.boxes.is_empty()
    }

    /// Moves the places put on rows `top..=bottom` by `by` rows, as a region
    /// of the screen scrolls; those it moves out of them go, as their text
    /// does, but for those it moves above the top `into_history`, as the
    /// rows of a region from the top go there.
    pub fn moved(&mut self, (top, bottom): (usize, usize), by: i64, into_history: bool) {
        let (top, bottom, scrolls) = (top as i64, bottom as i64, self.scrolls);
        self.placements.retain_mut(|p| {
            let row = p.line - scrolls;
            if row < top || row > bottom {
                return true;
            }
            p.line += by;
            (top..=bottom).contains(&(row + by)) || into_history && row + by < top
        });
    }

    /// Forgets the places with any of their rows on a screen of `rows`
    /// rows, as clearing it does; the images stay, to be put again.
    pub fn clear_shown(&mut self, rows: usize) {
        let scrolls = self.scrolls;
        self.placements.retain(|p| {
            let row = p.line - scrolls;
            row + i64::from(p.rows) <= 0 || row >= rows as i64
        });
    }

    /// Forgets the places put on row `rows` or below, which a screen made
    /// shorter no longer has.
    pub fn cut_below(&mut self, rows: usize) {
        let scrolls = self.scrolls;
        self.placements.retain(|p| p.line - scrolls < rows as i64);
    }

    /// Where each place put on a screen of `rows` rows is, as row and
    /// column, by its index: what laying the screen's lines out anew moves.
    pub fn anchors(&self, rows: usize) -> Vec<(usize, (i64, usize))> {
        let scrolls = self.scrolls;
        self.placements.iter().enumerate().map(|(i, p)| (i, (p.line - scrolls, p.col))).filter(|&(_, (row, _))| row < rows as i64).collect()
    }

    /// Moves each place to where its anchor went, as `anchors` gave them,
    /// a row above the top in the history; the rest go, off the screen and
    /// the history laid out anew.
    pub fn anchored(&mut self, moved: &[(usize, (i64, usize))]) {
        let scrolls = self.scrolls;
        let mut kept = Vec::with_capacity(moved.len());
        for &(i, (row, col)) in moved {
            if let Some(p) = self.placements.get(i) {
                kept.push(Placement { line: scrolls + row, col, ..p.clone() });
            }
        }
        // As they were, so that the oldest goes first past the most kept.
        kept.sort_by_key(|p| p.serial);
        self.placements = kept;
    }

    /// A delete, `a=d`, on a screen of `rows` rows with the cursor at
    /// `cursor`: the places `d` names go; in capitals, the images they were
    /// of too, once they have none left, and with `I`, `N`, `R` and `F`
    /// images never put. Cells count from 1; one at 0 names none.
    pub fn delete(&mut self, command: &Command, cursor: (usize, usize), rows: usize, above: usize) {
        self.abort();
        let (scrolls, [x, y, ..], z) = (self.scrolls, command.source, command.z);
        let covers = |p: &Placement, row: Option<i64>, col: Option<usize>| {
            let top = p.line - scrolls;
            row.is_none_or(|row| (top..top + i64::from(p.rows)).contains(&row)) && col.is_none_or(|col| (p.col..p.col + p.cols as usize).contains(&col))
        };
        let cell = (x > 0 && y > 0).then(|| (i64::from(y) - 1, x as usize - 1));
        let named = self.named(command);
        // The images the delete names, whose places all go; or the places.
        let (images, which): (Vec<u64>, Which<'_>) = match command.delete.to_ascii_lowercase() {
            b'i' | b'n' | b'f' => {
                let image = named.into_iter().collect();
                let place = command.placement;
                (image, Box::new(move |p: &Placement| Some(p.image) == named && (place == 0 || p.id == place)))
            }
            b'r' => {
                let range = x..=y;
                let ids: Vec<u64> = self.images.values().filter(|image| image.id != 0 && range.contains(&image.id)).map(|image| image.serial).collect();
                let set = ids.clone();
                (ids, Box::new(move |p: &Placement| set.contains(&p.image)))
            }
            b'c' => (Vec::new(), Box::new(move |p: &Placement| covers(p, Some(cursor.0 as i64), Some(cursor.1)))),
            b'p' => (Vec::new(), Box::new(move |p: &Placement| cell.is_some_and(|(row, col)| covers(p, Some(row), Some(col))))),
            b'q' => (Vec::new(), Box::new(move |p: &Placement| p.z == z && cell.is_some_and(|(row, col)| covers(p, Some(row), Some(col))))),
            b'x' => (Vec::new(), Box::new(move |p: &Placement| x > 0 && covers(p, None, Some(x as usize - 1)))),
            b'y' => (Vec::new(), Box::new(move |p: &Placement| y > 0 && covers(p, Some(i64::from(y) - 1), None))),
            b'z' => (Vec::new(), Box::new(move |p: &Placement| p.z == z)),
            _ => (Vec::new(), Box::new(move |p: &Placement| (0..rows as i64).any(|row| covers(p, Some(row), None)))),
        };
        // Frames: an image has none past its first, so `f` deletes nothing.
        if command.delete == b'f' {
            return;
        }
        let mut touched: Vec<u64> = self.placements.iter().filter(|p| which(p)).map(|p| p.image).collect();
        self.placements.retain(|p| !which(p));
        // Those placeholders show go by the image alone, as kitty has it:
        // where they are shown is the text's matter.
        let place = if command.delete.eq_ignore_ascii_case(&b'r') { 0 } else { command.placement };
        self.boxes.retain(|&(image, id), _| {
            let goes = images.contains(&image) && (place == 0 || id == place);
            if goes {
                touched.push(image);
            }
            !goes
        });
        if command.delete.is_ascii_uppercase() {
            // Images never put go with a delete by image, unless it named one
            // place that was not there.
            let unplaced = matches!(command.delete, b'I' | b'N' | b'F') && command.placement == 0 || command.delete == b'R';
            if unplaced || command.delete == b'F' {
                touched.extend(&images);
            }
            touched.sort_unstable();
            touched.dedup();
            for serial in touched {
                if !self.placed(serial) || command.delete == b'F' {
                    self.forget(serial);
                }
            }
        }
        self.prune(above);
    }

    /// Forgets the places wholly above the `above` rows over the screen's
    /// top its history keeps, and the images with no id left with no
    /// place, as kitty does.
    pub fn prune(&mut self, above: usize) {
        let scrolls = self.scrolls;
        self.placements.retain(|p| p.line - scrolls + i64::from(p.rows) > -(above as i64));
        let unplaced: Vec<u64> = self.images.values().filter(|image| image.id == 0 && !self.placements.iter().any(|p| p.image == image.serial)).map(|image| image.serial).collect();
        for serial in unplaced {
            self.forget(serial);
        }
    }

    /// Writes what a snapshot carries of these images, as commands and
    /// records that bring a new screen's to the same. With `room` for all
    /// there is, `usize::MAX`, all of it: an image coming in chunks, its
    /// chunks so far; every image, with its numbers; every place, by its row
    /// from the top, which may be above it; the count; an image of records
    /// still coming. With less, the last images put somewhere whose data
    /// fits in so many bytes, their places and the count, and the rest of an
    /// image coming in chunks let go: a snapshot for a Keeper is to stay
    /// small.
    pub fn write(&self, out: &mut Vec<u8>, room: usize) {
        let pixels = room == usize::MAX;
        let mut left = room;
        let mut images = self.images();
        if !pixels {
            images.reverse();
            images.retain(|image| {
                let fits = image.data.len() <= left && self.placed(image.serial);
                if fits {
                    left -= image.data.len();
                }
                fits
            });
            images.reverse();
        }
        let kept: Vec<u64> = images.iter().map(|image| image.serial).collect();
        let kept = |image: u64| kept.binary_search(&image).is_ok();
        // Commands first, while the new screen holds no image: each prunes.
        if pixels && let Some(Loading { command, data }) = &self.loading {
            let mut pieces = data.chunks(PIECE);
            out.extend_from_slice(format!("\x1b_G{};", command.keys()).as_bytes());
            crate::write_base64(out, pieces.next().unwrap_or_default());
            out.extend_from_slice(b"\x1b\\");
            for piece in pieces {
                out.extend_from_slice(format!("\x1b_Gm=1,q={};", command.quiet).as_bytes());
                crate::write_base64(out, piece);
                out.extend_from_slice(b"\x1b\\");
            }
        }
        if self.swallowing || !pixels && self.loading.is_some() {
            out.extend_from_slice(b"\x1b_Ga=f,m=1\x1b\\");
        }
        for image in images {
            write_image(out, image, image.data.len());
        }
        for p in self.placements.iter().filter(|p| kept(p.image)) {
            let [x, y, w, h] = p.source;
            let row = p.line - self.scrolls;
            out.extend_from_slice(b"\x1b_");
            out.extend_from_slice(PLACE_RECORD);
            let fields = format!("{},{},{row},{},{},{},{x},{y},{w},{h},{},{},{},{},{},{}", p.image, p.id, p.col, p.cols, p.rows, p.offset.0, p.offset.1, p.fit.0, p.fit.1, p.z, p.serial);
            out.extend_from_slice(fields.as_bytes());
            out.extend_from_slice(b"\x1b\\");
        }
        for (&(image, id), &(c, r)) in self.boxes.iter().filter(|&(&(image, _), _)| kept(image)) {
            out.extend_from_slice(b"\x1b_");
            out.extend_from_slice(BOX_RECORD);
            out.extend_from_slice(format!("{image},{id},{c},{r}\x1b\\").as_bytes());
        }
        if self.clock > 0 {
            out.extend_from_slice(b"\x1b_");
            out.extend_from_slice(CLOCK_RECORD);
            out.extend_from_slice(format!("{}\x1b\\", self.clock).as_bytes());
        }
        if pixels && let Some(Restoring { image, length }) = &self.restoring {
            write_image(out, image, *length);
        }
    }

    /// Takes in a record a snapshot wrote, the APC's text. A program may
    /// write one too: it is held to what sending and placing an image
    /// guarantee, and let go if it falls short.
    pub fn record(&mut self, record: &[u8]) {
        if let Some(fields) = record.strip_prefix(IMAGE_RECORD) {
            self.restoring = numbers(fields).and_then(Self::image_record);
        } else if let Some(text) = record.strip_prefix(DATA_RECORD) {
            let Some(restoring) = self.restoring.as_mut() else { return };
            match crate::base64(text) {
                Some(piece) if restoring.image.data.len() + piece.len() <= restoring.length => restoring.image.data.extend_from_slice(&piece),
                _ => self.restoring = None,
            }
            if self.restoring.as_ref().is_some_and(|r| r.image.data.len() == r.length)
                && let Some(Restoring { image, .. }) = self.restoring.take()
            {
                self.restore(image);
            }
        } else if let Some(fields) = record.strip_prefix(PLACE_RECORD) {
            if let Some(place) = numbers(fields).and_then(|fields| self.place_record(fields)) {
                self.clock = self.clock.max(place.serial);
                if self.placements.len() >= PLACES_MAX {
                    self.placements.remove(0);
                }
                self.placements.push(place);
            }
        } else if let Some(fields) = record.strip_prefix(BOX_RECORD) {
            if let Some([image, id, c, r]) = numbers(fields)
                && let (Ok(image), Ok(id), Ok(c), Ok(r)) = (u64::try_from(image), u32::try_from(id), u32::try_from(c), u32::try_from(r))
                && self.images.contains_key(&image)
                && self.boxes.len() < PLACES_MAX
            {
                self.boxes.insert((image, id), (c, r));
            }
        } else if let Some(fields) = record.strip_prefix(CLOCK_RECORD)
            && let Some([clock]) = numbers(fields)
            && let Ok(clock) = u64::try_from(clock)
        {
            self.clock = self.clock.max(clock);
        }
    }

    /// The image an image record begins, if it is one transmission could
    /// have kept: its format read, its sides allowed, its data the size
    /// they make, its cost within what a screen keeps.
    fn image_record([serial, id, number, format, width, height, transient, used, length]: [i64; 9]) -> Option<Restoring> {
        let format = match format {
            24 => ImageFormat::Rgb,
            32 => ImageFormat::Rgba,
            100 => ImageFormat::Png,
            _ => return None,
        };
        let (serial, used, length) = (u64::try_from(serial).ok()?, u64::try_from(used).ok()?, usize::try_from(length).ok()?);
        let [id, number, width, height] = [id, number, width, height].map(|n| u32::try_from(n).ok());
        let (id, number, width, height) = (id?, number?, width?, height?);
        let transient = match transient {
            0 => false,
            1 => true,
            _ => return None,
        };
        let sides = (1..=SIDE_MAX).contains(&width) && (1..=SIDE_MAX).contains(&height);
        let size = width as usize * height as usize;
        let fits = match format {
            ImageFormat::Rgb => length == size * 3,
            ImageFormat::Rgba => length == size * 4,
            ImageFormat::Png => (24..=IMAGE_BYTES).contains(&length),
        };
        let image = Image { serial, id, number, format, width, height, data: Vec::new(), transient, used };
        (serial > 0 && sides && fits && image.cost() <= IMAGE_BYTES).then_some(Restoring { image, length })
    }

    /// Keeps an image a snapshot's records brought whole, with its numbers,
    /// as `keep` keeps one sent; unless its serial is another's, or it is
    /// a PNG its header does not make the size it says.
    fn restore(&mut self, image: Image) {
        if self.images.contains_key(&image.serial) || image.format == ImageFormat::Png && png_size(&image.data) != Some((image.width, image.height)) {
            return;
        }
        if image.id != 0
            && let Some(serial) = self.ids.remove(&image.id)
        {
            self.forget(serial);
        }
        self.make_room(image.cost());
        // Every serial and stamp the count gives from now on comes after it.
        self.clock = self.clock.max(image.serial).max(image.used);
        self.bytes += image.cost();
        if image.id != 0 {
            self.ids.insert(image.id, image.serial);
        }
        self.images.insert(image.serial, image);
    }

    /// The place a place record gives, if it is one placing could have
    /// made: of an image kept, the part of it shown within it, covering a
    /// cell or more.
    fn place_record(&self, [image, id, row, col, cols, rows, x, y, w, h, dx, dy, c, r, z, serial]: [i64; 16]) -> Option<Placement> {
        let found = self.images.get(&u64::try_from(image).ok()?)?;
        let [x, y, w, h, cols, rows, id, c, r] = [x, y, w, h, cols, rows, id, c, r].map(|n| u32::try_from(n).ok());
        let source = [x?, y?, w?, h?];
        let (cols, rows) = (cols?, rows?);
        if shown(found, source) != Some(source) || cols == 0 || rows == 0 {
            return None;
        }
        let offset = (u32::try_from(dx).ok().filter(|&n| n <= u32::from(u16::MAX))?, u32::try_from(dy).ok().filter(|&n| n <= u32::from(u16::MAX))?);
        let col = usize::try_from(col).ok().filter(|&col| col <= usize::from(u16::MAX))?;
        Some(Placement { image: found.serial, id: id?, line: self.scrolls.checked_add(row)?, col, cols, rows, source, offset, fit: (c?, r?), z: i32::try_from(z).ok()?, serial: u64::try_from(serial).ok()? })
    }

    /// Drops an image coming in chunks: any delete does.
    pub fn abort(&mut self) {
        self.loading = None;
    }

    /// Whether an image is coming in chunks.
    pub fn loading(&self) -> bool {
        self.loading.is_some()
    }
}

/// The part of `image` shown by `x`, `y`, `w`, `h`, within it, a width or
/// height of 0 reaching its edge; none if nothing of it is.
fn shown(image: &Image, [x, y, w, h]: [u32; 4]) -> Option<[u32; 4]> {
    let (x, y) = (x.min(image.width), y.min(image.height));
    let width = if w == 0 { image.width - x } else { w.min(image.width - x) };
    let height = if h == 0 { image.height - y } else { h.min(image.height - y) };
    (width > 0 && height > 0).then_some([x, y, width, height])
}

/// The numbers a record gives, separated by commas: exactly `N`, each
/// short of `NUMBER_END` either way.
fn numbers<const N: usize>(fields: &[u8]) -> Option<[i64; N]> {
    let mut numbers = [0; N];
    let mut fields = fields.split(|&b| b == b',');
    for number in &mut numbers {
        *number = std::str::from_utf8(fields.next()?).ok()?.parse::<i64>().ok().filter(|n| n.abs() < NUMBER_END)?;
    }
    fields.next().is_none().then_some(numbers)
}

/// How a record writes a format: by kitty's number for it.
fn format_number(format: ImageFormat) -> u32 {
    match format {
        ImageFormat::Rgb => 24,
        ImageFormat::Rgba => 32,
        ImageFormat::Png => 100,
    }
}

/// Writes an image's record: what it is, then its data so far, in pieces.
fn write_image(out: &mut Vec<u8>, image: &Image, length: usize) {
    let Image { serial, id, number, format, width, height, transient, used, .. } = image;
    out.extend_from_slice(b"\x1b_");
    out.extend_from_slice(IMAGE_RECORD);
    out.extend_from_slice(format!("{serial},{id},{number},{},{width},{height},{},{used},{length}\x1b\\", format_number(*format), u8::from(*transient)).as_bytes());
    for piece in image.data.chunks(PIECE) {
        out.extend_from_slice(b"\x1b_");
        out.extend_from_slice(DATA_RECORD);
        crate::write_base64(out, piece);
        out.extend_from_slice(b"\x1b\\");
    }
}

/// The answer to a transmission, if it gets one: as `reply` gives it, but
/// none to a query without an id, which kitty drops.
fn answer(command: &Command, id: u32, result: Result<(), Error>) -> Option<Vec<u8>> {
    if command.action == b'q' && command.id == 0 {
        return None;
    }
    reply(command, id, Some(result))
}

/// The width and height a PNG's header gives, if `data` begins as one.
fn png_size(data: &[u8]) -> Option<(u32, u32)> {
    const SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";
    let header = data.strip_prefix(SIGNATURE)?.get(4..16)?;
    if &header[..4] != b"IHDR" {
        return None;
    }
    let width = u32::from_be_bytes(header[4..8].try_into().ok()?);
    let height = u32::from_be_bytes(header[8..12].try_into().ok()?);
    Some((width, height))
}

/// The reply to a command, if it gets one: only a command that names an
/// image, by id or number; errors unless `q` is 2 or more; OK unless it is
/// 1 or more.
pub(crate) fn reply(command: &Command, id: u32, answer: Answer) -> Option<Vec<u8>> {
    let answer = answer?;
    if command.id == 0 && command.number == 0 {
        return None;
    }
    match (&answer, command.quiet) {
        (_, 2..) | (Ok(()), 1) => return None,
        _ => {}
    }
    let mut keys = Vec::new();
    if id != 0 {
        keys.push(format!("i={id}"));
    }
    if command.number != 0 {
        keys.push(format!("I={}", command.number));
    }
    if command.placement != 0 {
        keys.push(format!("p={}", command.placement));
    }
    let message = match answer {
        Ok(()) => "OK".to_owned(),
        Err((code, detail)) => format!("{code}:{detail}"),
    };
    Some(format!("\x1b_G{};{message}\x1b\\", keys.join(",")).into_bytes())
}
