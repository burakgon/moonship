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

/// Whether something is kept apart of what stands in the prompt as `words`.
pub(super) fn marked(words: &str) -> bool {
    MARKS.iter().any(|mark| words.contains(mark))
}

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
    /// When they were seen there last.
    seen: f64,
    /// What Claude Code proposes.
    proposes: Option<String>,
}

impl Left {
    /// When the prompt is to be looked at.
    pub(super) fn wake(&self) -> Option<Instant> {
        self.at
    }

    /// The words that stand there, as the mod told them whole: nothing of a
    /// line for the shell, or where something is kept apart of them.
    pub(super) fn whole(&self) -> &str {
        if self.told && !self.shell && !marked(&self.words) { &self.words } else { "" }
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
        if !self.out.is_empty() || self.chosen.busy() || self.going.is_some() || self.recalls.holds() || self.listed() {
            return self.look_at_prompt(now);
        }
        self.left.at = None;
        self.left.seen = now_ms();
        let shown = self.screen().ok().and_then(|screen| prompt::prompt(&screen));
        if let Some(shown) = &shown {
            self.left.shell = shown.draft.starts_with('!');
        }
        // Drawn empty, it is. Behind a list or a dialog the mod alone knows
        // what became of the words that stood there.
        let asks = shown.as_ref().map_or(!self.left.words.is_empty(), |shown| !shown.draft.is_empty());
        if asks && self.line.can("prompt") {
            self.left.asked = self.line.ask(J::obj().with("do", "prompt"), ANSWERS);
        } else if let Some(shown) = shown {
            self.left_there(if shown.sure { &shown.draft } else { "" }, false);
        }
    }

    /// `words` stand in the prompt, as the mod `told` or the screen shows.
    fn left_there(&mut self, words: &str, told: bool) {
        let words = words.trim_end();
        self.stands_again(words);
        if words != self.left.words || told != self.left.told {
            (self.left.words, self.left.told) = (words.to_owned(), told);
            self.tell_state();
        }
    }

    /// The person sent `words` from the prompt at `when`: they stand there no
    /// more, whatever stands in front of it by now. All that stood there went
    /// with that Return, where the mod heard it; the transcript says only of
    /// the same words that they were it.
    pub(super) fn leaves(&mut self, words: &str, when: f64, heard: bool) {
        let left = &mut self.left;
        // One of the chat's goes past what stands there, which comes back.
        if left.words.is_empty() || when < left.seen || !self.out.is_empty() || !heard && !same(&left.words, words) {
            return;
        }
        left.words.clear();
        self.tell_state();
    }

    /// `words` go out of the prompt, where they stand there still.
    pub(super) fn takes_out(&mut self, words: &str) {
        self.left.asked = self.line.ask(J::obj().with("do", "prompt").with("takes", words), ANSWERS);
    }

    /// What the chat's state says of the prompt: `unsent`, and `proposes`
    /// while Claude Code shows that in an empty one.
    pub(super) fn left_state(&self, phase: &str) -> [(&'static str, J); 2] {
        let left = &self.left;
        let unsent = (!left.words.is_empty()).then(|| {
            let long = left.words.len() > MOST;
            let own = !long && left.told && !marked(&left.words);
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
        if self.recall_said(n, said) {
            return true;
        }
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
        self.recalled();
        self.left.asked = None;
        for (_, key) in std::mem::take(&mut self.left.takes) {
            self.events.push(Event::Answer(key, Err(CHANGED.into())));
        }
    }
}

/// Whether `there`, as it stood in the prompt, is what was `sent`: the screen
/// breaks it over its rows, and a mark stands there for what was pasted.
fn same(there: &str, sent: &str) -> bool {
    let bare = |words: &str| words.split_whitespace().collect::<String>();
    let (there, sent, marks) = (bare(there), bare(sent), MARKS.map(bare));
    let mark = |words: &str| {
        let at = marks.iter().filter_map(|mark| words.find(mark.as_str())).min()?;
        Some((at, at + words[at..].find(']')? + 1))
    };
    let (mut before, mut rest) = (Vec::new(), there.as_str());
    while let Some((at, end)) = mark(rest) {
        before.push(&rest[..at]);
        rest = &rest[end..];
    }
    let Some((first, between)) = before.split_first() else { return there == sent };
    let Some(mut sent) = sent.strip_prefix(first) else { return false };
    for words in between {
        let Some(at) = sent.find(words) else { return false };
        sent = &sent[at + words.len()..];
    }
    sent.ends_with(rest)
}

#[cfg(test)]
mod tests {
    use super::super::chosen::tests::follow;
    use super::*;
    use crate::chat::drive::claude::iso_ms;

    #[test]
    fn what_was_sent_is_what_stood_in_the_prompt_with_its_pastes_and_over_its_rows() {
        let pasted = "Look at this:\nerror: one\nerror: two\nand mend it";
        for (there, sent, is) in [
            ("Fix the test", "Fix the test", true),
            ("Fix the\n  test", "Fix the test", true),
            ("Fix the test", "Fix the tests", false),
            ("", "Fix the test", false),
            ("Look at this:\n[Pasted text #1 +1 lines]\nand mend it", pasted, true),
            ("Look at this: [Pasted text #1 +1 lines] and leave it", pasted, false),
            ("[Pasted text #2 +3 lines]", pasted, true),
            ("[Image #1] [Image #2] Which is it?", "Which is it?", true),
            ("[Image #1] Which is it?", "[Image #1] Which is it?", true),
            ("One [Pasted text #1] two [Pasted text #2] three", "One a two b three", true),
            ("One [Pasted text #1] two [Pasted text #2] three", "One a b three", false),
            ("See [Image #x", "See [Image #x", true),
        ] {
            assert_eq!(same(there, sent), is, "{there:?} {sent:?}");
        }
    }

    /// Behind a question that is in front by then nobody sees that the prompt
    /// is empty.
    #[test]
    fn words_that_were_sent_are_left_no_more_and_others_are_whatever_stands_in_front() {
        let told = |reader: &Follow| reader.left_state("asking")[0].1.str("text").map(str::to_owned);
        let left = |words: &str| {
            let mut reader = follow();
            reader.left.seen = iso_ms("2026-12-26T19:00:05.000Z").unwrap();
            reader.left_there(words, true);
            reader
        };
        let at = |second: u32| iso_ms(&format!("2026-12-26T19:00:{second:02}.000Z")).unwrap();
        let row = |words: &str, second: u32| format!(r#"{{"parentUuid":null,"type":"user","uuid":"u1","timestamp":"2026-12-26T19:00:{second:02}.000Z","promptSource":"typed","message":{{"role":"user","content":"{words}"}}}}"#);
        // The mod heard its Return: all that stood there went.
        let mut reader = left("Fix the");
        reader.leaves("Fix the test", at(6), true);
        assert_eq!(told(&reader), None);
        // The transcript has it.
        for (words, second, is) in [("Fix the test", 6, None), ("Another", 6, Some("Fix the test")), ("Fix the test", 4, Some("Fix the test"))] {
            let mut reader = left("Fix the test");
            reader.reader.line(row(words, second).as_bytes());
            reader.tell();
            assert_eq!(told(&reader).as_deref(), is, "{words} {second}");
        }
        // Begun since, or beside what was sent from the chat.
        let mut reader = left("And the docs");
        reader.leaves("Fix the test", at(4), true);
        assert_eq!(told(&reader).as_deref(), Some("And the docs"));
    }
}
