//! When a workspace is read again. Something has to happen for that: there
//! is a timer only while an agent works in sight, or while checks run.
use std::collections::HashMap;
use std::time::{Duration, Instant};

const WORKING: Duration = Duration::from_secs(4);
const CHECKS: Duration = Duration::from_secs(30);
/// How old a look at GitHub gets before coming back is a reason for another.
const OLD: Duration = Duration::from_secs(60);
/// How long a shell prints nothing before what it ran counts as done, and
/// the pauses between two reads for one that goes on printing.
const QUIET: Duration = Duration::from_millis(400);
const SHORT: Duration = Duration::from_secs(1);
const LONG: Duration = Duration::from_secs(30);

/// What is told of the programs in a workspace, to see what happens there.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Pulse {
    pub branch: String,
    /// Each Terminal's program, and whether that ended.
    pub programs: Vec<(u32, String, bool)>,
    /// The agents that work, and those that ask something.
    pub working: Vec<u32>,
    pub asking: Vec<u32>,
    /// The row each shell in sight is at. Nobody tells when a command in it
    /// ends, but then it is further down than where the command was typed.
    pub rows: Vec<(u32, u64)>,
}

impl Pulse {
    /// Whether what happened since can have changed a file or the branch. An
    /// agent that starts to work has not done anything yet.
    fn moved(&self, before: &Pulse) -> bool {
        self.branch != before.branch
            || self.programs != before.programs
            || before.working.iter().any(|id| !self.working.contains(id))
            || self.asking.iter().any(|id| !before.asking.contains(id))
    }
}

/// How the workspace is looked at.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sight {
    /// Its panel shows Changes, in a window that is on screen.
    pub panel: bool,
    /// The window has the keys.
    pub active: bool,
    /// It has them, or stands in sight beside another of Moonship's that
    /// has them.
    pub keeps_up: bool,
    /// Checks run on its pull request.
    pub checks: bool,
    /// There is something to ask GitHub.
    pub github: bool,
}

#[derive(Debug)]
pub struct Clock {
    pulse: Pulse,
    sight: Sight,
    /// When each was last asked for.
    here: Option<Instant>,
    there: Option<Instant>,
    due: (bool, bool),
    rows: HashMap<u32, u64>,
    /// When a shell last went on to another row, and the pause it gets.
    stirred: Option<Instant>,
    pause: Duration,
    /// How often it is looked at while an agent works in sight.
    regular: Duration,
}

impl Default for Clock {
    fn default() -> Self {
        Self {
            pulse: Pulse::default(),
            sight: Sight::default(),
            here: None,
            there: None,
            due: (false, false),
            rows: HashMap::new(),
            stirred: None,
            pause: SHORT,
            regular: WORKING,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    /// At the folder and Git.
    Here,
    /// At GitHub as well.
    There,
}

impl Clock {
    /// One that looks this often while an agent works, and else as every
    /// other does.
    pub fn each(regular: Duration) -> Self {
        Self { regular, ..Self::default() }
    }

    /// Whether an agent of the workspace is at work.
    pub fn working(&self) -> bool {
        !self.pulse.working.is_empty()
    }

    /// The workspace comes to the front.
    pub fn arrive(&mut self, now: Instant, pulse: Pulse, sight: Sight) {
        self.rows.extend(pulse.rows.iter().copied());
        (self.pulse, self.sight) = (pulse, sight);
        self.back(now);
    }

    /// The user or its computer was away. Anything can have happened.
    pub fn back(&mut self, now: Instant) {
        self.due.0 = true;
        self.due.1 |= self.there.is_none_or(|last| now.duration_since(last) >= OLD);
    }

    /// Nothing looks at it any more. What was due then is no matter later.
    pub fn leave(&mut self) {
        (self.due, self.stirred) = ((false, false), None);
    }

    /// What was told of it since, and how it is looked at now.
    pub fn follow(&mut self, now: Instant, pulse: Pulse, sight: Sight) {
        let before = std::mem::replace(&mut self.sight, sight);
        if sight.active && !before.active || sight.panel && !before.panel {
            self.back(now);
        }
        // What one did that was not in sight before is not known either.
        for &(id, row) in &pulse.rows {
            if self.rows.insert(id, row) != Some(row) {
                self.stirred = Some(now);
            }
        }
        if pulse != self.pulse {
            self.due.0 |= pulse.moved(&self.pulse);
            self.pulse = pulse;
        }
    }

    /// Something was done with it.
    pub fn again(&mut self, look: Look) {
        match look {
            Look::Here => self.due.0 = true,
            Look::There => self.due.1 = true,
        }
    }

    pub fn asked(&mut self, look: Look, now: Instant) {
        match look {
            Look::Here => {
                // One that goes on printing gets longer and longer pauses.
                if self.stirred.take().is_some() && !self.due.0 {
                    self.pause = (self.pause * 2).min(LONG);
                }
                (self.here, self.due.0) = (Some(now), false);
            }
            Look::There => (self.there, self.due.1) = (Some(now), false),
        }
    }

    /// The pause between two looks starts with the answer: a large
    /// repository gets one, too.
    pub fn answered(&mut self, look: Look, now: Instant, changed: bool) {
        match look {
            Look::Here => self.here = Some(now),
            Look::There => self.there = Some(now),
        }
        if changed {
            self.pause = SHORT;
        }
    }

    fn timer(&self, look: Look) -> Option<Instant> {
        let working = self.sight.panel && !self.pulse.working.is_empty();
        match look {
            Look::Here if self.sight.keeps_up => {
                let regular = self.here.filter(|_| working).map(|last| last + self.regular);
                let quiet = self.stirred.map(|at| (at + QUIET).max(self.here.map_or(at, |last| last + self.pause)));
                regular.into_iter().chain(quiet).min()
            }
            Look::There if self.sight.panel && self.sight.checks && self.sight.github => self.there.map(|last| last + CHECKS),
            _ => None,
        }
    }

    /// Whether to look now. GitHub is asked only for a panel in sight.
    pub fn wants(&self, look: Look, now: Instant) -> bool {
        let due = match look {
            Look::Here => self.due.0,
            Look::There => self.due.1 && self.sight.panel && self.sight.github,
        };
        due || self.timer(look).is_some_and(|at| now >= at)
    }

    /// How long until the next timer of those that are not looking now.
    pub fn rest(&self, now: Instant, looking: impl Fn(Look) -> bool) -> Option<Duration> {
        let timers = [Look::Here, Look::There].into_iter().filter(|&look| !looking(look)).filter_map(|look| self.timer(look));
        timers.min().map(|at| at.saturating_duration_since(now))
    }
}
