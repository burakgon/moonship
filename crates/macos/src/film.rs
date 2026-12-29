//! Films and sound played in the window (0.54): an `AVPlayer` plays them, and
//! the pictures of a film come as pixels from an `AVPlayerItemVideoOutput`, so
//! that the window draws them with all else. From the SDK's headers
//! AVFoundation (`AVPlayer.h`, `AVPlayerItem.h`, `AVPlayerItemOutput.h`,
//! `AVAsset.h`, `AVAssetTrack.h`), CoreMedia (`CMTime.h`) and CoreVideo
//! (`CVPixelBuffer.h`), which are opened the first time something is played.
//! All of it is the main thread's.

use std::ffi::c_void;
use std::path::Path;
use std::sync::OnceLock;

use crate::appkit::WebPicture;
use crate::cf::{self, Cf};
use crate::dl::framework;
use crate::frameworks::{CFTypeRef, CGAffineTransform, CGSize};
use crate::keychain::dictionary;
use crate::objc::{self, Encode, Id, Retained, methods};

#[path = "../../desktop/film.rs"]
mod shared;
pub use shared::*;

/// `CMTime`: so many of the parts that a second has, and which of its flags
/// hold.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
struct Time {
    value: i64,
    scale: i32,
    flags: u32,
    epoch: i64,
}

/// `kCMTimeFlags_Valid`, and those of a time that is no number.
const VALID: u32 = 1;
const ENDLESS: u32 = 1 << 2 | 1 << 3 | 1 << 4;

// SAFETY: the encodings `@encode` gives these structs.
unsafe impl Encode for Time {
    const ENCODING: &'static str = "{?=qiIq}";
}
// SAFETY: as above.
unsafe impl Encode for CGAffineTransform {
    const ENCODING: &'static str = "{CGAffineTransform=dddddd}";
}

impl Time {
    const START: Time = Time { value: 0, scale: 600, flags: VALID, epoch: 0 };

    fn at(seconds: f64) -> Time {
        Time { value: (seconds.max(0.) * 600.).round() as i64, ..Time::START }
    }

    fn seconds(self) -> Option<f64> {
        (self.flags & (VALID | ENDLESS) == VALID && self.scale > 0).then(|| self.value as f64 / f64::from(self.scale))
    }
}

methods! {
    fn array_count() -> usize = Instance c"NSArray" c"count";
    fn array_object_at(index: usize) -> Id = Instance c"NSArray" c"objectAtIndex:";
    fn number_of(value: i32) -> Id = Class c"NSNumber" c"numberWithInt:";

    fn plays_type(kind: Id) -> bool = Class c"AVURLAsset" c"isPlayableExtendedMIMEType:";
    fn asset_with_url(url: Id, options: Id) -> Id = Class c"AVURLAsset" c"URLAssetWithURL:options:";
    fn tracks_of(kind: Id) -> Id = Instance c"AVAsset" c"tracksWithMediaType:";
    fn natural_size() -> CGSize = Instance c"AVAssetTrack" c"naturalSize";
    fn preferred_transform() -> CGAffineTransform = Instance c"AVAssetTrack" c"preferredTransform";

    fn item_with_asset(asset: Id) -> Id = Class c"AVPlayerItem" c"playerItemWithAsset:";
    fn item_status() -> isize = Instance c"AVPlayerItem" c"status";
    fn item_error() -> Id = Instance c"AVPlayerItem" c"error";
    fn item_duration() -> Time = Instance c"AVPlayerItem" c"duration";
    fn item_time() -> Time = Instance c"AVPlayerItem" c"currentTime";
    fn add_output(output: Id) = Instance c"AVPlayerItem" c"addOutput:";

    fn init_with_attributes(attributes: Id) -> Id = Instance c"AVPlayerItemVideoOutput" c"initWithPixelBufferAttributes:";
    fn has_new(at: Time) -> bool = Instance c"AVPlayerItemVideoOutput" c"hasNewPixelBufferForItemTime:";
    fn copy_pixels(at: Time, shown_at: *mut c_void) -> *mut c_void = Instance c"AVPlayerItemVideoOutput" c"copyPixelBufferForItemTime:itemTimeForDisplay:";

    fn player_with_item(item: Id) -> Id = Class c"AVPlayer" c"playerWithPlayerItem:";
    fn player_play() = Instance c"AVPlayer" c"play";
    fn player_pause() = Instance c"AVPlayer" c"pause";
    fn player_rate() -> f32 = Instance c"AVPlayer" c"rate";
    fn set_muted(muted: bool) = Instance c"AVPlayer" c"setMuted:";
    fn seek_to(to: Time, before: Time, after: Time) = Instance c"AVPlayer" c"seekToTime:toleranceBefore:toleranceAfter:";
}

framework! {
    pub struct AVFoundation = c"/System/Library/Frameworks/AVFoundation.framework/AVFoundation";
    fn {
    }
    const {
        AVMediaTypeVideo: CFTypeRef;
    }
}

