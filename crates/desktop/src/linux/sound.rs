//! Short alerts use the PulseAudio client on both PipeWire and PulseAudio.
//! One thread plays them, one at a time: a newer sound cuts the one
//! playing, and of a burst only the newest plays.
use super::*;
use std::sync::{Arc, Mutex, mpsc};

#[repr(C)]
struct Format {
    kind: i32,
    rate: u32,
    channels: u8,
}

/// How much the server holds before a write waits: what a newer sound
/// waits for at most before it cuts in. `u32::MAX` is the server's own.
#[repr(C)]
struct Buffer {
    most: u32,
    held: u32,
    before: u32,
    least: u32,
    fragment: u32,
}

library!(c"libpulse-simple.so.0",
    pa_simple_new(server: Ptr, name: *const c_char, direction: i32, device: Ptr, stream: *const c_char, format: *const Format, map: Ptr, attr: *const Buffer, error: Ptr) -> Ptr;
    pa_simple_write(stream: Ptr, data: *const u8, len: usize, error: Ptr) -> i32;
    pa_simple_drain(stream: Ptr, error: Ptr) -> i32;
    pa_simple_flush(stream: Ptr, error: Ptr) -> i32;
    pa_simple_free(stream: Ptr);
);

#[derive(Debug)]
pub struct Sound {
    samples: Arc<[u8]>,
    rate: u32,
    volume: f32,
}

/// A sound to play: its samples, shared with the `Sound` they are of, and
/// how loud.
struct Job {
    samples: Arc<[u8]>,
    rate: u32,
    volume: f32,
}

/// The way to the thread that plays, once it runs.
static PLAYER: Mutex<Option<mpsc::Sender<Job>>> = Mutex::new(None);

impl Sound {
    pub fn new(wave: &[u8]) -> Result<Self, String> {
        if wave.len() <= 44
            || &wave[..4] != b"RIFF"
            || &wave[8..16] != b"WAVEfmt "
            || wave[20..24] != [1, 0, 1, 0]
            || wave[34..36] != [16, 0]
        {
            return Err("expected mono PCM16 WAVE".into());
        }
        let rate = u32::from_le_bytes(wave[24..28].try_into().unwrap());
        if rate == 0 {
            return Err("invalid sample rate".into());
        }
        Ok(Self {
            samples: wave[44..].into(),
            rate,
            volume: 1.,
        })
    }

    /// How loud it plays, from 0 to 1.
    pub fn set_volume(&mut self, volume: f32) {
        self.volume = volume.clamp(0., 1.);
    }

    pub fn seconds(&self) -> f64 {
        self.samples.len() as f64 / 2.0 / f64::from(self.rate)
    }

    /// Plays it in place of any sound playing. Whether it is on its way.
    pub fn play(&self) -> bool {
        if handle(c"libpulse-simple.so.0") == 0 {
            return false;
        }
        send(Job { samples: self.samples.clone(), rate: self.rate, volume: self.volume })
    }
}

/// Gives the thread that plays a sound, starting it where none runs.
fn send(job: Job) -> bool {
    let Ok(mut slot) = PLAYER.lock() else { return false };
    // A thread that ended takes no more: another starts.
    let job = match slot.as_ref() {
        Some(tx) => match tx.send(job) {
            Ok(()) => return true,
            Err(mpsc::SendError(job)) => job,
        },
        None => job,
    };
    let (tx, rx) = mpsc::channel();
    if std::thread::Builder::new().name("sound".into()).spawn(move || play_all(&rx)).is_err() {
        return false;
    }
    let sent = tx.send(job).is_ok();
    *slot = Some(tx);
    sent
}

/// Plays one sound at a time, for as long as the window runs.
fn play_all(rx: &mpsc::Receiver<Job>) {
    let mut next = None;
    loop {
        let job = match next.take() {
            Some(job) => job,
            None => match rx.recv() {
                Ok(job) => job,
                Err(_) => return,
            },
        };
        // Of a burst, the newest alone.
        let job = rx.try_iter().last().unwrap_or(job);
        next = play_one(&job, rx);
    }
}

/// Plays a sound to its end, or until a newer one comes: that one.
fn play_one(job: &Job, rx: &mpsc::Receiver<Job>) -> Option<Job> {
    let spec = Format { kind: 3, rate: job.rate, channels: 1 };
    // A tenth of a second a write, and two held by the server.
    let chunk = (job.rate as usize / 10).max(1) * 2;
    let buffer = Buffer { most: u32::MAX, held: (2 * chunk) as u32, before: u32::MAX, least: u32::MAX, fragment: u32::MAX };
    let null = ptr::null_mut();
    // SAFETY: this thread alone owns the stream; the format and the
    // buffer outlive the call that reads them.
    let stream = unsafe { pa_simple_new(null, c"Moonship".as_ptr(), 1, null, c"Alert".as_ptr(), &spec, null, &buffer, null) };
    if stream.is_null() {
        return None;
    }
    let mut newer = None;
    let mut scaled = Vec::with_capacity(chunk);
    for part in job.samples.chunks(chunk) {
        if let Ok(job) = rx.try_recv() {
            newer = Some(job);
            break;
        }
        let data: &[u8] = if job.volume < 1. {
            scaled.clear();
            let (pairs, _) = part.as_chunks::<2>();
            scaled.extend(pairs.iter().flat_map(|pair| ((f32::from(i16::from_le_bytes(*pair)) * job.volume) as i16).to_le_bytes()));
            &scaled
        } else {
            part
        };
        // SAFETY: the stream is open and `data` lives through the call.
        unsafe { pa_simple_write(stream, data.as_ptr(), data.len(), null) };
    }
    // SAFETY: the stream is open; it is freed once, here.
    unsafe {
        if newer.is_some() {
            pa_simple_flush(stream, null);
        } else {
            pa_simple_drain(stream, null);
        }
        pa_simple_free(stream);
    }
    newer
}
