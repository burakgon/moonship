#![cfg(target_os = "macos")]
//! Sounds made from the bytes of a sound file in memory. Nothing here plays
//! one: that is for a person to hear.

/// A WAVE file of `seconds` of silence: one channel of 16-bit samples,
/// 48 000 a second.
fn silence(seconds: f64) -> Vec<u8> {
    let data = 2 * (seconds * 48_000.0) as u32;
    let header: [&[u8]; 6] = [b"RIFF", &(36 + data).to_le_bytes(), b"WAVEfmt \x10\0\0\0\x01\0\x01\0", &[0x80, 0xbb, 0, 0, 0x00, 0x77, 1, 0, 2, 0, 16, 0], b"data", &data.to_le_bytes()];
    let mut wav = header.concat();
    wav.resize(wav.len() + data as usize, 0);
    wav
}

#[test]
fn a_sound_made_from_a_file_in_memory_lasts_as_long_as_the_file() {
    for seconds in [0.25, 0.5] {
        let sound = macos::sound::Sound::new(&silence(seconds)).expect("AppKit reads a WAVE file");
        assert!((sound.seconds() - seconds).abs() < 0.001, "{} s, not {seconds} s", sound.seconds());
    }
}

#[test]
fn bytes_that_are_not_a_sound_make_none() {
    assert!(macos::sound::Sound::new(b"RIFF, but not a sound").is_err());
}
