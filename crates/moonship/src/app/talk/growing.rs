//! An answer that is being written. What of it is finished is read and laid
//! out once: with each word that comes only what follows the last place where
//! the text may be cut is read and laid out anew, however long it has grown.
//!
//! It may be cut before a block that begins after an empty line, all before it
//! closed: whatever is written from there on, what stands before reads the
//! same. A list goes on past an empty line with its next item or with what is
//! indented, and so there is no cut before those.
//!
//! The rule and its cases are those of T3 Code's `markdownStreamBlocks.ts`,
//! under the MIT License: see LICENSE-T3CODE.

use super::drawing;
use super::markdown;
use super::parts::Parts;
use super::text::{Ink, Laid};
use crate::app::glyphs::Size;
use std::collections::{HashMap, HashSet};

/// The finished part of an answer, and for what it was laid out.
#[derive(Debug, Default)]
struct Finished {
    text: String,
    blocks: usize,
    laid: Laid,
    of: Option<(u64, Size, Ink)>,
}

/// The answers that are being written, by their item and its part.
#[derive(Debug, Default)]
pub struct Growing {
    finished: HashMap<(String, u8), Finished>,
    /// How many bytes were read.
    #[cfg(test)]
    read: usize,
}

impl Growing {
    /// `text`, which goes on being written, laid out as `drawing::laid` does.
    pub fn laid(&mut self, key: &(String, u8), text: &str, room: f64, ink: Ink, parts: &Parts) -> Laid {
        let of = Some((room.to_bits(), Size::now(), ink));
        // It is another text where more came than what goes on from there, and
        // one laid out anew where a drawing in it came or went.
        let stands = |before: &Finished| before.of == of && text.starts_with(&before.text) && before.laid.drawings.stands(parts);
        let mut done = self.finished.remove(key).filter(stands).unwrap_or_else(|| Finished { laid: drawing::laid(&[], room, ink, parts), of, ..Finished::default() });
        let from = done.text.len();
        #[cfg(test)]
        {
            self.read += text.len() - from;
        }
        let (mut blocks, places) = markdown::placed_from(text, from, true);
        let lines: Vec<&str> = text[from..].split('\n').collect();
        // The words behind the end of a part that folds are a block of their
        // own, and begin in its last line.
        let apart = |k: usize| places[k].from > places[k - 1].to && lines[places[k].from - 1].trim().is_empty();
        let cut = (1..blocks.len()).rev().find(|&k| apart(k) && begins(lines[places[k].from], places[k].from + 1 == lines.len()));
        if let Some(cut) = cut {
            let rest = blocks.split_off(cut);
            drawing::more(&mut done.laid, done.blocks > 0, &blocks, room, ink);
            done.blocks += cut;
            let bytes: usize = lines[..places[cut].from].iter().map(|line| line.len() + 1).sum();
            done.text.push_str(&text[from..from + bytes]);
            blocks = rest;
        }
        let mut laid = done.laid.clone();
        drawing::more(&mut laid, done.blocks > 0, &blocks, room, ink);
        self.finished.insert(key.clone(), done);
        laid
    }

    /// Forgets one that is written to its end.
    pub fn done(&mut self, key: &(String, u8)) {
        self.finished.remove(key);
    }

    /// Forgets those that no row shows now.
    pub fn keep(&mut self, used: &HashSet<(String, u8)>) {
        self.finished.retain(|key, _| used.contains(key));
    }
}

