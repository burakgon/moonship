//! What stands in the prompt of a Claude Code in its Terminal and was not
//! sent, and what Claude Code proposes there to say next (0.49). The chat
//! shows both: words begun there are seen here, too, and go on here.
//!
//! The Core counts what is typed into the Terminal; the prompt is looked at
//! once that rests for a moment. Moonship's mod tells what stands in it as
//! it is. Without the mod its screen shows it, broken over rows: enough to
//! say that it stands there, not to take it away from there.
use super::*;

/// How long nothing is typed before the prompt is looked at.
const RESTS: Duration = Duration::from_millis(700);
/// How long the mod may take to look, or to take words out.
const ANSWERS: Duration = Duration::from_secs(5);
/// The most that goes to the chat, and is told: more only says so.
const MOST: usize = 16 << 10;
/// Why words were not taken out of the prompt.
const CHANGED: &str = "It is not in the Terminal as it was any more.";
/// How the marks begin that Claude Code has in its prompt for what it keeps
/// apart: they are not what was pasted.
const MARKS: [&str; 3] = ["[Pasted text #", "[Image #", "[...Truncated text #"];

#[derive(Debug, Default)]
pub(super) struct Left {
    /// How often something had been typed there as it was looked at last.
    keys: u64,
    /// When it is looked at next.
    at: Option<Instant>,
    /// The number the mod was asked with, and each request to take words
    /// out: its number, and its key.
    asked: Option<u64>,
    takes: Vec<(u64, String)>,
    /// The words, whether the mod told them, and whether they are a line for
    /// the shell, whose `!` is no part of them there.
    words: String,
    told: bool,
    shell: bool,
    /// What Claude Code proposes.
    proposes: Option<String>,
}

impl Left {
    /// When the prompt is to be looked at.
    pub(super) fn wake(&self) -> Option<Instant> {
        self.at
    }
}

impl Follow {
    /// The Core told `told` after `was`: whether the prompt may have changed.
    pub(super) fn may_be_left(&mut self, was: &Told, now: Instant) {
        let told = &self.told;
        if told.session != was.session {
            (self.left.words, self.left.proposes) = (String::new(), None);
        }
        if told.status == "working" {
            self.left.proposes = None;
        }
        if told.keys != self.left.keys || told.status != was.status || told.session != was.session {
            self.left.keys = told.keys;
            self.left.at = Some(now + RESTS);
        }
    }

    /// Something else may have changed it.
    pub(super) fn look_at_prompt(&mut self, now: Instant) {
        self.left.at = Some(now + RESTS);
    }

    /// Looks at the prompt once it is time: not while a message of the chat's
    /// is on its way through it, nor behind the list of sessions, whose
    /// prompt is another.
    pub(super) fn looks_at_prompt(&mut self, now: Instant) {
        if self.left.at.is_none_or(|at| now < at) {
            return;
        }
        if !self.out.is_empty() || self.chosen.busy() || self.going.is_some() || self.listed() {
            return self.look_at_prompt(now);
        }
        self.left.at = None;
        let shown = self.screen().ok().and_then(|screen| prompt::prompt(&screen));
        let Some(shown) = shown else { return };
        self.left.shell = shown.draft.starts_with('!');
        // Drawn empty, it is.
        if self.line.can("prompt") && !shown.draft.is_empty() {
            self.left.asked = self.line.ask(J::obj().with("do", "prompt"), ANSWERS);
        } else {
            self.left_there(if shown.sure { &shown.draft } else { "" }, false);
        }
    }

    /// `words` stand in the prompt, as the mod `told` or the screen shows.
    fn left_there(&mut self, words: &str, told: bool) {
        let words = words.trim_end();
        if words != self.left.words || told != self.left.told {
            (self.left.words, self.left.told) = (words.to_owned(), told);
            self.tell_state();
        }
    }

    /// What the chat's state says of the prompt: `unsent`, and `proposes`
    /// while Claude Code shows that in an empty one.
    pub(super) fn left_state(&self, phase: &str) -> [(&'static str, J); 2] {
        let left = &self.left;
        let unsent = (!left.words.is_empty()).then(|| {
            let long = left.words.len() > MOST;
            let own = !long && left.told && !MARKS.iter().any(|mark| left.words.contains(mark));
            let sign = if left.told && left.shell { "!" } else { "" };
            let words = format!("{sign}{}", &left.words[..left.words.floor_char_boundary(MOST)]);
            let unsent = J::obj().with("text", words);
            if own { unsent.with("take", true) } else { unsent }
        });
        let proposes = left.proposes.as_deref().filter(|_| unsent.is_none() && phase == "quiet");
        [("unsent", unsent.unwrap_or_default()), ("proposes", proposes.map_or(J::Null, J::from))]
    }

    /// A client has `words` in its field: they go out of the prompt, where
    /// they stand there still as they were told. Answered by `key`.
    pub(super) fn takes(&mut self, key: &str, words: &str) -> Result<(), String> {
        let words = if self.left.shell { words.strip_prefix('!').unwrap_or(words) } else { words };
        if self.left.words.is_empty() || words != self.left.words {
            return Err(CHANGED.into());
        }
        let asked = self.line.ask(J::obj().with("do", "prompt").with("takes", words), ANSWERS);
        self.left.takes.push((asked.ok_or(crate::chat::asked::NOT_HERE)?, key.to_owned()));
        Ok(())
    }

    /// Claude Code proposes to say `words` next.
    pub(super) fn proposed(&mut self, words: String) {
        self.left.proposes = Some(words).filter(|words| !words.trim().is_empty());
    }

    /// What the mod was asked with `n` it answered so: whether that was about
    /// its prompt.
    pub(super) fn prompt_said(&mut self, n: u64, said: &Result<J, String>) -> bool {
        let text = said.as_ref().ok().and_then(|said| said.str("text"));
        if self.left.asked.take_if(|asked| *asked == n).is_some() {
            if let Some(text) = text {
                self.left_there(text, true);
            }
            return true;
        }
        let Some(at) = self.left.takes.iter().position(|(asked, _)| *asked == n) else { return false };
        let key = self.left.takes.remove(at).1;
        if let Some(text) = text {
            self.left_there(text, true);
        }
        let gone = if text == Some("") { Ok(J::obj()) } else { Err(CHANGED.into()) };
        self.events.push(Event::Answer(key, gone));
        true
    }

    /// The mod, the Terminal or this program ends: nobody hears any more
    /// whether words went out of the prompt.
    pub(super) fn none_taken(&mut self) {
        self.left.asked = None;
        for (_, key) in std::mem::take(&mut self.left.takes) {
            self.events.push(Event::Answer(key, Err(CHANGED.into())));
        }
    }
}
