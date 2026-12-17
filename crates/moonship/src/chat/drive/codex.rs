//! Codex, at the server in the background that every Codex of a user
//! speaks with (ADR 0023): `joined` joins a conversation there, the one a
//! Codex in a Terminal has or a chat's own (`own`); `items` is what it
//! tells. Item ids are Codex's own.
//!
//! Not offered yet: set `PROVEN` once a real turn with an approval has run
//! through a chat's own; until then `moonship chat --agent codex
//! --unproven` starts one, for tests.

pub mod items;
pub mod joined;
pub mod own;

pub const PROVEN: bool = false;
