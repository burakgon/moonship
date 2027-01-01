//! Going back while the agent works (0.55): it is stopped first, as its person
//! would stop it, and the conversation goes back as it was asked once it rests.
//! Nothing is taken back where it does not stop.

use super::*;
use crate::chat::drive::open::Refusal;

/// How long it has to stop before its program is ended, where that is the
/// chat's own, which starts again with the next message; and in all.
const SOFT: Duration = Duration::from_secs(3);
const MOST: Duration = Duration::from_secs(10);

#[derive(Debug)]
pub(super) struct Stops {
    pub(super) fd: RawFd,
    pub(super) key: String,
    /// What was asked.
    value: J,
    hard: Option<Instant>,
    until: Instant,
}

impl Stops {
    pub(super) fn wake(&self) -> Instant {
        self.hard.map_or(self.until, |hard| hard.min(self.until))
    }

    /// Its time is up, as after a while.
    #[cfg(test)]
    pub(super) fn ends_now(&mut self) {
        self.until = Instant::now();
    }

    #[cfg(test)]
    pub(super) fn hard_now(&mut self) {
        self.hard = Some(Instant::now());
    }
}

impl Host {
    /// Stops the agent for the going back that `value` asks for, where it can
    /// be gone back to that message at all.
    pub(super) fn stops_first(&mut self, fd: RawFd, key: &str, value: &J) -> Result<(), Refusal> {
        self.talk.may_go_back(self.driver.as_ref())?;
        self.talk.back_point(value.str("id").unwrap_or_default(), self.driver.as_ref(), true)?;
        self.talk.stops_to_go_back(self.driver.as_mut())?;
        let now = Instant::now();
        let hard = (!self.driver.follows()).then(|| now + SOFT);
        self.taking.stops = Some(Stops { fd, key: key.to_owned(), value: value.clone(), hard, until: now + MOST });
        Ok(())
    }

    /// Goes back once the agent it was stopped for rests.
    pub(super) fn goes_back_stopped(&mut self) {
        let now = Instant::now();
        let Some(stops) = &mut self.taking.stops else { return };
        if self.talk.is_still(self.driver.as_ref()).is_err() {
            if now >= stops.until {
                let (fd, key) = (stops.fd, std::mem::take(&mut stops.key));
                self.taking.stops = None;
                let why = format!("{} did not stop, so nothing was changed.", self.talk.named());
                self.answer_there(fd, &key, Err(why.into()));
            } else if stops.hard.take_if(|hard| now >= *hard).is_some() {
                let _ = self.driver.stop(true);
            }
            return;
        }
        let Some(Stops { fd, key, value, .. }) = self.taking.stops.take() else { return };
        let id = value.str("id").unwrap_or_default();
        // Stopped before it was read, it is the person's again.
        let result = match self.talk.not_read(id) {
            Some(words) => words.map(Some).map_err(Into::into),
            None if self.driver.follows() => self.back_there(fd, &key, id, value.flag("files"), value.flag("all")).map(|()| None),
            None => self.rewind(fd, &key, &value),
        };
        if let Some(answer) = result.transpose() {
            self.answer_there(fd, &key, answer);
        }
    }
}
