//! What carries every link of Moonship (ADR-0087): between computers, and
//! between a phone and a computer. Each has a key, which is what the others
//! know it by, and one endpoint of iroh's (QUIC), which finds the way there
//! and changes over by itself when a network changes.
//!
//! The computers run it as a program of its own, `moonship-link`; the apps of
//! the phones have it inside (`phone/`).

mod choice;
mod names;
mod pace;
pub mod pack;
pub mod road;
mod router;
pub mod stream;
pub mod way;

pub use iroh::{EndpointId, RelayUrl, SecretKey};
pub use {serde_json, tokio};
