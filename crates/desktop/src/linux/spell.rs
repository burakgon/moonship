//! The words of a text that the system does not know. Linux has no one spell
//! checker that is there for every program: no word is marked.

use std::ops::Range;

pub fn unknown(_text: &str) -> Vec<Range<usize>> {
    vec![]
}

pub fn guesses(_text: &str, _word: Range<usize>) -> Vec<String> {
    vec![]
}

pub fn learn(_word: &str) {}

pub fn replacement(_word: &str) -> Option<String> {
    None
}
