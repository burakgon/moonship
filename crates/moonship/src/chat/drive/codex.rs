//! Codex, at the server in the background that every Codex of a user
//! speaks with (ADR 0023): `joined` joins a conversation there, the one a
//! Codex in a Terminal has or a chat's own (`own`); `items` is what it
//! tells. Item ids are Codex's own.

pub mod items;
pub mod joined;
pub mod own;
