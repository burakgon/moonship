//! The words of a chat's field that the system's spell checker does not know:
//! marked by a line of dots once nothing was typed for a moment, and a right
//! click on one offers what may have been meant.

use std::ops::Range;
use std::time::{Duration, Instant};

use super::{Talk, Want};
use crate::app::multiline::Piece;

/// How long nothing is typed before the words are looked at.
const RESTS: Duration = Duration::from_millis(300);
/// A longer text is not looked at: it is a paste, and would hold the window.
const MOST: usize = 20_000;
/// How many guesses are offered.
const GUESSES: usize = 5;

/// A word that is not known, and where it stands.
pub type Wrong = (Range<usize>, String);

#[derive(Debug)]
pub(super) struct Spelling {
    /// The words the marks are for.
    text: String,
    due: Option<Instant>,
    /// The one a menu is open for, and what it offers.
    asked: Option<(Wrong, Vec<String>)>,
    unknown: fn(&str) -> Vec<Range<usize>>,
}

impl Default for Spelling {
    fn default() -> Self {
        Self { text: String::new(), due: None, asked: None, unknown: desktop::spell::unknown }
    }
}

/// The text with what is no prose left blank, each letter where it was: code,
/// what stands as a thing, commands, names of files, addresses, numbers.
fn prose(text: &str, things: &[Piece]) -> String {
    let mut out = text.as_bytes().to_vec();
    let mut blank = |at: Range<usize>| {
        for byte in &mut out[at] {
            if *byte != b'\n' {
                *byte = b' ';
            }
        }
    };
    for thing in things {
        if text.get(thing.at.clone()).is_some() {
            blank(thing.at.clone());
        }
    }
    let (mut fenced, mut at) = (false, 0);
    for line in text.split_inclusive('\n') {
        let start = at;
        at += line.len();
        let fence = line.trim_start().starts_with("```");
        if fence || fenced || start == 0 && line.starts_with(['/', '!']) {
            fenced ^= fence;
            blank(start..at);
            continue;
        }
        // Between two backticks; one alone is a letter like any other.
        let ticks: Vec<usize> = line.match_indices('`').map(|(tick, _)| start + tick).collect();
        for pair in ticks.as_chunks::<2>().0 {
            blank(pair[0]..pair[1] + 1);
        }
        let mut from = start;
        for word in line.split_inclusive(char::is_whitespace) {
            let place = from..from + word.len();
            from = place.end;
            if !plain(word.trim_matches(|c: char| c.is_whitespace() || c.is_ascii_punctuation() && !matches!(c, '/' | '\\' | '@' | '#' | '_' | '-' | '$' | '~') || matches!(c, '“' | '”' | '‘' | '’' | '…'))) {
                blank(place);
            }
        }
    }
    String::from_utf8(out).unwrap_or_default()
}

/// Whether a word is one of a language, and no name of a program's.
fn plain(word: &str) -> bool {
    let odd = |c: char| c.is_numeric() || matches!(c, '/' | '\\' | '_' | '@' | '#' | ':' | '.' | '=' | '$' | '~' | '<' | '>' | '{' | '}' | '(' | ')' | '[' | ']' | '|' | '*' | '&' | '+');
    !word.starts_with('-') && !word.contains(odd) && !word.chars().skip(1).any(char::is_uppercase)
}

/// The marks of `before` where they stand in `now`, without those that the
/// change went into.
fn moved(marks: &mut Vec<Wrong>, before: &str, now: &str) {
    let head = before.bytes().zip(now.bytes()).take_while(|(a, b)| a == b).count();
    let most = before.len().min(now.len()) - head;
    let tail = before.bytes().rev().zip(now.bytes().rev()).take(most).take_while(|(a, b)| a == b).count();
    marks.retain_mut(|(at, word)| {
        if at.start > head && at.start >= before.len() - tail {
            *at = at.start + now.len() - before.len()..at.end + now.len() - before.len();
        }
        now.get(at.clone()) == Some(word)
    });
}

impl Talk {
    /// Looks at the words of the field once nothing was typed for a moment;
    /// whether other ones are marked.
    pub(super) fn spells(&mut self, on: bool) -> bool {
        let field = &mut self.composer.editor;
        if !on || field.field.value.len() > MOST {
            self.spelling.text.clear();
            self.spelling.due = None;
            return !std::mem::take(&mut field.wrong).is_empty();
        }
        if field.field.value != self.spelling.text {
            moved(&mut field.wrong, &self.spelling.text, &field.field.value);
            self.spelling.text.clone_from(&field.field.value);
            self.spelling.due = Some(Instant::now() + RESTS);
        }
        let Some(due) = self.spelling.due else { return false };
        let left = due.saturating_duration_since(Instant::now());
        if !left.is_zero() {
            self.waker.wake_after(left + Duration::from_millis(5));
            return false;
        }
        self.spelling.due = None;
        self.look_over()
    }

