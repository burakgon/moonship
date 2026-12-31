//! The screen of a simulator or an emulator in a place of a window's view.
//!
//! No window system here puts what one program draws into the window of
//! another, so the window draws a device's screen itself, as one of its
//! pictures ([`Glass::picture`]): whatever is drawn later lies over it. An
//! emulator of this computer writes its pictures into a file, which is read
//! where it lies, straight into the graphics memory. A device that is on
//! another computer comes as encoded pictures, which GStreamer decodes
//! ([`super::film::Decoder`]).
//!
//! All of this is the main thread's but [`Shows`].
use super::film::Decoder;
use super::graphics::{Device, Texture};
use super::window::{View, Waker, WebPicture};
use super::*;
use std::cell::{Cell, RefCell};
use std::fs::File;
use std::os::fd::AsRawFd;
use std::path::Path;
use std::rc::Rc;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

unsafe extern "C" {
    fn mmap(at: Ptr, length: usize, may: i32, how: i32, file: i32, from: i64) -> Ptr;
    fn munmap(at: Ptr, length: usize) -> i32;
}
const READ: i32 = 1;
const SHARED: i32 = 1;

/// How long the next picture is waited for once its bytes are given: longer
/// than any decoder takes that keeps none back.
const DECODES: Duration = Duration::from_millis(80);

/// Whether a window here can show a screen that another program draws.
pub fn ready() -> bool {
    false
}

/// A place in the view, as in `macos::glass`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Place {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub round: f64,
}

/// As there. What lies over the screen lies over it here by itself.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Stand {
    pub at: Place,
    pub size: (f64, f64),
    pub turn: u32,
    pub corners: [f64; 4],
    pub cuts: Vec<Place>,
    pub shade: Option<[u8; 4]>,
}

/// The file that an emulator writes its pictures into, as this reads it: four
/// bytes to a pixel, red first, with no room between its rows.
#[derive(Debug)]
struct Map {
    at: Ptr,
    length: usize,
    size: (usize, usize),
}

impl Map {
    fn of(path: &Path, size: (usize, usize)) -> Result<Self, String> {
        let failed = |why: std::io::Error| format!("The emulator’s picture cannot be read: {why}");
        let file = File::open(path).map_err(failed)?;
        let length = file.metadata().map_err(failed)?.len() as usize;
        if size.0 == 0 || size.1 == 0 || size.0.checked_mul(size.1).and_then(|all| all.checked_mul(4)).is_none_or(|all| all > length) {
            return Err("The emulator’s picture is not whole.".into());
        }
        // SAFETY: a new mapping of an open file, only to be read, and as long
        // as the file. It stays when that is closed, and when its name goes.
        let at = unsafe { mmap(ptr::null_mut(), length, READ, SHARED, file.as_raw_fd(), 0) };
        if at as isize == -1 {
            return Err(failed(std::io::Error::last_os_error()));
        }
        Ok(Self { at, length, size })
    }

    /// The picture as it is now. The emulator may be at the next one already:
    /// then that is told, and this is read once more.
    fn pixels(&self) -> *const u8 {
        self.at.cast()
    }
}

impl Drop for Map {
    fn drop(&mut self) {
        // SAFETY: what `of` mapped, for the last time.
        unsafe { munmap(self.at, self.length) };
    }
}

/// The last picture that was decoded, how many there were, and why there will
/// be no more.
#[derive(Debug, Default)]
struct Decoded {
    last: Option<WebPicture>,
    count: u64,
    failed: Option<String>,
}

#[derive(Debug, Default)]
struct Shared(Mutex<Decoded>);

