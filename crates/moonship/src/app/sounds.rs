//! The Alerts' sounds, made here from a few numbers each rather than kept
//! as sound files: struck tones whose higher partials fade first, as a
//! bell's or a glass's do.

use std::f64::consts::{PI, TAU};

use super::alerts::Sound;

/// Samples a second: a quarter of a CD's, which holds the highest partial,
/// 4.2 times A5 or 3.7 kHz, with room to spare under half of it. The
/// sound is the same as at 48 000; its file, a quarter the size, is what
/// the bundle keeps for the notifications to play.
const RATE: u32 = 11_025;
/// How long the end fades to silence over.
const FADE: f64 = 0.015;

/// A struck tone: when it starts, its pitch, and how fast it fades.
struct Note {
    at: f64,
    hz: f64,
    decay: f64,
}

/// How a sound is made: its notes; the partials each has, as multiples of
/// its pitch and their strengths, each fading as much faster as it is
/// higher; how fast a note comes in; how long the sound lasts; its peak.
struct Recipe {
    notes: &'static [Note],
    partials: &'static [(f64, f64)],
    attack: f64,
    seconds: f64,
    peak: f64,
}

fn recipe(sound: Sound) -> Recipe {
    match sound {
        // Two notes rising a fourth, E5 then A5, bright: come.
        Sound::Blocked => Recipe {
            notes: &[Note { at: 0.0, hz: 659.26, decay: 0.12 }, Note { at: 0.11, hz: 880.0, decay: 0.15 }],
            partials: &[(1.0, 1.0), (2.0, 0.3), (3.0, 0.1), (4.2, 0.04)],
            attack: 0.004,
            seconds: 0.45,
            peak: 0.5,
        },
        // One soft note, G5, coming in slower and fading long: finished,
        // or a plan that stopped, which is no failure.
        Sound::Done | Sound::Limit => Recipe {
            notes: &[Note { at: 0.0, hz: 783.99, decay: 0.16 }],
            partials: &[(1.0, 1.0), (2.0, 0.12)],
            attack: 0.008,
            seconds: 0.4,
            peak: 0.25,
        },
        // Two lower notes falling a tritone, A4 then E♭4, duller: wrong.
        Sound::Error => Recipe {
            notes: &[Note { at: 0.0, hz: 440.0, decay: 0.09 }, Note { at: 0.12, hz: 311.13, decay: 0.12 }],
            partials: &[(1.0, 1.0), (2.0, 0.4), (3.0, 0.25), (5.0, 0.1)],
            attack: 0.004,
            seconds: 0.42,
            peak: 0.45,
        },
    }
}

/// The sound as a WAVE file: one channel of 16-bit samples, from silence
/// to silence.
pub fn wav(sound: Sound) -> Vec<u8> {
    let recipe = recipe(sound);
    let count = (recipe.seconds * f64::from(RATE)) as usize;
    let last = (count - 1) as f64 / f64::from(RATE);
    let raw: Vec<f64> = (0..count)
        .map(|i| {
            let t = i as f64 / f64::from(RATE);
            let left = (last - t).min(FADE) / FADE;
            recipe.notes.iter().map(|note| tone(note, &recipe, t - note.at)).sum::<f64>() * rise(left)
        })
        .collect();
    let scale = recipe.peak * f64::from(i16::MAX) / raw.iter().fold(0.0, |peak: f64, s| peak.max(s.abs()));
    let data = 2 * count as u32;
    let mut wav = Vec::with_capacity(44 + 2 * count);
    for field in [&b"RIFF"[..], &(36 + data).to_le_bytes(), b"WAVEfmt ", &16u32.to_le_bytes()] {
        wav.extend_from_slice(field);
    }
    // PCM, one channel, the rate, bytes a second, bytes a sample, bits.
    for field in [&1u16.to_le_bytes()[..], &1u16.to_le_bytes(), &RATE.to_le_bytes(), &(2 * RATE).to_le_bytes(), &2u16.to_le_bytes(), &16u16.to_le_bytes()] {
        wav.extend_from_slice(field);
    }
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data.to_le_bytes());
    for sample in raw {
        wav.extend_from_slice(&((sample * scale).round() as i16).to_le_bytes());
    }
    wav
}

/// A note's tone, `t` after it starts.
fn tone(note: &Note, recipe: &Recipe, t: f64) -> f64 {
    if t < 0.0 {
        return 0.0;
    }
    let attack = rise((t / recipe.attack).min(1.0));
    recipe.partials.iter().map(|&(multiple, strength)| strength * (TAU * note.hz * multiple * t).sin() * (-t * multiple / note.decay).exp()).sum::<f64>() * attack
}