    fn look_over(&mut self) -> bool {
        let field = &mut self.composer.editor;
        let prose = prose(&field.field.value, &field.things());
        let unknown = if prose.trim().is_empty() { Vec::new() } else { (self.spelling.unknown)(&prose) };
        let wrong: Vec<Wrong> = unknown.into_iter().filter_map(|at| field.field.value.get(at.clone()).map(|word| (at, word.to_owned()))).collect();
        let other = wrong != field.wrong;
        field.wrong = wrong;
        other
    }

    /// A right click in the field on a word that is marked: what may have
    /// been meant, and to know the word from now on.
    pub(super) fn spelled_at(&mut self, x: f64, y: f64, scale: f64) -> bool {
        if self.own_field().is_some() {
            return false;
        }
        let place = self.field_place();
        let field = &self.composer.editor;
        let Some(at) = field.place_at(x, y, place, scale) else { return false };
        let Some(wrong) = field.wrong.iter().find(|(word, _)| word.contains(&at)).cloned() else { return false };
        let mut guesses = desktop::spell::guesses(&field.field.value, wrong.0.clone());
        guesses.truncate(GUESSES);
        let mut lines: Vec<_> = guesses.iter().enumerate().map(|(n, guess)| (guess.clone(), false, format!("spell:{n}"))).collect();
        if !lines.is_empty() {
            lines.push((String::new(), false, String::new()));
        }
        lines.push(("Learn Spelling".to_owned(), false, "spell:learn".to_owned()));
        self.spelling.asked = Some((wrong, guesses));
        self.wants.push(Want::Pick(self.terminal, lines, None));
        true
    }

    /// What was chosen of that menu.
    pub(super) fn spelled(&mut self, key: &str) {
        let Some(((at, word), guesses)) = self.spelling.asked.take() else { return };
        if key == "spell:learn" {
            desktop::spell::learn(&word);
            self.look_over();
            return;
        }
        let guess = key.strip_prefix("spell:").and_then(|n| n.parse::<usize>().ok()).and_then(|n| guesses.get(n));
        // The words may have changed while the menu was open.
        if let Some(guess) = guess.filter(|_| self.composer.editor.field.value.get(at.clone()) == Some(&word)) {
            self.composer.editor.put(at, guess);
            self.after_edit();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_prose_is_looked_at_and_each_word_stays_where_it_is() {
        let text = "Teh ağaç `teh` in src/teh.rs, a fooBar and v2teh:\n```\nteh\n```\nthen (teh) teh, --teh";
        let seen = prose(text, &[]);
        assert_eq!(seen.len(), text.len());
        assert_eq!(seen.split_whitespace().collect::<Vec<_>>(), ["Teh", "ağaç", "in", "a", "and", "then", "(teh)", "teh,"]);
        assert_eq!(seen.find("(teh)"), text.find("(teh)"));
        assert_eq!(prose("/teh now", &[]).trim(), "");
        assert_eq!(prose("one ` alone", &[]), "one ` alone");
    }

    #[test]
    fn a_mark_goes_with_its_word_as_others_are_typed() {
        let mark = |text: &str, word: &str| vec![(text.find(word).unwrap()..text.find(word).unwrap() + word.len(), word.to_owned())];
        for (before, now, stays) in [("see teh end", "do see teh end", true), ("see teh end", "see teh very end", true), ("see teh end", "see the end", false), ("see teh end", "", false), ("teh", "teh teh", true)] {
            let mut marks = mark(before, "teh");
            moved(&mut marks, before, now);
            assert_eq!(marks.len(), usize::from(stays), "{before} -> {now}");
            assert!(marks.iter().all(|(at, word)| now[at.clone()] == **word));
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_word_is_marked_after_a_rest_and_written_anew_as_was_guessed() {
        let mut talk = super::super::stops::tests::drawn::with_items("");
        talk.spelling.unknown = |text| text.match_indices("teh").map(|(at, word)| at..at + word.len()).collect();
        talk.composer.set("write teh notes");
        assert!(!talk.spells(true) && talk.composer.editor.wrong.is_empty());
        talk.spelling.due = Some(Instant::now());
        assert!(talk.spells(true));
        let wrong = talk.composer.editor.wrong.clone();
        assert_eq!(wrong, [(6..9, "teh".to_owned())]);
        talk.spelling.asked = Some((wrong[0].clone(), vec!["the".to_owned()]));
        talk.picked("spell:0");
        assert_eq!(talk.composer.text(), "write the notes");
        talk.composer.editor.undo(false);
        assert_eq!(talk.composer.text(), "write teh notes");
        // Turned off, nothing is marked.
        talk.look_over();
        assert!(talk.spells(false) && talk.composer.editor.wrong.is_empty());
    }
}
