//! Films and sound played in the window (0.54), by GStreamer 1.0: its
//! `playbin` plays them, and the pictures of a film come as pixels from an
//! `appsink`, so that the window draws them with all else. It is opened the
//! first time something is played, on a thread of its own, as it looks through
//! all it has then; where a computer has none, or cannot play a file, that is
//! said, and the file opens in the system's player. The pictures of a device
//! on another computer, which come one by one, are decoded by it too
//! ([`Decoder`]).
use super::window::WebPicture;
use super::*;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::Duration;

#[path = "../../film.rs"]
mod shared;
pub use shared::*;

library!(c"libgstreamer-1.0.so.0",
    gst_init_check(count: Ptr, words: Ptr, error: Ptr) -> i32;
    gst_element_factory_make(factory: *const c_char, name: *const c_char) -> Ptr;
    gst_element_get_type() -> usize;
    gst_parse_bin_from_description(description: *const c_char, ghost: i32, error: Ptr) -> Ptr;
    gst_parse_launch(description: *const c_char, error: *mut *mut Error) -> Ptr;
    gst_element_factory_find(factory: *const c_char) -> Ptr;
    gst_buffer_new_allocate(kind: Ptr, length: usize, how: Ptr) -> Ptr;
    gst_buffer_fill(buffer: Ptr, from: usize, bytes: *const u8, length: usize) -> usize;
    gst_bin_get_by_name(bin: Ptr, name: *const c_char) -> Ptr;
    gst_util_set_object_arg(object: Ptr, name: *const c_char, value: *const c_char);
    gst_filename_to_uri(path: *const c_char, error: Ptr) -> *mut c_char;
    gst_object_ref_sink(object: Ptr) -> Ptr;
    gst_object_unref(object: Ptr);
    gst_mini_object_unref(object: Ptr);
    gst_element_set_state(element: Ptr, state: i32) -> i32;
    gst_element_get_state(element: Ptr, state: *mut i32, pending: *mut i32, most: u64) -> i32;
    gst_element_query_position(element: Ptr, format: i32, at: *mut i64) -> i32;
    gst_element_query_duration(element: Ptr, format: i32, long: *mut i64) -> i32;
    gst_element_seek_simple(element: Ptr, format: i32, flags: i32, to: i64) -> i32;
    gst_element_get_bus(element: Ptr) -> Ptr;
    gst_bus_timed_pop_filtered(bus: Ptr, most: u64, kinds: i32) -> Ptr;
    gst_message_parse_error(message: Ptr, error: *mut *mut Error, more: *mut *mut c_char);
    gst_sample_get_buffer(sample: Ptr) -> Ptr;
    gst_sample_get_caps(sample: Ptr) -> Ptr;
    gst_caps_get_structure(caps: Ptr, n: u32) -> Ptr;
    gst_structure_get_int(structure: Ptr, name: *const c_char, value: *mut i32) -> i32;
    gst_buffer_extract(buffer: Ptr, from: usize, to: *mut u8, length: usize) -> usize;
    g_value_init(value: *mut [u64; 3], kind: usize) -> *mut [u64; 3];
    g_value_set_object(value: *mut [u64; 3], object: Ptr);
    g_value_unset(value: *mut [u64; 3]);
    g_object_set_property(object: Ptr, name: *const c_char, value: *const [u64; 3]);
    g_error_free(error: *mut Error);
    g_free(memory: Ptr);
);
library!(c"libgstapp-1.0.so.0",
    gst_app_sink_try_pull_sample(sink: Ptr, most: u64) -> Ptr;
    gst_app_sink_try_pull_preroll(sink: Ptr, most: u64) -> Ptr;
    gst_app_src_push_buffer(source: Ptr, buffer: Ptr) -> i32;
);

/// `GError`.
#[repr(C)]
struct Error {
    domain: u32,
    code: i32,
    message: *const c_char,
}

/// `GstState`, `GstStateChangeReturn`, `GstFormat`, `GstSeekFlags` and
/// `GstMessageType`, as far as they are used, and where a message has the last.
const NULL: i32 = 1;
const PAUSED: i32 = 3;
const PLAYING: i32 = 4;
const REACHED: i32 = 1;
const IN_TIME: i32 = 3;
const AT_ONCE_AND_THERE: i32 = 1 | 2;
const ENDED: u32 = 1;
const FAILED: u32 = 2;
const KIND_AT: usize = 64;