framework! {
    pub struct CoreVideo = c"/System/Library/Frameworks/CoreVideo.framework/CoreVideo";
    fn {
        fn CVPixelBufferLockBaseAddress(buffer: CFTypeRef, flags: u64) -> i32;
        fn CVPixelBufferUnlockBaseAddress(buffer: CFTypeRef, flags: u64) -> i32;
        fn CVPixelBufferGetBaseAddress(buffer: CFTypeRef) -> *const u8;
        fn CVPixelBufferGetBytesPerRow(buffer: CFTypeRef) -> usize;
        fn CVPixelBufferGetWidth(buffer: CFTypeRef) -> usize;
        fn CVPixelBufferGetHeight(buffer: CFTypeRef) -> usize;
    }
    const {
        kCVPixelBufferPixelFormatTypeKey: CFTypeRef;
        kCVPixelBufferWidthKey: CFTypeRef;
        kCVPixelBufferHeightKey: CFTypeRef;
    }
}

/// `AVPlayerItemStatusReadyToPlay` and `…Failed`.
const READY: isize = 1;
const FAILED: isize = 2;
/// `kCVPixelBufferLock_ReadOnly`, and `kCVPixelFormatType_32BGRA`.
const TO_READ: u64 = 1;
const BGRA: i32 = i32::from_be_bytes(*b"BGRA");

#[derive(Debug)]
struct Frameworks {
    av: AVFoundation,
    cv: CoreVideo,
}

// SAFETY: the tables hold functions, which any thread may call, and constant
// strings that never change.
unsafe impl Send for Frameworks {}
// SAFETY: as above.
unsafe impl Sync for Frameworks {}

fn frameworks() -> Result<&'static Frameworks, String> {
    static LOADED: OnceLock<Result<Frameworks, String>> = OnceLock::new();
    let load = || {
        crate::os()?;
        Ok(Frameworks { av: AVFoundation::load()?, cv: CoreVideo::load()? })
    };
    LOADED.get_or_init(load).as_ref().map_err(Clone::clone)
}

/// Opens what this needs, for the tests to check what is declared above.
pub fn opened() -> bool {
    frameworks().is_ok()
}

fn class(name: &std::ffi::CStr) -> Result<Id, String> {
    objc::class(name).ok_or_else(|| format!("no {}", name.to_string_lossy()))
}

/// Whether this Mac plays files of a type, as `video/mp4`.
pub fn plays(kind: &str) -> bool {
    let known = || {
        frameworks()?;
        let (assets, kind) = (class(c"AVURLAsset")?, cf::string(kind)?);
        // SAFETY: a class and a live string.
        Ok::<_, String>(objc::autoreleasepool(|| unsafe { plays_type(assets, kind.as_id()) }))
    };
    known().unwrap_or(false)
}

/// How the pictures of a film that is turned lie, as a photograph's says it: 1
/// upright, 6 a quarter to the left of it, 3 upside down, 8 a quarter to the
/// right.
fn lies(turned: CGAffineTransform) -> u32 {
    match [turned.a, turned.b, turned.c, turned.d].map(|v| v.round() as i32) {
        [0, 1, -1, 0] => 6,
        [-1, 0, 0, -1] => 3,
        [0, -1, 1, 0] => 8,
        _ => 1,
    }
}

/// A film or a sound, opened to be played: it begins to as it is told so.
#[derive(Debug)]
pub struct Film {
    player: Retained,
    item: Retained,
    /// Where its pictures come from, if it has any.
    pictures: Option<Retained>,
    lies: u32,
}

impl Film {
    /// Opens the file at `path`, for pictures of at most `most` pixels each
    /// way.
    pub fn open(path: &Path, most: (usize, usize)) -> Result<Film, String> {
        let frameworks = frameworks()?;
        let url = cf::url(path)?;
        let (assets, items, players, outputs) = (class(c"AVURLAsset")?, class(c"AVPlayerItem")?, class(c"AVPlayer")?, class(c"AVPlayerItemVideoOutput")?);
        objc::autoreleasepool(|| {
            // SAFETY: live objects of the classes named, made and used on the
            // main thread within the pool; those that stay are retained.
            unsafe {
                let asset = asset_with_url(assets, url.as_id(), std::ptr::null_mut());
                if asset.is_null() {
                    return Err("no asset".into());
                }
                let item = Retained::retain(item_with_asset(items, asset)).ok_or("no player item")?;
                let tracks = tracks_of(asset, frameworks.av.AVMediaTypeVideo.cast_mut().cast());
                let track = if tracks.is_null() || array_count(tracks) == 0 { None } else { Some(array_object_at(tracks, 0)) };
                let (mut pictures, mut turned) = (None, 1);
                if let Some(track) = track {
                    let CGSize { width, height } = natural_size(track);
                    turned = lies(preferred_transform(track));
                    // What it is turned to is made of what it lies as.
                    let most = if turned == 6 || turned == 8 { (most.1, most.0) } else { most };
                    let (width, height) = within((width, height), most);
                    let numbers = class(c"NSNumber")?;
                    let of = |value: i32| -> CFTypeRef { number_of(numbers, value).cast_const().cast() };
                    let cv = &frameworks.cv;
                    let attributes = dictionary(&[(cv.kCVPixelBufferPixelFormatTypeKey, of(BGRA)), (cv.kCVPixelBufferWidthKey, of(width as i32)), (cv.kCVPixelBufferHeightKey, of(height as i32))])?;
                    pictures = Retained::take(init_with_attributes(cf::alloc(outputs), attributes));
                    if let Some(pictures) = &pictures {
                        add_output(item.id(), pictures.id());
                    }
                }
                let player = Retained::retain(player_with_item(players, item.id())).ok_or("no player")?;
                Ok(Film { player, item, pictures, lies: turned })
            }
        })
    }

