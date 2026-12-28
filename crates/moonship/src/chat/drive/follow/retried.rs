//! That Claude Code asks its servers again after a failure, how often it
//! does, and when next (0.53). Its record has nothing of that until it is over,
//! so the line over its prompt is read, where a turn runs and nothing has
//! come for a while. A chat of Moonship's own is told it (`claude::retries`),
//! and says it in the same words.
use super::super::claude::tries;
use super::super::prompt;
use super::{Follow, now_ms};
use crate::chat::js::J;
use std::time::{Duration, Instant};

/// How long nothing came before the screen is looked at, and how often then.
const QUIET: Duration = Duration::from_secs(3);
const AGAIN: Duration = Duration::from_secs(2);

#[derive(Debug, Default)]
pub(super) struct Retried {
    /// How far the record was read, and when more of the turn came last.
    read: u64,
    stirred: Option<Instant>,
    looked: Option<Instant>,
    /// What is said of it: which try in words, and when that is.
    said: Option<(String, f64)>,
}

impl Follow {
    /// Something came of the turn that runs.
    pub(super) fn stirs(&mut self) {
        self.retried.stirred = Some(Instant::now());
        self.retried.said = None;
    }

    fn may_retry(&self) -> bool {
        self.chosen.seen() && self.reader.running() && self.reader.waits_for_answer() && self.told.status != "blocked" && self.told.works()
    }

    pub(super) fn retries_wake(&self) -> Option<Instant> {
        let quiet = self.retried.stirred? + QUIET;
        self.may_retry().then(|| self.retried.looked.map_or(quiet, |looked| quiet.max(looked + AGAIN)))
    }

    pub(super) fn looks_whether_it_retries(&mut self, now: Instant) {
        if self.retried.read != self.read || self.retried.stirred.is_none() {
            self.retried.read = self.read;
            self.stirs();
        }
        if !self.may_retry() {
            if self.retried.said.take().is_some() {
                self.tell_state();
            }
            return;
        }
        if self.retries_wake().is_none_or(|at| now < at) {
            return;
        }
        self.retried.looked = Some(now);
        let Some(screen) = self.screen().ok().filter(|screen| !screen.modes().synchronized) else { return };
        let said = prompt::retries(&screen).map(|(why, tried, of, seconds)| {
            let words = tries(why, Some((tried, of)));
            // The same try, counted down a second less each second: it is at
            // the time that was told first.
            match self.retried.said.take().filter(|(before, _)| *before == words) {
                Some(before) => before,
                None => (words, now_ms() + seconds * 1000.),
            }
        });
        self.retried.said = said;
        self.tell_state();
    }

    /// What the state says of it: nothing takes away what was said.
    pub(super) fn retries_state(&self) -> [(&'static str, J); 2] {
        match &self.retried.said {
            Some((words, until)) => [("doing", J::from(words.as_str())), ("until", J::from(until.round()))],
            None => [("doing", J::Null), ("until", J::Null)],
        }
    }
}