/// Whether this computer has what plays; which kinds that knows, it says of
/// each file as it opens it.
pub fn plays(_: &str) -> bool {
    handle(c"libgstreamer-1.0.so.0") != 0 && handle(c"libgstapp-1.0.so.0") != 0
}

/// The player of a file, what tells of it, and where its pictures come from:
/// objects of GStreamer's, any of whose functions any thread may call.
#[derive(Debug, Clone, Copy)]
struct Made {
    player: usize,
    bus: usize,
    pictures: usize,
}

#[derive(Debug, Default)]
struct Said {
    plays: bool,
    muted: bool,
    /// Where it was sent before it was there.
    to: Option<f64>,
    ready: bool,
    ended: bool,
    failed: Option<String>,
    /// Nobody wants it any more.
    gone: bool,
}

#[derive(Debug, Default)]
struct Shared {
    made: OnceLock<Result<Made, String>>,
    said: Mutex<Said>,
}

impl Shared {
    fn said(&self) -> MutexGuard<'_, Said> {
        self.said.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn made(&self) -> Option<Made> {
        self.made.get()?.as_ref().ok().copied()
    }
}

/// A film or a sound, opened to be played: it begins to as it is told so.
#[derive(Debug)]
pub struct Film(Arc<Shared>);

impl Film {
    /// Opens the file at `path`, for pictures of at most `most` pixels each
    /// way.
    pub fn open(path: &Path, most: (usize, usize)) -> Result<Film, String> {
        if !plays("") {
            return Err("GStreamer is not installed on this computer.".into());
        }
        let shared = Arc::new(Shared::default());
        let (path, of) = (path.to_path_buf(), shared.clone());
        let makes = move || {
            let made = make(&path, most);
            let said = of.said();
            match &made {
                Ok(made) if said.gone => return made.goes(),
                Ok(made) => {
                    made.mute(said.muted);
                    made.state(if said.plays { PLAYING } else { PAUSED });
                }
                Err(_) => {}
            }
            let _ = of.made.set(made);
        };
        std::thread::Builder::new().name("film".into()).spawn(makes).map_err(|error| error.to_string())?;
        Ok(Film(shared))
    }

    pub fn play(&self, plays: bool) {
        let mut said = self.0.said();
        said.plays = plays;
        if let Some(made) = self.0.made() {
            made.state(if plays { PLAYING } else { PAUSED });
        }
    }

    pub fn mute(&self, muted: bool) {
        let mut said = self.0.said();
        said.muted = muted;
        if let Some(made) = self.0.made() {
            made.mute(muted);
        }
    }

    /// Goes to a moment of it, to the very picture.
    pub fn seek(&self, to: f64) {
        let mut said = self.0.said();
        said.ended = false;
        match self.0.made() {
            Some(made) if said.ready => made.seek(to),
            _ => said.to = Some(to),
        }
    }

    pub fn now(&self) -> Now {
        let mut said = self.0.said();
        let made = match self.0.made.get() {
            None => return Now { plays: said.plays, ..Now::default() },
            Some(Err(why)) => return Now { failed: Some(why.clone()), ..Now::default() },
            Some(Ok(made)) => made,
        };
        made.hear(&mut said);
        if !said.ready && made.stands() {
            said.ready = true;
            if let Some(to) = said.to.take() {
                made.seek(to);
            }
        }
        let long = made.asks(false).unwrap_or(0.);
        let at = if said.ended { long } else { made.asks(true).unwrap_or(0.) };
        Now { at, long, plays: said.plays && !said.ended, ended: said.ended, ready: said.ready, failed: said.failed.clone() }
    }

