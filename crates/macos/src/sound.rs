//! Short sounds, made from the bytes of a sound file in memory and played
//! by AppKit's `NSSound`.

use crate::objc::{self, Retained, methods};
use crate::{cf, os};

methods! {
    fn init_with_data(data: objc::Id) -> objc::Id = Instance c"NSSound" c"initWithData:";
    fn play() -> bool = Instance c"NSSound" c"play";
    fn stop() -> bool = Instance c"NSSound" c"stop";
    fn duration() -> f64 = Instance c"NSSound" c"duration";
    fn set_volume(volume: f32) = Instance c"NSSound" c"setVolume:";
}

/// A sound, ready to play.
#[derive(Debug)]
pub struct Sound(Retained);

impl Sound {
    /// The sound in the bytes of a sound file, such as a WAVE file.
    pub fn new(file: &[u8]) -> Result<Sound, String> {
        os()?;
        let class = objc::class(c"NSSound").ok_or("no NSSound")?;
        let data = cf::data(file)?;
        // SAFETY: a fresh NSSound, given data it keeps; the sound is owned,
        // or nil when AppKit cannot read the data.
        let sound = unsafe { Retained::take(init_with_data(cf::alloc(class), data.as_id())) };
        sound.map(Sound).ok_or_else(|| "not a sound AppKit can read".into())
    }

    /// How long the sound lasts.
    pub fn seconds(&self) -> f64 {
        // SAFETY: an NSSound.
        unsafe { duration(self.0.id()) }
    }

    /// Plays the sound from its start, cutting itself short if it was
    /// playing; it plays on, and this returns at once. False if AppKit
    /// would not play it.
    pub fn play(&self) -> bool {
        // SAFETY: an NSSound.
        unsafe {
            stop(self.0.id());
            play(self.0.id())
        }
    }

    /// How loud it plays, from 0 to 1.
    pub fn set_volume(&mut self, volume: f32) {
        // SAFETY: an NSSound.
        unsafe { set_volume(self.0.id(), volume.clamp(0., 1.)) }
    }
}
