//! One thing asked of Claude Code in its Terminal: by Moonship's mod where
//! that is there and does it, else with the keys a person has for it. Either
//! way nobody types meanwhile ([`Alone`]), and a mod that cannot do it after
//! all, as an organisation or another version may have it, leaves it to the
//! keys.
use super::line::Line;
use super::typed::Asked;
use crate::chat::drive::alone::{Alone, Errand, Stands, Went};
use crate::chat::drive::{open, prompt};
use crate::chat::drive::watch::Watch;
use crate::chat::js::J;
use std::time::{Duration, Instant};

/// How long the mod may take to begin: less than nobody may type.
const BEGINS: Duration = Duration::from_millis(1200);

/// Whether something else than its prompt is in front in the Terminal.
fn asks(terminal: u32) -> bool {
    crate::screen_of(&terminal.to_string()).is_ok_and(|screen| prompt::stands(&screen) == Stands::Other)
}

#[derive(Debug)]
pub(super) struct Way {
    alone: Alone,
    /// What the mod is asked, once nobody types, and the number it was asked
    /// with.
    asks: Option<J>,
    asked: Option<u64>,
    /// The keys, for where the mod cannot.
    keys: Option<Box<dyn Errand>>,
}

impl Way {
    /// By the mod at the end of `line`, asked for `what`, or by the `keys`:
    /// none where neither can.
    pub(super) fn new(line: &Line, what: J, keys: Option<Box<dyn Errand>>, now: Instant) -> Option<Way> {
        if !line.can(what.str("do").unwrap_or_default()) {
            return keys.map(|keys| Way::typed(keys, now));
        }
        Some(Way { alone: Alone::new(Box::new(Asked::default()), now), asks: Some(what), asked: None, keys })
    }

    /// By the keys alone.
    pub(super) fn typed(keys: Box<dyn Errand>, now: Instant) -> Way {
        Way { alone: Alone::new(keys, now), asks: None, asked: None, keys: None }
    }

    pub(super) fn wake(&self) -> Instant {
        self.alone.wake()
    }

    /// Its turn at `now`, while Claude Code is process `pid`: `Went::Now` is
    /// never told.
    pub(super) fn tick(&mut self, watch: &mut Watch, line: &mut Line, pid: i32, now: Instant) -> Went {
        match self.alone.tick(watch, |told| told.pid == pid, now) {
            Went::Now => {
                self.asked = self.asks.take().and_then(|what| line.ask(what, BEGINS));
                if self.asked.is_some() { Went::On } else { self.types(watch, now) }
            }
            went => went,
        }
    }

    /// What the mod said to what it was asked with number `n`: none where
    /// that was not this.
    pub(super) fn answered(&mut self, watch: &mut Watch, n: u64, said: &Result<J, String>, now: Instant) -> Option<Went> {
        self.asked.take_if(|asked| *asked == n)?;
        Some(match said {
            // A hook of the person's, or of their organisation's, said no.
            Ok(done) if done.str("skip").is_some() => Went::Unsigned,
            Ok(_) => Went::Done,
            // It heard of it only now.
            Err(why) if why == "late" => Went::Unsigned,
            Err(why) if why.contains("turn is running") => Went::Not(open::works()),
            // It says so of a message that waits for its files, too: what is
            // asked stands on its screen.
            Err(why) if why.contains("a dialog") => Went::Not(if asks(watch.terminal) { open::asks() } else { open::works() }),
            Err(_) => self.types(watch, now),
        })
    }

    /// The mod went with what it was asked, which it may have done: what
    /// Claude Code shows now tells.
    pub(super) fn gone(&mut self) -> Option<Went> {
        self.asked.take().map(|_| Went::Unsigned)
    }

    fn types(&mut self, watch: &mut Watch, now: Instant) -> Went {
        let Some(keys) = self.keys.take() else { return Went::Unsigned };
        std::mem::replace(&mut self.alone, Alone::new(keys, now)).signed(watch);
        Went::On
    }

    /// It is done, or nobody waits for it: the keys kept meanwhile go on.
    pub(super) fn signed(self, watch: &mut Watch) {
        self.alone.signed(watch);
    }
}