    /// Its picture of now, where that is another than the one given last.
    pub fn picture(&self) -> Option<WebPicture> {
        let made = self.0.made()?;
        let plays = {
            let said = self.0.said();
            said.plays && !said.ended
        };
        // SAFETY: a live sink, whose sample is read before anything else is
        // done with it.
        unsafe {
            let sink = made.pictures as Ptr;
            // While it stands its picture waits to be shown: whoever asks for
            // the next one has it thrown away.
            pulled(if plays { gst_app_sink_try_pull_sample(sink, 0) } else { gst_app_sink_try_pull_preroll(sink, 0) })
        }
    }

    /// How its pictures lie, as a photograph's says it: they come upright.
    pub fn lies(&self) -> u32 {
        1
    }
}

impl Drop for Film {
    fn drop(&mut self) {
        self.0.said().gone = true;
        if let Some(made) = self.0.made() {
            // It ends its own threads, and waits for them.
            let _ = std::thread::Builder::new().name("film-goes".into()).spawn(move || made.goes());
        }
    }
}

/// The picture that a sink gave, which is let go of here.
///
/// # Safety
/// It is null or a sample of this side's own, in four bytes to a pixel.
unsafe fn pulled(sample: Ptr) -> Option<WebPicture> {
    if sample.is_null() {
        return None;
    }
    // SAFETY: what is read of the sample lives as long as that. Its rows have
    // no room between them, as four bytes are a pixel.
    unsafe {
        let (buffer, caps) = (gst_sample_get_buffer(sample), gst_sample_get_caps(sample));
        let mut size = [0; 2];
        if !buffer.is_null() && !caps.is_null() {
            let of = gst_caps_get_structure(caps, 0);
            for (side, called) in size.iter_mut().zip([c"width", c"height"]) {
                gst_structure_get_int(of, called.as_ptr(), side);
            }
        }
        let [width, height] = size.map(|side| side.max(0) as usize);
        let mut pixels = vec![0; width * height * 4];
        let whole = !pixels.is_empty() && gst_buffer_extract(buffer, 0, pixels.as_mut_ptr(), pixels.len()) == pixels.len();
        gst_mini_object_unref(sample);
        whole.then_some(WebPicture { width, height, pixels })
    }
}

/// What decodes H.264, the one to be tried first before the others: those that
/// keep no picture back and that every graphics driver leaves alone come
/// first. The size of a device's screen is little work for any of them.
const DECODERS: [(&CStr, &str); 4] = [
    (c"avdec_h264", "avdec_h264 max-threads=1"),
    (c"openh264dec", "h264parse ! openh264dec"),
    (c"vah264dec", "h264parse ! vah264dec"),
    (c"nvh264dec", "h264parse ! nvh264dec"),
];

/// Pictures that come one by one, each decoded as it comes. Any one thread may
/// use it.
#[derive(Debug)]
pub(super) struct Decoder {
    pipeline: usize,
    from: usize,
    to: usize,
    bus: usize,
}

impl Decoder {
    /// Begins the first kind there is from `at` on, and says which that is.
    /// None at all, or why, where this computer has none.
    pub fn new(at: usize) -> Result<(Self, usize), Option<String>> {
        if !plays("") {
            return Err(None);
        }
        // SAFETY: no arguments, and static or terminated strings.
        unsafe {
            if gst_init_check(ptr::null_mut(), ptr::null_mut(), ptr::null_mut()) == 0 {
                return Err(Some("GStreamer does not start.".into()));
            }
            for (kind, (part, words)) in DECODERS.iter().enumerate().skip(at) {
                let known = gst_element_factory_find(part.as_ptr());
                if known.is_null() {
                    continue;
                }
                gst_object_unref(known);
                if let Some(decoder) = Self::made(words) {
                    return Ok((decoder, kind));
                }
            }
        }
        Err((at > 0).then(|| "The device’s pictures cannot be decoded here.".into()))
    }