impl Shared {
    fn hold(&self) -> MutexGuard<'_, Decoded> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[derive(Debug)]
enum From {
    File(Map),
    Film(Arc<Shared>),
}

/// One screen: where its pictures come from, how many came by now, which of
/// them the window was told of, and which it drew.
#[derive(Debug)]
struct Live {
    from: From,
    came: Cell<u64>,
    told: Cell<u64>,
    drawn: Cell<u64>,
    /// How round it is, from the top left clockwise, in parts of its width.
    round: Cell<[f64; 4]>,
}

thread_local! {
    static LIVE: RefCell<Vec<(u64, Rc<Live>)>> = const { RefCell::new(Vec::new()) };
    static KEYS: Cell<u64> = const { Cell::new(0) };
}

/// Where these begin among the keys of a window's own pictures.
const FIRST: u64 = 0xd371_ce00_0000_0000;

/// The screen of one device in one window. It goes with this.
#[derive(Debug)]
pub struct Glass {
    key: u64,
    live: Rc<Live>,
}

impl Drop for Glass {
    fn drop(&mut self) {
        LIVE.with_borrow_mut(|all| all.retain(|(key, _)| *key != self.key));
    }
}

impl Glass {
    fn new(from: From) -> Self {
        let key = FIRST + KEYS.replace(KEYS.get() + 1);
        let live = Rc::new(Live { from, came: Cell::new(1), told: Cell::default(), drawn: Cell::default(), round: Cell::default() });
        LIVE.with_borrow_mut(|all| all.push((key, live.clone())));
        Self { key, live }
    }

    pub fn hosted(_: View, _: u32) -> Result<Self, String> {
        Err("no layer of another program's here".into())
    }

    /// A screen whose pictures an emulator writes into the file at `path`, so
    /// many pixels wide and high.
    pub fn mapped(path: &Path, size: (usize, usize)) -> Result<Self, String> {
        Map::of(path, size).map(|map| Self::new(From::File(map)))
    }

    /// A screen that comes as encoded pictures, and what is given them. The
    /// window is woken for each that is decoded.
    pub fn encoded(view: View) -> Result<(Self, Shows), String> {
        if !film::plays("") {
            return Err(LACKS.into());
        }
        let shared = Arc::new(Shared::default());
        let shows = Shows { shared: shared.clone(), waker: view.waker(), decoder: None, tried: 0, late: false };
        Ok((Self::new(From::Film(shared)), shows))
    }

    /// The picture that a window draws for it where it stands.
    pub fn picture(&self) -> Option<u64> {
        Some(self.key)
    }

    /// The emulator has written another picture.
    pub fn drew(&self) {
        self.live.came.set(self.live.came.get() + 1);
    }

    /// How round its corners are, from the top left clockwise, in pixels of a
    /// picture that is so wide.
    pub fn rounds(&self, corners: [f64; 4], width: f64) {
        self.live.round.set(corners.map(|corner| (corner / width.max(1.)).clamp(0., 0.5)));
    }

    /// Whether a picture came since this was last asked, for which a frame is
    /// to be drawn, and why none will come any more.
    pub fn news(&self) -> (bool, Option<String>) {
        let (came, failed) = match &self.live.from {
            From::File(_) => (self.live.came.get(), None),
            From::Film(shared) => {
                let decoded = shared.hold();
                (decoded.count, decoded.failed.clone())
            }
        };
        (self.live.told.replace(came) != came, failed)
    }