/// Whether `line`, after an empty one, begins a block that goes on with
/// nothing before it, whatever comes: `last` while more of it may come, for a
/// number may still be a list's.
fn begins(line: &str, last: bool) -> bool {
    let line = line.strip_suffix('\r').unwrap_or(line);
    let digits = line.bytes().take_while(u8::is_ascii_digit).count();
    let mark = match line.as_bytes().first() {
        None | Some(b' ' | b'\t') => return false,
        // A note, which stands with those before it.
        Some(b'[') => return !line.starts_with("[^") && !(last && line.len() == 1),
        Some(b'-' | b'*' | b'+') => 1,
        _ if (1..=9).contains(&digits) => match line.as_bytes().get(digits) {
            None => return !last,
            Some(b'.' | b')') => digits + 1,
            Some(_) => return true,
        },
        _ => return true,
    };
    !matches!(line.as_bytes().get(mark), None | Some(b' ' | b'\t'))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chat::js::J;

    const ROOM: f64 = 672.;

    fn key() -> (String, u8) {
        ("i1".to_owned(), 0)
    }

    fn cases() -> J {
        J::parse(include_str!("../../../tests/markdown/growing.json")).expect("growing.json is JSON")
    }

    fn texts(of: &J) -> Vec<String> {
        of.as_arr().iter().filter_map(J::as_str).map(str::to_owned).collect()
    }

    /// The beginnings of a text, from none of it to all.
    fn beginnings(text: &str) -> impl Iterator<Item = &str> {
        (0..=text.len()).filter(|&end| text.is_char_boundary(end)).map(|end| &text[..end])
    }

    fn lay(growing: &mut Growing, text: &str) -> Laid {
        growing.laid(&key(), text, ROOM, Ink::Label, &Parts::default())
    }

    /// An answer of so many bytes, with everything an answer has.
    fn long(bytes: usize) -> String {
        let part = "## What the pane does now\n\nBoştaki kareler artık **hiçbir şeye** mal olmuyor: each pane keeps a `dirty` flag, set by the parser when a cell changes and cleared once the frame is on the screen, so that a window [nothing happens in](https://example.org/a/b) draws nothing at all.\n\n- The bench reads the same three numbers before and after\n- the slowest of them is now a *tenth* of what it was\n  1. first of all\n  2. and then `cargo bench`\n\n```rust\nlet dirty = self.panes.iter().any(Pane::dirty);\n\nfor pane in &mut self.panes {\n    pane.draw(&mut frame, dirty);\n}\n```\n\n| Pane | Before | After |\n|---|---|---|\n| `src/render.rs` | 412 | 38 |\n| `src/pane.rs` | 210 | 19 |\n\n> It is what was asked for.\n\n";
        part.repeat(bytes.div_ceil(part.len()))
    }

    #[test]
    fn every_beginning_of_a_text_is_laid_out_as_the_whole_of_it_is() {
        let shared = J::parse(include_str!("../../../tests/markdown/cases.json")).unwrap();
        let of = |list: &str| shared.arr(list).iter().filter_map(|case| case.str("md")).map(str::to_owned).collect::<Vec<_>>();
        for text in [texts(cases().get("whole").unwrap()), of("cases"), of("drawn"), vec![long(1)]].concat() {
            let mut growing = Growing::default();
            for text in beginnings(&text) {
                let (pieces, whole) = (lay(&mut growing, text), drawing::markdown(text, true, ROOM, Ink::Label, &HashSet::new()));
                assert_eq!(format!("{pieces:?}"), format!("{whole:?}"), "{text:?}");
            }
        }
    }

    #[test]
    fn a_text_is_cut_only_between_blocks_that_are_closed() {
        for case in cases().arr("cut") {
            let (text, parts) = (case.str("md").unwrap(), texts(case.get("parts").unwrap()));
            let mut growing = Growing::default();
            lay(&mut growing, text);
            assert_eq!(growing.finished[&key()].text, parts[..parts.len() - 1].concat(), "{text:?}");
        }
    }

    #[test]
    fn what_is_finished_stays_so_while_code_is_written_after_it() {
        for text in texts(cases().get("fenced").unwrap()) {
            let code = text.find("```").unwrap();
            let mut growing = Growing::default();
            for text in beginnings(&text).filter(|text| text.len() > code + 2) {
                lay(&mut growing, text);
                let finished = &growing.finished[&key()];
                assert!(finished.blocks >= 2 && finished.text.starts_with(&text[..code]), "{text:?}");
            }
        }
    }

    #[test]
    fn a_word_costs_the_same_however_long_the_answer_is() {
        let costs = |bytes: usize| {
            let text = long(bytes) + "Now the last of them is written, word by word";
            let mut growing = Growing::default();
            let words = text.len() - " by word".len();
            lay(&mut growing, &text[..words]);
            growing.read = 0;
            lay(&mut growing, &text);
            growing.read
        };
        assert_eq!((costs(1), costs(60_000)), (45, 45));
    }

    #[test]
    fn a_text_that_is_another_one_or_stands_in_another_room_is_laid_out_whole() {
        let mut growing = Growing::default();
        let none = HashSet::new();
        lay(&mut growing, "First of all.\n\nAnd then");
        for (text, room) in [("First of all?\n\nAnd then", ROOM), ("First of all?\n\nAnd then", 80.), ("First", 80.)] {
            let laid = growing.laid(&key(), text, room, Ink::Label, &Parts::default());
            assert_eq!(format!("{laid:?}"), format!("{:?}", drawing::markdown(text, true, room, Ink::Label, &none)));
        }
        growing.done(&key());
        assert!(growing.finished.is_empty());
    }
}
