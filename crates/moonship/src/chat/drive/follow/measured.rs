//! What Moonship's mod in Claude Code tells ([`super::line`]): how full the
//! context is, after each turn, and what fills it, as a client looks at it;
//! and what became of what it was asked.
use super::line::Said;
use super::*;
use crate::chat::drive::claude::context;

/// How long the mod may take over a look.
const LOOKS: Duration = Duration::from_secs(20);

#[derive(Debug, Default)]
pub(super) struct Measured {
    /// The tokens the last answer was given over, and the room there is.
    room: Option<J>,
    /// What it was asked for that, as after another conversation was opened.
    asked: Option<u64>,
    /// The looks at what fills it, each by the number it was asked with and
    /// its key.
    looks: Vec<(u64, String)>,
}

impl Follow {
    /// The mod is looked for while a client is there.
    pub(super) fn comes(&mut self, now: Instant) {
        if self.chosen.seen() {
            self.line.come(now);
        }
    }

    pub(super) fn mod_said(&mut self, now: Instant) {
        for said in self.line.hear() {
            match said {
                Said::Hello => self.measured_anew(),
                Said::Context(context) => self.measured.room = room(&context),
                Said::Answer(n, said) => {
                    if self.measured.asked.take_if(|asked| *asked == n).is_some() {
                        self.measured.room = said.as_ref().ok().and_then(room);
                    } else if let Some(at) = self.measured.looks.iter().position(|(look, _)| *look == n) {
                        let key = self.measured.looks.remove(at).1;
                        let told = said.as_ref().ok().and_then(|context| context.get("breakdown"));
                        let told = told.map(|kinds| context(kinds, &self.told.folder)).ok_or_else(|| "Claude Code could not do that.".into());
                        self.events.push(Event::Answer(key, told));
                    } else {
                        self.mod_changed(Some((n, &said)), now);
                        self.mod_showed(Some((n, &said)), now);
                    }
                }
                Said::Gone => {
                    self.none_measured();
                    self.mod_changed(None, now);
                    self.mod_showed(None, now);
                }
            }
        }
        self.tell_state();
    }

    /// Asks how full the context is: told after each turn by itself.
    pub(super) fn measured_anew(&mut self) {
        self.measured.room = None;
        self.measured.asked = self.line.ask(J::obj().with("do", "context"), LOOKS);
    }

    /// A look at what fills it, answered by its `key`.
    pub(super) fn measures(&mut self, key: &str) -> Result<(), String> {
        let asked = self.line.ask(J::obj().with("do", "context").with("whole", true), LOOKS);
        self.measured.looks.push((asked.ok_or(crate::chat::asked::NOT_HERE)?, key.to_owned()));
        Ok(())
    }

    /// What was looked at is not told any more: the mod, the Terminal or this
    /// program ends.
    pub(super) fn none_measured(&mut self) {
        for (_, key) in std::mem::take(&mut self.measured).looks {
            self.events.push(Event::Answer(key, Err("Claude Code stopped before it answered.".into())));
        }
    }

    /// How full the context is: as the mod measured it, else as the
    /// transcript tells where it was compacted, whose size is known.
    pub(super) fn room(&self) -> Option<J> {
        if self.line.can("context") {
            return self.measured.room.clone();
        }
        let (used, of) = (self.reader.used?, self.reader.room?);
        (used <= of).then(|| J::obj().with("used", used).with("of", of))
    }
}

/// None before the first answer, whose request tells it.
fn room(context: &J) -> Option<J> {
    let (used, of) = (context.num("tokens")?, context.num("window").filter(|of| *of > 0.0)?);
    Some(J::obj().with("used", used).with("of", of))
}