    /// # Safety
    /// GStreamer has begun.
    unsafe fn made(decodes: &str) -> Option<Self> {
        let words = format!("appsrc name=from is-live=true do-timestamp=true format=time caps=\"video/x-h264,stream-format=(string)byte-stream,alignment=(string)au\" ! {decodes} ! videoconvert n-threads=2 ! video/x-raw,format=RGBA ! appsink name=to sync=false max-buffers=1 drop=true");
        // SAFETY: a terminated string; what is made is kept in what is given
        // back, or let go of.
        unsafe {
            let mut error = ptr::null_mut();
            let made = gst_parse_launch(name(&words).as_ptr(), &raw mut error);
            let bad = !error.is_null();
            if bad {
                eprintln!("moonship: no decoder of this kind: {}", text((*error).message));
                g_error_free(error);
            }
            if made.is_null() {
                return None;
            }
            let pipeline = gst_object_ref_sink(made);
            let part = |called: &CStr| gst_bin_get_by_name(pipeline, called.as_ptr()) as usize;
            let decoder = Self { pipeline: pipeline as usize, from: part(c"from"), to: part(c"to"), bus: gst_element_get_bus(pipeline) as usize };
            // GST_STATE_CHANGE_FAILURE is 0.
            (!bad && decoder.from != 0 && decoder.to != 0 && gst_element_set_state(pipeline, PLAYING) != 0).then_some(decoder)
        }
    }

    /// Takes the bytes of the next picture. Whether it still takes any.
    pub fn takes(&self, bytes: &[u8]) -> bool {
        // SAFETY: a new buffer as long as what is copied into it, which is the
        // live source's from then on.
        unsafe {
            let buffer = gst_buffer_new_allocate(ptr::null_mut(), bytes.len(), ptr::null_mut());
            if buffer.is_null() {
                return false;
            }
            gst_buffer_fill(buffer, 0, bytes.as_ptr(), bytes.len());
            gst_app_src_push_buffer(self.from as Ptr, buffer) == 0
        }
    }

    /// The next picture that is decoded, waited for that long at most.
    pub fn picture(&self, most: Duration) -> Option<WebPicture> {
        // SAFETY: a live sink; its sample is read and let go of.
        unsafe { pulled(gst_app_sink_try_pull_sample(self.to as Ptr, most.as_nanos() as u64)) }
    }

    /// Whether it has said that it cannot go on.
    pub fn failed(&self) -> bool {
        // SAFETY: a live bus, that is not waited for; the message is this
        // side's and let go of.
        unsafe {
            let message = gst_bus_timed_pop_filtered(self.bus as Ptr, 0, (ENDED | FAILED) as i32);
            if message.is_null() {
                return false;
            }
            let (mut error, mut more) = (ptr::null_mut::<Error>(), ptr::null_mut());
            if *message.cast::<u8>().add(KIND_AT).cast::<u32>() == FAILED {
                gst_message_parse_error(message, &raw mut error, &raw mut more);
            }
            if !error.is_null() {
                eprintln!("moonship: a decoder ended: {}", text((*error).message));
                g_error_free(error);
            }
            g_free(more.cast());
            gst_mini_object_unref(message);
        }
        true
    }
}

impl Drop for Decoder {
    fn drop(&mut self) {
        let all = [self.from, self.to, self.bus, self.pipeline];
        // It ends its own threads, and waits for them.
        let ends = move || {
            // SAFETY: the last use of what `made` made.
            unsafe {
                gst_element_set_state(all[3] as Ptr, NULL);
                for object in all {
                    if object != 0 {
                        gst_object_unref(object as Ptr);
                    }
                }
            }
        };
        let _ = std::thread::Builder::new().name("film-goes".into()).spawn(ends);
    }
}