/// From 0 to 1 as `x` goes from 0 to 1, smoothly at both ends.
fn rise(x: f64) -> f64 {
    0.5 - 0.5 * (PI * x).cos()
}

/// Plays the Alerts' sounds, each made the first time it sounds.
#[derive(Debug, Default)]
pub struct Player {
    made: [Option<desktop::sound::Sound>; 4],
    /// The person's own sound, by the file the settings named when it was
    /// read: none where it did not read or play.
    own: Option<(std::path::PathBuf, Option<desktop::sound::Sound>)>,
    /// A file being read off the window's thread.
    reading: Option<(std::path::PathBuf, std::sync::mpsc::Receiver<Option<Vec<u8>>>)>,
}

/// The largest sound file of the person's own that is read.
const OWN_MOST: u64 = 8 << 20;

impl Player {
    /// Plays a sound at a loudness from 0 to 100.
    pub fn play_at(&mut self, sound: Sound, volume: u8) {
        self.play_with(sound, f32::from(volume.min(100)) / 100.);
    }

    /// Reads the person's own sound file off the window's thread where the
    /// settings name another than the one read: a file in a folder the
    /// system keeps elsewhere may take long to come. Until it is read the
    /// window plays its own sounds.
    pub fn want_own(&mut self, path: Option<&std::path::Path>, waker: &desktop::window::Waker) {
        let Some(path) = path else {
            (self.own, self.reading) = (None, None);
            return;
        };
        if self.own.as_ref().is_some_and(|(was, _)| was == path) || self.reading.as_ref().is_some_and(|(was, _)| was == path) {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let (file, waker) = (path.to_owned(), waker.clone());
        let spawned = std::thread::Builder::new().name("sound file".into()).spawn(move || {
            let _ = tx.send(crate::notifications::read_limited(&file, OWN_MOST));
            waker.wake();
        });
        if spawned.is_ok() {
            self.reading = Some((path.to_owned(), rx));
        }
    }

    /// Takes in a file that was read: its sound, kept in memory.
    pub fn take_own(&mut self) {
        let Some((path, rx)) = &self.reading else { return };
        let bytes = match rx.try_recv() {
            Ok(bytes) => bytes,
            Err(std::sync::mpsc::TryRecvError::Empty) => return,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => None,
        };
        let sound = bytes.and_then(|bytes| match desktop::sound::Sound::new(&bytes) {
            Ok(sound) => Some(sound),
            Err(reason) => {
                eprintln!("moonship: cannot play {}: {reason}", path.display());
                None
            }
        });
        self.own = Some((path.clone(), sound));
        self.reading = None;
    }

    /// Plays the person's own sound at a loudness from 0 to 100, from
    /// memory: false where the file `path` names is not read yet or did not
    /// play, for the window to play its own.
    pub fn play_own(&mut self, path: &std::path::Path, volume: u8) -> bool {
        let Some((was, Some(own))) = &mut self.own else { return false };
        if was != path {
            return false;
        }
        own.set_volume(f32::from(volume.min(100)) / 100.);
        own.play()
    }

    fn play_with(&mut self, sound: Sound, volume: f32) {
        let made = &mut self.made[sound as usize];
        if made.is_none() {
            match desktop::sound::Sound::new(&wav(sound)) {
                Ok(new) => *made = Some(new),
                Err(reason) => eprintln!("moonship: cannot make the {} sound: {reason}", sound.name()),
            }
        }
        if let Some(made) = made
            && !{
                made.set_volume(volume);
                made.play()
            }
        {
            eprintln!("moonship: could not play the {} sound", sound.name());
        }
    }
}

/// The `sound` command: writes a sound to a WAVE file, or plays it here
/// and waits for it to end.
pub fn run(name: &str, file: Option<&str>) -> Result<(), String> {
    let sound = Sound::of(name).ok_or_else(|| format!("no sound called {name}: there are blocked, done and error"))?;
    let wav = wav(sound);
    match file {
        Some(path) => std::fs::write(path, wav).map_err(|e| format!("cannot write {path}: {e}")),
        None => desktop::autoreleasepool(|| {
            let sound = desktop::sound::Sound::new(&wav)?;
            if !sound.play() {
                return Err(format!("could not play the {name} sound"));
            }
            std::thread::sleep(std::time::Duration::from_secs_f64(sound.seconds() + 0.05));
            Ok(())
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_partial_is_well_under_half_the_rate() {
        for sound in [Sound::Blocked, Sound::Done, Sound::Error] {
            let recipe = recipe(sound);
            let highest = recipe.notes.iter().flat_map(|note| recipe.partials.iter().map(move |&(multiple, _)| note.hz * multiple)).fold(0.0, f64::max);
            assert!(highest < 0.75 * f64::from(RATE) / 2.0, "{} reaches {highest} Hz", sound.name());
        }
    }
}
