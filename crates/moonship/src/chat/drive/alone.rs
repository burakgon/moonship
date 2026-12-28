//! A command of Moonship's goes into the prompt of an agent's own program
//! alone. Typed among a person's keys it is no command any more: half of it
//! lands in front of what they write, or their words behind it, and the
//! agent reads a message nobody wrote.
//!
//! So the Core shuts the Terminal's gate for it ([`Watch::shut`]): what is
//! typed there meanwhile, in a window, a phone, the console or the chat, is
//! kept in its order, and passed on once the command is in. That takes a
//! tenth of a second. The gate is always opened again: by whoever had it
//! shut, by the Core a second and a half after the last thing typed through
//! it, or with the Terminal, that program's connection or the Core itself.
//!
//! [`Alone`] goes through it for an [`Errand`], which reads the agent's
//! screen and says what goes in: a command and Return, a choice in a list
//! the command opens, or something that goes to the program another way while
//! nobody types. A driver keeps one, gives it a turn in its `tick`, and says
//! `signed` as it hears that the program has done it.

use super::open::{self, Refusal};
use super::watch::{SEEN, Told, Watch, Wrote};
use std::time::{Duration, Instant};
use vt::Screen;

/// Between two tries where the prompt was not ready: the keys go on in it.
pub const AGAIN: Duration = Duration::from_millis(70);
/// How long it is tried.
pub const TRIES: Duration = Duration::from_secs(2);
/// How often the screen is read while something goes in.
const STEP: Duration = Duration::from_millis(20);
/// How long the program has for its sign after what was typed last. The Core
/// opens the gate by itself then as well.
pub const SIGN: Duration = Duration::from_millis(1500);

/// What the prompt of an agent's own program holds, as its screen shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stands {
    /// In front, with nothing written in it, and nothing runs or asks: a
    /// command goes in now.
    Empty,
    /// Words of the person's, not sent.
    Words,
    /// An answer runs.
    Works,
    /// No prompt is in front: a question, a list, a pager, or a screen that
    /// is just being drawn.
    Other,
}

impl Stands {
    /// Why nothing goes in there now.
    pub fn refusal(self) -> Option<Refusal> {
        match self {
            Stands::Empty => None,
            Stands::Words => Some(open::unsent()),
            Stands::Works => Some(open::works()),
            Stands::Other => Some(open::asks()),
        }
    }
}

/// What is done with the gate shut, told by the screen as it is each time.
pub trait Errand: std::fmt::Debug {
    /// The next of it. The first call sees every key typed before.
    fn next(&mut self, screen: &Screen) -> Next;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Next {
    /// The prompt is not ready, and may be in a moment: before anything went
    /// in alone. The person's keys go on meanwhile.
    Later(Refusal),
    /// It cannot be done here: the gate is opened, and nothing more goes in.
    Never(Refusal),
    /// These bytes, in one write.
    Type(Vec<u8>),
    /// The key that sends what stands in the prompt.
    Sends,
    /// What goes to the program another way goes now ([`Went::Now`]).
    Act,
    /// Nothing yet: the screen is read again, or the driver hears the sign.
    Wait,
    /// The screen shows that it is done.
    Done,
}

/// How far it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Went {
    /// Not over: again at [`Alone::wake`].
    On,
    /// The gate is shut and the prompt ready: the driver does its part now.
    Now,
    /// Done, and the gate is open.
    Done,
    /// Something went in and no sign came: the gate is open, and what the
    /// program shows now has to be looked at.
    Unsigned,
    /// Nothing went in.
    Not(Refusal),
}

/// Why the Terminal took nothing.
pub fn unmet(wrote: Wrote) -> Refusal {
    Refusal::new(wrote.result().err().map_or_else(String::new, String::from))
}

/// One command on its way in.
#[derive(Debug)]
pub struct Alone {
    errand: Box<dyn Errand>,
    /// Whether the gate is shut for it, and whether anything went in.
    shut: bool,
    began: bool,
    at: Instant,
    until: Instant,
}

impl Alone {
    /// `errand`, from `now` on.
    pub fn new(errand: Box<dyn Errand>, now: Instant) -> Alone {
        Alone { errand, shut: false, began: false, at: now, until: now + TRIES }
    }

    /// When it is to have its next turn.
    pub fn wake(&self) -> Instant {
        self.at
    }

    /// Whether anything went in.
    pub fn typed(&self) -> bool {
        self.began
    }

    /// Its turn at `now`, while the Terminal is `there` still.
    pub fn tick(&mut self, watch: &mut Watch, there: impl Fn(&Told) -> bool, now: Instant) -> Went {
        if now < self.at {
            return Went::On;
        }
        if !self.shut {
            return match watch.shut(there) {
                Wrote::Yes => {
                    self.shut = true;
                    self.at = Instant::now() + SEEN;
                    Went::On
                }
                // The Core is away for a moment, as for an update.
                Wrote::Not if now < self.until => {
                    self.at = Instant::now() + AGAIN;
                    Went::On
                }
                // Someone types on and on.
                Wrote::Not if watch.taken() => Went::Not(open::unsent()),
                other => Went::Not(unmet(other)),
            };
        }
        let screen = crate::screen_of(&watch.terminal.to_string()).ok().filter(|screen| !screen.modes().synchronized);
        let next = match &screen {
            Some(screen) => self.errand.next(screen),
            None if self.began => Next::Wait,
            None => Next::Later(open::asks()),
        };
        let next = if next == Next::Sends { Next::Type(watch.sends()) } else { next };
        match next {
            Next::Sends => Went::On,
            Next::Later(why) if !self.began => {
                self.open(watch);
                if now >= self.until {
                    return Went::Not(why);
                }
                self.at = Instant::now() + AGAIN;
                Went::On
            }
            Next::Later(why) | Next::Never(why) => {
                self.open(watch);
                Went::Not(why)
            }
            Next::Type(bytes) => match watch.write_alone(&bytes, there) {
                Wrote::Yes => {
                    self.goes_in();
                    Went::On
                }
                other => {
                    self.open(watch);
                    if self.began { Went::Unsigned } else { Went::Not(unmet(other)) }
                }
            },
            Next::Act => {
                self.goes_in();
                Went::Now
            }
            Next::Done => {
                self.open(watch);
                Went::Done
            }
            Next::Wait if now >= self.until => {
                self.open(watch);
                Went::Unsigned
            }
            Next::Wait => {
                self.at = Instant::now() + STEP;
                Went::On
            }
        }
    }

    /// The program told that it did it: the keys kept meanwhile go on.
    pub fn signed(mut self, watch: &mut Watch) {
        self.open(watch);
    }

    fn goes_in(&mut self) {
        self.began = true;
        self.until = Instant::now() + SIGN;
        self.at = Instant::now() + STEP;
    }

    fn open(&mut self, watch: &mut Watch) {
        if std::mem::take(&mut self.shut) {
            watch.let_go();
        }
    }
}