/// A player of the file at `path` that stands at its first picture.
fn make(path: &Path, most: (usize, usize)) -> Result<Made, String> {
    let path = path.to_str().ok_or("Its name cannot be read.")?;
    // SAFETY: terminated strings; every object made is either kept in what is
    // given back or let go of.
    unsafe {
        if gst_init_check(ptr::null_mut(), ptr::null_mut(), ptr::null_mut()) == 0 {
            return Err("GStreamer does not start.".into());
        }
        // Turned as it says it lies, where there is what turns it.
        let sink = |turns: &str| {
            let (width, height) = (most.0.max(16), most.1.max(16));
            let words = format!("{turns}videoscale ! videoconvert ! video/x-raw,format=RGBA,width=(int)[1,{width}],height=(int)[1,{height}],pixel-aspect-ratio=(fraction)1/1 ! appsink name=pictures max-buffers=1 drop=true wait-on-eos=false");
            gst_parse_bin_from_description(name(&words).as_ptr(), 1, ptr::null_mut())
        };
        let mut shows = sink("videoflip video-direction=auto ! ");
        if shows.is_null() {
            shows = sink("");
        }
        let player = gst_element_factory_make(c"playbin".as_ptr(), ptr::null());
        if shows.is_null() || player.is_null() {
            return Err("GStreamer lacks a part that plays.".into());
        }
        let (player, shows) = (gst_object_ref_sink(player), gst_object_ref_sink(shows));
        let pictures = gst_bin_get_by_name(shows, c"pictures".as_ptr());
        let mut value = [0; 3];
        g_value_init(&raw mut value, gst_element_get_type());
        g_value_set_object(&raw mut value, shows);
        g_object_set_property(player, c"video-sink".as_ptr(), &raw const value);
        g_value_unset(&raw mut value);
        gst_object_unref(shows);
        let address = gst_filename_to_uri(name(path).as_ptr(), ptr::null_mut());
        if !address.is_null() {
            gst_util_set_object_arg(player, c"uri".as_ptr(), address);
            g_free(address.cast());
        }
        Ok(Made { player: player as usize, bus: gst_element_get_bus(player) as usize, pictures: pictures as usize })
    }
}

impl Made {
    fn state(self, state: i32) {
        // SAFETY: a live element.
        unsafe { gst_element_set_state(self.player as Ptr, state) };
    }

    /// Whether it was read far enough to be played.
    fn stands(self) -> bool {
        let (mut state, mut to) = (0, 0);
        // SAFETY: a live element; it does not wait.
        let how = unsafe { gst_element_get_state(self.player as Ptr, &raw mut state, &raw mut to, 0) };
        how == REACHED && state >= PAUSED
    }

    fn mute(self, muted: bool) {
        // SAFETY: a live element and terminated strings.
        unsafe { gst_util_set_object_arg(self.player as Ptr, c"mute".as_ptr(), if muted { c"true" } else { c"false" }.as_ptr()) }
    }

    fn seek(self, to: f64) {
        // SAFETY: a live element.
        unsafe { gst_element_seek_simple(self.player as Ptr, IN_TIME, AT_ONCE_AND_THERE, (to.max(0.) * 1e9) as i64) };
    }

    /// Where it is, or how long it is, in seconds.
    fn asks(self, place: bool) -> Option<f64> {
        let mut value = 0;
        // SAFETY: a live element.
        let known = unsafe { if place { gst_element_query_position(self.player as Ptr, IN_TIME, &raw mut value) } else { gst_element_query_duration(self.player as Ptr, IN_TIME, &raw mut value) } };
        (known != 0 && value >= 0).then(|| value as f64 / 1e9)
    }

    /// What it told since: that it came to its end, or that it failed.
    fn hear(self, said: &mut Said) {
        // SAFETY: a live bus, that is not waited for; each message is this
        // side's, its kind where every one has it, and let go of once read.
        unsafe {
            loop {
                let message = gst_bus_timed_pop_filtered(self.bus as Ptr, 0, (ENDED | FAILED) as i32);
                if message.is_null() {
                    return;
                }
                if *message.cast::<u8>().add(KIND_AT).cast::<u32>() == FAILED {
                    let (mut error, mut more) = (ptr::null_mut::<Error>(), ptr::null_mut());
                    gst_message_parse_error(message, &raw mut error, &raw mut more);
                    said.failed.get_or_insert(if error.is_null() { "It cannot be played here.".into() } else { text((*error).message) });
                    if !error.is_null() {
                        g_error_free(error);
                    }
                    g_free(more.cast());
                } else {
                    (said.ended, said.plays) = (true, false);
                    self.state(PAUSED);
                }
                gst_mini_object_unref(message);
            }
        }
    }

    fn goes(self) {
        // SAFETY: the last use of what `make` made.
        unsafe {
            gst_element_set_state(self.player as Ptr, NULL);
            for object in [self.pictures, self.bus, self.player] {
                if object != 0 {
                    gst_object_unref(object as Ptr);
                }
            }
        }
    }
}