    pub fn stand(&self, _: Option<Stand>) {}
}

/// Has the texture of a window's own picture hold what is on a device's screen
/// now. Whether the key is one of these at all.
pub fn fill(key: u64, device: &Device, texture: &mut Option<Texture>) -> bool {
    let Some(live) = LIVE.with_borrow(|all| all.iter().find(|(known, _)| *known == key).map(|(_, live)| live.clone())) else {
        return false;
    };
    let mut put = |size: (usize, usize), count: u64, pixels: *const u8| {
        if texture.as_ref().is_none_or(|texture| (texture.width, texture.height) != size) {
            *texture = device.screen(size.0, size.1).map_err(|why| eprintln!("moonship: cannot show a device: {why}")).ok();
        } else if live.drawn.get() == count {
            return;
        }
        if let Some(texture) = texture {
            // SAFETY: as many bytes as the picture has, which stay until this
            // returns: those of the file are its mapping's, which `live` has.
            unsafe { texture.renew(pixels) };
            live.drawn.set(count);
        }
    };
    match &live.from {
        From::File(map) => put(map.size, live.came.get(), map.pixels()),
        From::Film(shared) => {
            let decoded = shared.hold();
            if let Some(last) = &decoded.last {
                put((last.width, last.height), decoded.count, last.pixels.as_ptr());
            }
        }
    }
    if let Some(texture) = texture {
        texture.rounds(live.round.get().map(|part| (part * texture.width as f64) as f32));
    }
    true
}

const LACKS: &str = "This computer cannot decode the device’s pictures. Install GStreamer’s “libav” plugin (gstreamer1.0-libav).";

/// What gives a screen its encoded pictures, on whichever thread they come.
#[derive(Debug)]
pub struct Shows {
    shared: Arc<Shared>,
    waker: Waker,
    decoder: Option<Decoder>,
    /// How many kinds of decoder did not do.
    tried: usize,
    /// This one keeps pictures back: they are taken as they come.
    late: bool,
}

impl Shows {
    /// Shows the next picture: H.264 in units with their lengths before them,
    /// and before the first one the sets it is decoded with. Whether it could
    /// be. It returns once that is decoded, so that no more come than this
    /// computer can show.
    pub fn next(&mut self, sets: &[Vec<u8>], units: &[u8]) -> bool {
        if units.is_empty() || self.shared.hold().failed.is_some() {
            return true;
        }
        if self.decoder.is_none() {
            // One can only begin with a picture that needs none before it.
            if sets.is_empty() {
                return false;
            }
            match Decoder::new(self.tried) {
                Ok((decoder, kind)) => (self.decoder, self.tried, self.late) = (Some(decoder), kind, false),
                Err(why) => {
                    self.shared.hold().failed = Some(why.unwrap_or_else(|| LACKS.into()));
                    self.waker.wake();
                    return true;
                }
            }
        }
        let Some(decoder) = &self.decoder else { return false };
        let given = decoder.takes(&plain(sets, units));
        let picture = decoder.picture(if self.late { Duration::from_millis(2) } else { DECODES });
        if !given || decoder.failed() {
            // Another kind may do better, from the next whole picture on.
            (self.decoder, self.tried) = (None, self.tried + 1);
            return false;
        }
        self.late |= picture.is_none();
        if let Some(picture) = picture {
            let mut decoded = self.shared.hold();
            (decoded.last, decoded.count) = (Some(picture), decoded.count + 1);
            drop(decoded);
            self.waker.wake();
        }
        true
    }
}

/// The units as they are in a stream without lengths, each after a mark of its
/// own, and the sets before them.
fn plain(sets: &[Vec<u8>], units: &[u8]) -> Vec<u8> {
    const BEGINS: [u8; 4] = [0, 0, 0, 1];
    let mut out = Vec::with_capacity(units.len() + sets.iter().map(|set| set.len() + 4).sum::<usize>());
    for set in sets {
        out.extend(BEGINS);
        out.extend(set);
    }
    let mut rest = units;
    while let Some((length, more)) = rest.split_first_chunk::<4>() {
        let Some((unit, more)) = more.split_at_checked(u32::from_be_bytes(*length) as usize) else { break };
        out.extend(BEGINS);
        out.extend(unit);
        rest = more;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn units_are_marked_where_their_lengths_were() {
        let units = [0, 0, 0, 2, 0x65, 9, 0, 0, 0, 1, 0x41];
        assert_eq!(plain(&[], &units), [0, 0, 0, 1, 0x65, 9, 0, 0, 0, 1, 0x41]);
        assert_eq!(plain(&[vec![0x67, 1], vec![0x68]], &units[..6]), [0, 0, 0, 1, 0x67, 1, 0, 0, 0, 1, 0x68, 0, 0, 0, 1, 0x65, 9]);
        assert_eq!(plain(&[], &[0, 0, 0, 9, 1]), [0u8; 0], "half a unit is none");
    }

    #[test]
    fn a_file_is_read_where_it_lies_and_only_where_it_is_whole() {
        let path = std::env::temp_dir().join(format!("moonship-glass-{}", std::process::id()));
        std::fs::write(&path, [7u8; 4 * 6]).unwrap();
        assert!(Map::of(&path, (3, 3)).is_err() && Map::of(&path, (0, 2)).is_err() && Map::of(&path, (usize::MAX, 2)).is_err());
        let glass = Glass::mapped(&path, (3, 2)).unwrap();
        assert_eq!([glass.news().0, glass.news().0], [true, false], "one frame for each picture");
        glass.drew();
        assert_eq!([glass.news().0, glass.news().0], [true, false]);
        let map = Map::of(&path, (3, 2)).unwrap();
        std::fs::remove_file(&path).unwrap();
        // SAFETY: the last byte of what was mapped.
        assert_eq!(unsafe { *map.pixels().add(23) }, 7, "it stays when its name goes");
        assert!(Glass::mapped(&path, (3, 2)).is_err());
    }
}
