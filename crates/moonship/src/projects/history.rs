//! A small, private transcript per bot. Keep the actual Ask receipts and
//! answers, never a terminal rendering or the provider's raw output.
use super::bots;
use crate::consult::{self, State, Turn};
use crate::restore;
use crate::wire::{Reader, Writer};
use std::path::{Path, PathBuf};

const VERSION: u8 = 1;
const MAX_BYTES: usize = 256 << 10;
pub(super) const STORAGE: &str = "Cannot save this bot’s history. Check the Moonship state folder.";

pub(super) struct Transcript {
    path: PathBuf,
    pub turns: Vec<Turn>,
    pub unavailable: bool,
}

impl Transcript {
    pub fn open(catalog: &Path, id: &str) -> Self {
        let mut file = catalog.as_os_str().to_owned();
        file.push(format!(".{id}.history"));
        let path = PathBuf::from(file);
        let turns = match super::catalog::read_private(&path, MAX_BYTES) {
            Ok(None) => Some(Vec::new()),
            Ok(Some(bytes)) => decode(&bytes, id),
            Err(_) => None,
        };
        Self { path, unavailable: turns.is_none(), turns: turns.unwrap_or_default() }
    }

    pub fn remove(self) -> Result<(), String> {
        match std::fs::remove_file(self.path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(_) => Err("Bot removed. Cannot delete its history from the Moonship state folder.".into()),
        }
    }

    fn encode(&self) -> Vec<u8> {
        let mut w = Writer::default();
        w.tag(VERSION);
        Turn::write_all(&mut w, &self.turns);
        w.finish()
    }

    /// At most one open Ask. Updating by receipt also makes a repeated
    /// Report from a reconnecting Helper harmless.
    pub fn record(&mut self, turn: &Turn) {
        if self.unavailable {
            return;
        }
        if let Some(existing) = self.turns.iter_mut().find(|t| t.id == turn.id) {
            if existing == turn || !existing.open() {
                return;
            }
            if existing.state == State::NeedsInput && turn.state == State::Cancelled {
                // Keep the question a person actually saw when a Terminal
                // closes or they dismiss it without answering.
                existing.state = State::Cancelled;
                if existing.answer.len() + 2 + turn.answer.len() <= consult::ANSWER {
                    existing.answer.push_str("\n\n");
                    existing.answer.push_str(&turn.answer);
                }
            } else {
                existing.clone_from(turn);
            }
        } else {
            if let Some(previous) = self.turns.last_mut()
                && previous.state == State::NeedsInput
            {
                previous.state = State::Clarified;
            }
            self.turns.push(turn.clone());
        }
        let mut bytes = self.encode();
        while self.turns.len() > consult::RETAIN || (self.turns.len() > 1 && bytes.len() > MAX_BYTES) {
            self.turns.remove(0);
            self.turns[0].history_shortened = true;
            bytes = self.encode();
        }
        self.unavailable = bytes.len() > MAX_BYTES || restore::write(&self.path, &bytes).is_err();
    }

    pub fn context(&self, current: &Turn) -> Vec<Turn> {
        let mut history = self
            .turns
            .iter()
            .filter(|t| t.id != current.id && !t.open() && t.question.agent == current.question.agent)
            .filter(|t| bots::target(&t.question) == bots::target(&current.question))
            .cloned()
            .collect::<Vec<_>>();
        let mut turn = current.clone();
        turn.history_shortened |= self.turns.first().is_some_and(|t| t.history_shortened);
        history.push(turn);
        history
    }
}

fn decode(bytes: &[u8], id: &str) -> Option<Vec<Turn>> {
    let mut r = Reader(bytes);
    if r.u32()? as usize != r.0.len() || r.u8()? != VERSION {
        return None;
    }
    let turns = Turn::read_all(&mut r)?;
    let mut receipts = std::collections::BTreeSet::new();
    for turn in &turns {
        if !super::valid_id(&turn.id)
            || !receipts.insert(&turn.id)
            || bots::target(&turn.question).is_none_or(|(saved, _)| saved != id)
            || turn.question.check().is_err()
            || !turn.user
            || turn.answer.len() > consult::ANSWER
            || !crate::directory::valid_name(&turn.question.agent)
        {
            return None;
        }
    }
    r.end(turns)
}