    pub fn play(&self, plays: bool) {
        // SAFETY: a live player.
        unsafe { if plays { player_play(self.player.id()) } else { player_pause(self.player.id()) } }
    }

    pub fn mute(&self, muted: bool) {
        // SAFETY: a live player.
        unsafe { set_muted(self.player.id(), muted) }
    }

    /// Goes to a moment of it, to the very picture.
    pub fn seek(&self, to: f64) {
        // SAFETY: a live player.
        unsafe { seek_to(self.player.id(), Time::at(to), Time::START, Time::START) }
    }

    pub fn now(&self) -> Now {
        let item = self.item.id();
        // SAFETY: a live player and its live item.
        objc::autoreleasepool(|| unsafe {
            let status = item_status(item);
            let (at, long) = (item_time(item).seconds().unwrap_or(0.).max(0.), item_duration(item).seconds().unwrap_or(0.));
            let plays = player_rate(self.player.id()) != 0.;
            let ready = status == READY;
            Now { at: if long > 0. { at.min(long) } else { at }, long, plays, ended: ready && !plays && long > 0. && at + 0.04 >= long, ready, failed: (status == FAILED).then(|| cf::error_text(item_error(item))) }
        })
    }

    /// Its picture of now, where that is another than the one given last.
    pub fn picture(&self) -> Option<WebPicture> {
        let pictures = self.pictures.as_ref()?.id();
        let cv = &frameworks().ok()?.cv;
        // SAFETY: a live item and its output; the buffer it gives is this
        // side's until it is dropped, and is read while it is locked, within
        // the rows it says it has.
        unsafe {
            let at = item_time(self.item.id());
            if !has_new(pictures, at) {
                return None;
            }
            let buffer = Cf::take(copy_pixels(pictures, at, std::ptr::null_mut()).cast_const())?;
            if (cv.CVPixelBufferLockBaseAddress)(buffer.as_ptr(), TO_READ) != 0 {
                return None;
            }
            let (from, row) = ((cv.CVPixelBufferGetBaseAddress)(buffer.as_ptr()), (cv.CVPixelBufferGetBytesPerRow)(buffer.as_ptr()));
            let (width, height) = ((cv.CVPixelBufferGetWidth)(buffer.as_ptr()), (cv.CVPixelBufferGetHeight)(buffer.as_ptr()));
            let mut pixels = vec![0; width * height * 4];
            if !from.is_null() && row >= width * 4 && width > 0 {
                for (y, line) in pixels.chunks_exact_mut(width * 4).enumerate() {
                    let of = std::slice::from_raw_parts(from.add(y * row), width * 4);
                    for (to, [b, g, r, a]) in line.as_chunks_mut::<4>().0.iter_mut().zip(of.as_chunks::<4>().0) {
                        *to = [*r, *g, *b, *a];
                    }
                }
            }
            (cv.CVPixelBufferUnlockBaseAddress)(buffer.as_ptr(), TO_READ);
            Some(WebPicture { width, height, pixels })
        }
    }

    /// How its pictures lie, as a photograph's says it: 1 where upright.
    pub fn lies(&self) -> u32 {
        self.lies
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_time_is_read_in_seconds_unless_it_has_no_end() {
        assert_eq!(Time::at(1.5).seconds(), Some(1.5));
        assert_eq!(Time { value: 90_000, scale: 30_000, flags: VALID | 2, epoch: 0 }.seconds(), Some(3.));
        assert_eq!(Time { flags: VALID | 1 << 4, ..Time::START }.seconds(), None);
        assert_eq!(Time { scale: 0, ..Time::START }.seconds(), None);
    }

    #[test]
    fn a_film_of_a_phone_held_upright_lies_a_quarter_to_the_left() {
        let turned = |a, b, c, d| lies(CGAffineTransform { a, b, c, d, tx: 1080., ty: 0. });
        assert_eq!([turned(1., 0., 0., 1.), turned(0., 1., -1., 0.), turned(-1., 0., 0., -1.), turned(0., -1., 1., 0.)], [1, 6, 3, 8]);
    }
}
