//! Short alerts use the PulseAudio client on both PipeWire and PulseAudio.
use super::*;
use std::sync::Arc;

#[repr(C)]
struct Format {
    kind: i32,
    rate: u32,
    channels: u8,
}

library!(c"libpulse-simple.so.0",
    pa_simple_new(server: Ptr, name: *const c_char, direction: i32, device: Ptr, stream: *const c_char, format: *const Format, map: Ptr, attr: Ptr, error: Ptr) -> Ptr;
    pa_simple_write(stream: Ptr, data: *const u8, len: usize, error: Ptr) -> i32;
    pa_simple_drain(stream: Ptr, error: Ptr) -> i32;
    pa_simple_free(stream: Ptr);
);

#[derive(Debug)]
pub struct Sound {
    samples: Arc<[u8]>,
    rate: u32,
    volume: f32,
}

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

    pub fn play(&self) -> bool {
        if handle(c"libpulse-simple.so.0") == 0 {
            return false;
        }
        let samples: Arc<[u8]> = if self.volume < 1. {
            let volume = self.volume;
            let (pairs, _) = self.samples.as_chunks::<2>();
            pairs.iter().flat_map(|pair| ((f32::from(i16::from_le_bytes(*pair)) * volume) as i16).to_le_bytes()).collect()
        } else {
            self.samples.clone()
        };
        let spec = Format {
            kind: 3,
            rate: self.rate,
            channels: 1,
        };
        std::thread::Builder::new()
            .spawn(move || {
                // SAFETY: the worker exclusively owns the stream, with samples
                // and the format kept alive for each synchronous call.
                unsafe {
                    let null = ptr::null_mut();
                    let stream = pa_simple_new(
                        null,
                        c"Moonship".as_ptr(),
                        1,
                        null,
                        c"Alert".as_ptr(),
                        &spec,
                        null,
                        null,
                        null,
                    );
                    if !stream.is_null() {
                        pa_simple_write(stream, samples.as_ptr(), samples.len(), null);
                        pa_simple_drain(stream, null);
                        pa_simple_free(stream);
                    }
                }
            })
            .is_ok()
    }
}
