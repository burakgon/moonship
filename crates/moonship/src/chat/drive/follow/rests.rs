//! The end of a turn that the transcript does not tell: one that was cut, or
//! whose last answer a hook held back. Claude Code's Status says that it
//! rests, and nothing more is written.
use super::Follow;
use std::time::{Duration, Instant};

/// How long it rests, and writes nothing, before its turn is over: its Status
/// can tell of the end before the last answer is written down.
const RESTS: Duration = Duration::from_secs(2);

/// The last sign of work in a turn: by its item, how much of the transcript
/// was read then, and whether one Esc from here stopped it.
#[derive(Debug)]
pub(super) struct Worked {
    turn: String,
    read: u64,
    at: Instant,
    stopped: bool,
}

impl Follow {
    fn works(&self) -> bool {
        matches!(self.told.status.as_str(), "working" | "blocked")
    }

    /// Once it rests, a turn that was stopped from here can be stopped no
    /// more, and is told as that where the transcript does not say how it
    /// ended.
    pub(super) fn no_more_to_stop(&mut self) {
        if !self.works()
            && let Some(turn) = self.stopped.take()
            && let Some(worked) = &mut self.worked
        {
            worked.stopped |= worked.turn == turn;
        }
    }

    /// Ends the turn that runs once Claude Code rested for a moment. Where it
    /// never told a Status, nothing is known of its rest.
    pub(super) fn ends_at_rest(&mut self, now: Instant) {
        let Some(turn) = self.reader.turn().filter(|_| self.told.reports > 0) else { return };
        let (works, read) = (self.works(), self.read);
        match &mut self.worked {
            Some(worked) if worked.turn == turn && !works && worked.read == read => {
                if now.saturating_duration_since(worked.at) >= RESTS {
                    let how = if worked.stopped { "stopped" } else { "done" };
                    self.worked = None;
                    self.reader.finish(how);
                    self.tell();
                }
            }
            worked => {
                let stopped = worked.as_ref().is_some_and(|before| before.turn == turn && before.stopped);
                *worked = Some(Worked { turn, read, at: now, stopped });
            }
        }
    }
}
