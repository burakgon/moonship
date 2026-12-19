//! Alerts: the short sounds the App plays when an Agent comes to need the
//! user, unless the user sees it.

use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

/// How long an Alert waits for others that come with it, to sound once
/// with them.
pub const MERGE: Duration = Duration::from_millis(150);

/// What an Alert sounds like: a sound for each Status that needs the user,
/// in order of urgency.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Sound {
    Done,
    /// An agent's plan stopped its turn (0.29): Done's soft note, rung as
    /// its own kind says.
    Limit,
    Error,
    Blocked,
}

impl Sound {
    /// The sound of a Status that needs the user; None for the others.
    pub fn of(status: &str) -> Option<Sound> {
        match status {
            "done" => Some(Sound::Done),
            "limit" => Some(Sound::Limit),
            "error" => Some(Sound::Error),
            "blocked" => Some(Sound::Blocked),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Sound::Done => "done",
            Sound::Limit => "limit",
            Sound::Error => "error",
            Sound::Blocked => "blocked",
        }
    }
}

impl Sound {
    /// The file of it the bundle keeps, for a notification to play.
    pub fn file(self) -> &'static str {
        match self {
            Sound::Done | Sound::Limit => "done.wav",
            Sound::Error => "error.wav",
            Sound::Blocked => "blocked.wav",
        }
    }
}

/// An Alert: its sound, and the Terminals whose Agents it is for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Alert {
    pub sound: Sound,
    pub ids: Vec<u32>,
}

/// A Terminal's Agent as the Alerts hear of it.
pub struct Heard<'a> {
    pub id: u32,
    /// How many times it has come to need the user: it only rises, unless a
    /// Core comes back from a crash having counted less.
    pub marks: u64,
    pub status: &'a str,
}

/// Hears each time an Agent comes to need the user, and what sounds.
#[derive(Debug, Default)]
pub struct Alerts {
    /// How many times each Terminal's Agent had come to need the user, as
    /// last heard.
    heard: HashMap<u32, u64>,
    /// The Terminals of the first Sidebar told whose Agents are not heard
    /// of yet: what they came to before the App opened sounds not. None
    /// until the first Sidebar is told.
    first: Option<HashSet<u32>>,
    /// Alerts waiting for those that come with them: each Terminal's sound,
    /// and when the first came.
    waiting: Vec<(Sound, u32)>,
    since: Option<Instant>,
}

impl Alerts {
    /// Hears, `now`, of the Terminals in the Sidebar, `ids`, and of their
    /// Agents; `seen` says whether the user sees a Terminal. Returns whether
    /// an Alert began to wait: it is due a `MERGE` later.
    pub fn hear<'a>(&mut self, ids: &[u32], agents: impl IntoIterator<Item = Heard<'a>>, seen: impl Fn(u32) -> bool, now: Instant) -> bool {
        let first = self.first.get_or_insert_with(|| ids.iter().copied().collect());
        let waited = self.since.is_some();
        let mut present = HashSet::new();
        for agent in agents {
            present.insert(agent.id);
            let before = match self.heard.get(&agent.id) {
                Some(&before) => before,
                None if first.remove(&agent.id) => agent.marks,
                None => 0,
            };
            // Counted less, by a Core back from a crash: from there it counts.
            self.heard.insert(agent.id, agent.marks);
            if agent.marks > before
                && let Some(sound) = Sound::of(agent.status)
                && !seen(agent.id)
            {
                self.waiting.push((sound, agent.id));
                self.since.get_or_insert(now);
            }
        }
        self.heard.retain(|id, _| present.contains(id));
        !waited && self.since.is_some()
    }

    /// The Alert due `now`, if one is: the Alerts that came together, as one
    /// with the most urgent sound.
    pub fn due(&mut self, now: Instant) -> Option<Alert> {
        if self.since.is_none_or(|since| now < since + MERGE) {
            return None;
        }
        self.since = None;
        let sound = self.waiting.iter().map(|&(sound, _)| sound).max()?;
        let mut ids: Vec<u32> = self.waiting.drain(..).map(|(_, id)| id).collect();
        ids.sort_unstable();
        ids.dedup();
        Some(Alert { sound, ids })
    }
}
