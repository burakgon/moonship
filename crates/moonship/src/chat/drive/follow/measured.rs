//! What Moonship's mod in Claude Code tells ([`super::line`]): how much the
//! context holds and takes, after each turn, and what fills it, as a client
//! looks at it; and what became of what it was asked.
use super::line::Said;
use super::*;
use crate::chat::drive::claude::context;

/// How long the mod may take over a look.
const LOOKS: Duration = Duration::from_secs(20);

#[derive(Debug, Default)]
pub(super) struct Measured {
    /// How much it takes, which the transcript does not tell.
    window: Option<f64>,
    /// The number it was asked with for both.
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
                Said::Here(model) => {
                    // Until an answer says which wrote it.
                    if let Some(model) = model.filter(|_| self.reader.model.is_none()) {
                        self.reader.takes(&model);
                    }
                    self.measured_anew();
                    self.may_stop_now();
                    self.shows_forms(self.chosen.seen());
                }
                Said::Mode(mode) => self.is_in(mode),
                Said::Context(context) => self.holds_now(&context),
                Said::Begins { at, began, model, effort } => {
                    self.runs(began);
                    self.grow();
                    self.reader.asked_of(model, effort);
                    self.reader.answers(&at, began);
                    self.tell();
                }
                Said::Flow(at, pieces) => {
                    // The message it answers may not have been read yet, nor
                    // what came of the request before.
                    if !self.reader.running() || !self.reader.flows_at(&at) {
                        self.grow();
                    }
                    self.reader.flows(&at, &pieces, now_ms());
                    self.stirs();
                    self.tell();
                }
                Said::Proposes(words) => self.proposed(words),
                Said::Typed { words, files, at } => {
                    // The transcript may have it, where this reader came
                    // later. What was stopped since is over.
                    self.grow();
                    let at = at.unwrap_or_else(now_ms);
                    self.leaves(&words, at, true);
                    self.runs(at);
                    if self.told.works() || now_ms() - at < rests::HOOKS.as_millis() as f64 {
                        self.reader.typed_now(&words, &files, at);
                    }
                    self.tell();
                    self.landed(now);
                }
                Said::Untyped(words) => {
                    self.reader.untyped(&words);
                    self.tell();
                }
                Said::Question(asked) => self.is_asked(&asked),
                Said::Over(ended) => self.is_over(&ended),
                Said::Asks(asked) => self.is_to_allow(&asked),
                Said::Servers(servers) => self.servers_are(&servers),
                Said::Uncompacted(why) => {
                    self.grow();
                    self.reader.not_compacted(&why, now_ms());
                    self.tell();
                }
                Said::Form(id, asked) => self.is_to_fill(&id, asked.as_ref()),
                Said::Answer(n, said) => {
                    if self.server_did(n, &said) {
                    } else if self.measured.asked.take_if(|asked| *asked == n).is_some() {
                        self.holds_now(&said.unwrap_or_default());
                    } else if let Some(at) = self.measured.looks.iter().position(|(look, _)| *look == n) {
                        let key = self.measured.looks.remove(at).1;
                        let told = said.as_ref().ok().and_then(|context| context.get("breakdown"));
                        let told = told.map(|kinds| context(kinds, &self.told.folder, self.measured.window)).ok_or_else(|| "Claude Code could not do that.".into());
                        self.events.push(Event::Answer(key, told));
                    } else if !self.prompt_said(n, &said) && !self.filled(n, &said, now) {
                        self.mod_changed(Some((n, &said)), now);
                        self.mod_showed(Some((n, &said)), now);
                    }
                }
                Said::Gone => {
                    self.none_raced();
                    self.none_to_allow();
                    self.none_measured();
                    self.none_served();
                    self.mod_changed(None, now);
                    self.mod_showed(None, now);
                    self.may_stop_now();
                }
            }
        }
        self.tell_state();
    }

    /// Asks how full the context is, as another conversation was opened or
    /// another model chosen, which may take more: told after each turn by
    /// itself.
    pub(super) fn measured_anew(&mut self) {
        self.measured.asked = self.line.ask(J::obj().with("do", "context"), LOOKS);
    }

    /// The mod's `context`: without tokens before the first answer, and from
    /// a compaction to the next one. What that left the transcript tells.
    fn holds_now(&mut self, context: &J) {
        self.reader.used = context.num("tokens").or(self.reader.used);
        self.measured.window = context.num("window").filter(|window| *window > 0.0).or(self.measured.window);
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
        self.none_taken();
    }

    /// How full the context is, where it is known how much it takes: from the
    /// mod, else from where Claude Code compacted it by itself.
    pub(super) fn room(&self) -> Option<J> {
        let used = self.reader.used?;
        let of = self.measured.window.or_else(|| self.reader.room.filter(|room| used <= *room))?;
        Some(J::obj().with("used", used).with("of", of))
    }
}
