//! Images programs send by the kitty graphics protocol: commands in an APC
//! that begins with `G`, `ESC _ G <key>=<value>,… ; <base64> ESC \`. A
//! screen keeps what they send, bounded, and the places they put it, and
//! answers as kitty does. Nothing here keeps time: what came first is
//! counted, so that two screens fed the same bytes hold the same.
//!
//! What each key means, its default, and how kitty and Ghostty differ, is in
//! the research note on the protocol; the choices here are noted where
//! they are made.

use crate::inflate::inflate;
use std::collections::HashMap;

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
    /// `U=1`, `P`, `Q`: placed by Unicode placeholders, or relative to
    /// another: not done here.
    pub virtual_place: bool,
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

/// A screen's images and the places they are put; and the image coming in
/// chunks, if one is.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct Images {
    images: HashMap<u64, Image>,
    /// The serial of each image by the program's id.
    ids: HashMap<u32, u64>,
    loading: Option<Loading>,
    /// The chunks of an animation frame, refused, are let go to the last.
    swallowing: bool,
    /// What every image kept costs, as `Image::cost` counts it.
    bytes: usize,
    /// The count everything that comes is numbered and stamped by.
    clock: u64,
}

/// What a command was answered: none, OK, or an error, its code and what
/// went wrong.
pub(crate) type Answer = Option<Result<(), (&'static str, String)>>;

/// A command's error: its code and what went wrong.
type Error = (&'static str, String);

impl Images {
    /// Every image, in the order they came.
    pub fn images(&self) -> Vec<&Image> {
        let mut images: Vec<&Image> = self.images.values().collect();
        images.sort_by_key(|image| image.serial);
        images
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
        // chunk, whatever its other keys say; its `q` is the one answered.
        let (first, data) = match self.loading.take() {
            Some(Loading { command: mut first, mut data }) => {
                data.extend_from_slice(&command.payload);
                first.quiet = command.quiet;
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
            let reply = reply(&first, first.id, Some(Err(error.clone())));
            return (first, Err(error), reply);
        }
        if first.more {
            self.loading = Some(Loading { command: first.clone(), data });
            return (first, Ok(None), None);
        }
        let image = match self.image(&first, data) {
            Ok(image) => image,
            Err(error) => {
                let reply = if first.action == b'q' { None } else { reply(&first, first.id, Some(Err(error.clone()))) };
                return (first, Err(error), reply);
            }
        };
        // A query checks the image, and keeps nothing; it is not answered
        // yet: a program answered OK sends its images, which no window
        // draws yet.
        if first.action == b'q' {
            return (first, Ok(None), None);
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
        }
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
