//! The end of a turn that the transcript does not tell: one that was cut, or
//! whose last answer a hook held back. Claude Code's Status says that it
//! rests, and nothing more is written.
use super::super::transcript::STOPPED;
use super::{Follow, now_ms};
use std::time::{Duration, Instant};

/// How long it rests, and writes nothing, before its turn is over: its Status
/// can tell of the end before the last answer is written down.
const RESTS: Duration = Duration::from_secs(2);
/// How long after its message was typed the Status may still tell of rest:
/// the hooks of the person's come first, and the files that are kept before
/// it ([`HOLD_MOST`](crate::chat::kept::HOLD_MOST)).
pub(super) const HOOKS: Duration = Duration::from_secs(10);

/// Whether what has this time was written so lately that the Status may not
/// tell of it yet. One from a clock that was ahead tells nothing.
pub(super) fn just_now(when: f64) -> bool {
    (-1_000.0..HOOKS.as_millis() as f64).contains(&(now_ms() - when))
}

/// The last sign of work in a turn: by its item, how much of the transcript
/// was read then, whether the Status said that it works, and whether one Esc
/// from here stopped it. And from when on it is known, and how many reports
/// of its Status there had been.
#[derive(Debug)]
pub(super) struct Worked {
    turn: String,
    read: u64,
    at: Instant,
    works: bool,
    stopped: bool,
    since: Instant,
    reports: u64,
}

impl Follow {
    /// Moonship's mod told that a turn runs at `when`.
    pub(super) fn runs(&mut self, when: f64) {
        self.runs = Some((self.told.reports, when));
    }

    /// Whether Claude Code works, or asks something meanwhile: its Status
    /// says so, or a turn began a moment ago of which that says nothing yet.
    pub(super) fn works(&self) -> bool {
        let unheard = |(reports, when)| reports == self.told.reports && now_ms() - when < RESTS.as_millis() as f64;
        self.told.works() || self.reader.ahead() || self.reader.running() && self.runs.is_some_and(unheard)
    }

    /// Once it rests, a turn that was stopped from here can be stopped no
    /// more, and is told as that where the transcript does not say how it
    /// ended.
    pub(super) fn no_more_to_stop(&mut self) {
        if !self.told.works()
            && let Some(worked) = &mut self.worked
            && self.stopped.take_if(|turn| *turn == worked.turn).is_some()
        {
            worked.stopped = true;
        }
    }

    /// Ends the turn that runs once Claude Code rested for a moment. Where it
    /// never told a Status, nothing is known of its rest. A turn the
    /// transcript never had goes, and its message with it.
    pub(super) fn ends_at_rest(&mut self, now: Instant) {
        let Some(turn) = self.reader.turn().filter(|_| self.told.reports > 0) else { return };
        let (works, read, ahead, rested) = (self.told.works(), self.read, self.reader.ahead(), self.rested());
        match &mut self.worked {
            Some(worked) if worked.turn == turn && !works && worked.read == read => {
                let rests = if ahead && !worked.works { HOOKS } else { RESTS };
                if now.saturating_duration_since(worked.at) >= rests {
                    let (how, stopped) = (if worked.stopped { "stopped" } else { rested }, worked.works || worked.stopped);
                    self.worked = None;
                    if ahead {
                        self.reader.never(stopped.then_some(STOPPED));
                    } else {
                        self.reader.finish(how);
                    }
                    self.tell();
                }
            }
            worked => {
                // It may have worked and rested between two looks at the
                // Status, before the first of them.
                let reports = self.runs.map_or(self.told.reports, |(reports, _)| reports);
                let begun = || Worked { turn: turn.clone(), read, at: now, works, stopped: false, since: now, reports };
                let mut last = worked.take().filter(|before| before.turn == turn).unwrap_or_else(begun);
                (last.read, last.at, last.works) = (read, now, last.works || works);
                *worked = Some(last);
            }
        }
    }

    /// `words` stand in the prompt: where they are the message typed last, and
    /// Claude Code went to rest over it, it was stopped before it answered and
    /// put them back there. What was sent from a chat and stopped there is not
    /// left in both places.
    pub(super) fn stands_again(&mut self, words: &str) {
        let Some(worked) = self.worked.as_ref().filter(|worked| !self.told.works() && self.reader.turn().as_ref() == Some(&worked.turn)) else { return };
        // It stands there also right before Return is through.
        if !worked.works && self.told.reports == worked.reports && worked.since.elapsed() < RESTS {
            if !words.is_empty() {
                self.look_at_prompt(Instant::now());
            }
            return;
        }
        let stopped = worked.stopped || self.stopped.as_ref() == Some(&worked.turn);
        let Some(ours) = self.reader.taken_back(words) else { return };
        self.worked = None;
        if ours && stopped {
            self.takes_out(words);
        }
        self.tell();
    }
}
