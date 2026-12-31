#![cfg(target_os = "macos")]
//! The parts of macOS that Moonship's App uses, declared by hand: the
//! Objective-C runtime, Core Foundation, CoreGraphics, CoreText, ImageIO,
//! Metal and AppKit (ADR-0001). The App's only unsafe code lives here.
//!
//! The frameworks are loaded the first time they are needed, never by the
//! Core or the Keeper. Every Objective-C method is declared once and
//! checked against the runtime by the tests (`tests/signatures.rs`); the C
//! functions are copied from the SDK's headers.

pub mod aloud;
pub mod appkit;
pub mod audio;
pub mod block;
pub mod browser;
pub mod canvas;
pub mod cf;
pub mod color;
pub mod direct;
mod dispatch;
mod dl;
pub mod drag;
pub mod film;
pub mod font;
mod frame;
pub mod frameworks;
pub mod glass;
pub mod keychain;
pub mod metal;
pub mod notify;
pub mod objc;
mod pasted;
pub mod plist;
pub mod pdf;
pub mod png;
pub mod reader;
pub mod snap;
pub mod sound;
pub mod speech;
pub mod spell;
pub mod svg;
pub mod trash;
mod tip;
pub mod web;

pub use frameworks::os;

/// Every Objective-C method this crate sends, for the tests to check.
pub fn signatures() -> impl Iterator<Item = &'static objc::Signature> {
    // Speech, AVFAudio, ScreenCaptureKit, WebKit and AVFoundation are opened
    // only when wanted: for their classes.
    let _ = (speech::frameworks(), snap::frameworks(), web::opened(), film::opened(), glass::opened());
    [
        cf::SIGNATURES,
        metal::SIGNATURES,
        appkit::SIGNATURES,
        appkit::CALLBACKS,
        appkit::DELEGATE_CALLBACKS,
        notify::SIGNATURES,
        pasted::SIGNATURES,
        reader::SIGNATURES,
        notify::DELEGATE_CALLBACKS,
        aloud::SIGNATURES,
        film::SIGNATURES,
        glass::SIGNATURES,
        snap::SIGNATURES,
        sound::SIGNATURES,
        speech::SIGNATURES,
        speech::newer(),
        spell::SIGNATURES,
        svg::SIGNATURES,
        trash::SIGNATURES,
        keychain::SIGNATURES,
        web::SIGNATURES,
        web::CALLBACKS[0],
        web::CALLBACKS[1],
        web::CALLBACKS[2],
    ]
    .into_iter()
    .flatten()
}
