//! The platform interface used by the App. Neither the Core nor the
//! Keeper needs a display, an audio device or a running desktop.
#[cfg(target_os = "macos")]
pub use macos::{
    aloud, appkit as window, browser, canvas, cf::locale, color, direct, drag, film, font, glass, metal as graphics, notify, objc::autoreleasepool, pdf, plist, png,
    audio, keychain, snap, sound, speech, spell, svg, trash, web,
};

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::*;
