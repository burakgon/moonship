//! What Claude Code guesses the person says next in a chat of our own
//! (0.51), as the empty prompt of its Terminal shows it (`follow/left.rs`).
//! It makes a guess after each turn with a small request of its own, and none
//! where the person's settings say no (`promptSuggestionEnabled`). So it is
//! asked for where a person writes, and not for a scheduled task, another
//! agent or a part of Moonship.

use super::Claude;
use crate::chat::drive::{Event, Message};
use crate::chat::js::J;

/// How a message of a program begins: as much of it as no person would say.
const BEGINS: usize = 20;
/// The most of those that are known.
const KNOWN: usize = 16;

#[derive(Debug, Default)]
pub struct Guess {
    /// Another than the person wrote last.
    anothers: bool,
    /// What was said last.
    said: String,
    /// How what programs said here begins: a guess can sound like it.
    programs: Vec<String>,
    /// The chat shows one.
    shown: bool,
}

/// Words as they are compared: no matter how they are spaced, in which case
/// they are and what stands around them.
fn plain(words: &str) -> String {
    let line = words.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
    line.trim_matches(|c: char| !c.is_alphanumeric()).to_owned()
}

impl Guess {
    /// `message` goes to Claude.
    pub fn says(&mut self, message: &Message) {
        self.anothers = !message.person;
        self.said = plain(message.text);
        if self.anothers {
            let begins: String = self.said.chars().take(BEGINS).collect();
            if begins.chars().count() == BEGINS && !self.programs.contains(&begins) {
                self.programs.truncate(KNOWN - 1);
                self.programs.insert(0, begins);
            }
        }
    }

    /// Whether a process that begins now is to make them.
    pub fn wanted(&self) -> bool {
        !self.anothers
    }

    /// The words of `guess` in one line, where they are worth showing.
    fn worth(&self, guess: &str) -> Option<String> {
        let words = guess.split_whitespace().collect::<Vec<_>>().join(" ");
        let plain = plain(&words);
        let ours = self.anothers || plain.is_empty() || plain == self.said || self.programs.iter().any(|begins| plain.starts_with(begins));
        (!ours).then_some(words)
    }
}

impl Claude {
    /// Claude Code guesses what comes next: once it is quiet.
    pub(super) fn guesses(&mut self, frame: &J) {
        let Some(words) = frame.str("suggestion").and_then(|guess| self.guess.worth(guess)).filter(|_| !self.working) else { return };
        self.guess.shown = true;
        self.events.push(Event::State(J::obj().with("proposes", words)));
    }

    /// What it guessed is over: something is said, a turn begins, or the
    /// conversation is another.
    pub(super) fn guesses_no_more(&mut self) {
        if std::mem::take(&mut self.guess.shown) {
            self.events.push(Event::State(J::obj().with("proposes", J::Null)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chat::drive::Driver;

    const SESSION: &str = "6d9b5079-d021-4612-86e5-6ea0cd1f1b32";

    fn proposed(claude: &mut Claude) -> Vec<Option<String>> {
        let told = claude.events().into_iter().filter_map(|event| match event {
            Event::State(state) => state.get("proposes").map(|words| words.as_str().map(str::to_owned)),
            _ => None,
        });
        told.collect()
    }

    fn message<'a>(text: &'a str, person: bool) -> Message<'a> {
        Message { id: "i1", key: "k", text, files: &[], steer: false, person }
    }

    /// The line is the one of Claude Code 2.1.358 in the real lab.
    #[test]
    fn a_guess_stands_until_the_next_word_and_only_where_a_person_writes() {
        let mut claude = Claude::new("0123456789abcdef0123456789abcdef", "/w", SESSION, None, None, None);
        let guess = |words: &str| format!(r#"{{"type":"prompt_suggestion","suggestion":"{words}","uuid":"u","session_id":"{SESSION}"}}"#);
        assert!(claude.guess.wanted(), "a process that begins before anything is said is a person's");
        claude.guess.says(&message("Mend the parser", true));
        claude.frame(&guess("run  the tests"));
        assert_eq!(proposed(&mut claude), [Some("run the tests".to_owned())]);
        // A turn begins, by itself too.
        claude.turns("t1".into());
        assert_eq!(proposed(&mut claude), [None]);
        claude.guesses_no_more();
        assert_eq!(proposed(&mut claude), [None; 0]);
        // Late, while it works.
        claude.working = true;
        claude.frame(&guess("run the tests"));
        claude.working = false;
        // What was just said, and what says nothing.
        for words in ["Mend the parser.", "—", "", "…"] {
            claude.frame(&guess(words));
        }
        assert_eq!(proposed(&mut claude), [None; 0]);
        // Another writes: none is shown, nor asked for.
        claude.guess.says(&message("The checks of pull request 12 failed: lint", false));
        claude.frame(&guess("fix the lint"));
        assert!(!claude.guess.wanted());
        assert_eq!(proposed(&mut claude), [None; 0]);
        // Nor does one that sounds like that stand as the person's words.
        claude.guess.says(&message("Thanks", true));
        claude.frame(&guess("The checks of pull request 14 passed"));
        assert_eq!(proposed(&mut claude), [None; 0]);
        claude.frame(&guess("merge it"));
        assert_eq!(proposed(&mut claude), [Some("merge it".to_owned())]);
    }
}
