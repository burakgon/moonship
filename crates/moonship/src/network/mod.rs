//! The computers and phones of one person as one network: who each of them
//! is, what is connected with what, and what a phone may reach through this
//! computer.
//!
//! - `picture`: what the map in Settings shows and `moonship network` tells.
//! - `message`: what a phone and a computer say to each other about it.
//! - `records`: what is kept of each phone.

pub mod message;
pub mod picture;
pub mod records;

use picture::{Id, Picture};

/// What a person changes on the map, or an agent asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    /// These two are connected from now on: a phone with a computer, or this
    /// computer with one that was disconnected.
    Connect(Id, Id),
    Disconnect(Id, Id),
    /// The phone has all computers, also one that is added later. Or no
    /// longer all: it keeps those that are here now.
    All(Id, bool),
    /// Every phone has all computers, and every computer that a person
    /// disconnected is connected.
    Everything,
    /// A person's name for a phone. An empty one: what it calls itself.
    Rename(Id, String),
    /// The phone is not known here any more, and reaches nothing here.
    Remove(Id),
    /// A person's answer to an agent's question, by its number.
    Answer(u64, bool),
}

/// Everything as it stands now. It reads files and asks the Core: never on
/// the window's own thread.
pub fn picture() -> Picture {
    Picture::default()
}

/// Makes a change, or says in a sentence why it could not be made. It writes
/// files and may wait for another computer: never on the window's own thread.
pub fn change(_change: Change) -> Result<(), String> {
    Err("Moonship cannot change this yet.".into())
}
