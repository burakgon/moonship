//! The notes of an answer: `[^1]` in its words, and `[^1]: …` on a line of
//! its own for what is to be said there. In the words the name of a note
//! stands raised and leads to it, and at the note the same name leads back.
//! They stay where they were written.

use super::markdown::{self, Block, Line, NOTE, Span};
use super::parts::{Does, Press};
use super::text::{self, Deco, Ink, Laid};
use crate::app::glyphs::Style;
use std::collections::HashSet;
use std::ops::Range;

/// A note: its name, where that was written and where all of it ends, and
/// what it says.
#[derive(Debug, Clone, PartialEq)]
pub struct Note {
    pub name: String,
    pub at: usize,
    pub end: usize,
    pub blocks: Vec<Block>,
}

/// How a link to a note begins, its name behind that.
pub const TO: &str = "#^";

/// Whether these letters are the name of a note.
pub fn is_name(name: &[char]) -> bool {
    !name.is_empty() && !name.iter().any(|c| c.is_whitespace() || matches!(c, '[' | ']' | '^' | '`'))
}

/// Where in a line the name of the note is that it begins, and where what
/// the note says.
pub fn begins(line: &str) -> Option<(Range<usize>, usize)> {
    let rest = line.trim_start().strip_prefix("[^").filter(|_| markdown::indent(line) < 4)?;
    let (name, says) = rest.split_once("]:")?;
    let from = line.len() - rest.len();
    is_name(&name.chars().collect::<Vec<_>>()).then(|| (from..from + name.len(), line.len() - says.trim_start().len()))
}

/// Whether the last line of a text that streams may come to begin a note, and
/// is not shown until it does or cannot any more.
pub fn begun(line: &str) -> bool {
    line.trim().strip_prefix("[^").is_some_and(|rest| rest.find(']').is_none_or(|at| at + 1 == rest.len()))
}

/// The lines of the note that `lines[i]` begins and that says what is there
/// from `from` on, and the line after them: what goes on in its paragraph,
/// which `ends` tells, and what is set in by four after that.
pub fn lines_of(lines: &[Line], i: usize, from: usize, ends: impl Fn(&str) -> bool) -> (Vec<Line>, usize) {
    let first = &lines[i];
    let mut inner = vec![Line { text: first.text[from..].to_owned(), at: first.at + from, n: first.n }];
    let mut next = i + 1;
    while let Some(line) = lines.get(next) {
        inner.push(if markdown::blank(line) {
            Line { text: String::new(), at: line.at, n: line.n }
        } else if markdown::indent(&line.text) >= 4 {
            markdown::dedent(line, 4)
        } else if !inner.last().is_some_and(markdown::blank) && !ends(&line.text) {
            line.clone()
        } else {
            break;
        });
        next += 1;
    }
    // Blank lines at its end belong to none.
    while inner.len() > 1 && inner.last().is_some_and(markdown::blank) {
        inner.pop();
        next -= 1;
    }
    (inner, next)
}

/// Makes the name of a note that nobody wrote what it was in the text, as
/// `[^a-z]` is. In one that streams (`open`) a number waits for its note.
pub fn settle(blocks: &mut [Block], open: bool) {
    let mut written = HashSet::new();
    names(blocks, &mut written);
    markdown::each_text(blocks, &mut |spans| {
        for span in spans.iter_mut().filter(|span| span.style & NOTE != 0) {
            if !(written.contains(&span.text.to_lowercase()) || open && span.text.bytes().all(|b| b.is_ascii_digit())) {
                as_written(span);
            }
        }
    });
}

pub fn as_written(span: &mut Span) {
    *span = Span { text: format!("[^{}]", span.text), style: span.style & !NOTE, link: None, src: span.src - 2, end: span.end + 1, drawn: None };
}

fn names(blocks: &[Block], out: &mut HashSet<String>) {
    for block in blocks {
        match block {
            Block::Notes(notes) => notes.iter().for_each(|note| {
                out.insert(note.name.to_lowercase());
                names(&note.blocks, out);
            }),
            Block::Quote(inner) | Block::Callout { blocks: inner, .. } | Block::Folded { blocks: inner, .. } => names(inner, out),
            Block::List { items, .. } => items.iter().for_each(|item| names(&item.blocks, out)),
            _ => {}
        }
    }
}

/// The room above the first of them, under the line that sets them apart, how
/// wide that is at most, the room between two, and that after a name.
const OVER: f64 = 9.;
const LINE: f64 = 120.;
const BETWEEN: f64 = 3.;
const AFTER: f64 = 8.;
/// How high the first line of a note is.
const HIGH: f64 = 22.;

/// Lays the notes out: each name in a column of its own, what it says beside
/// it in quieter letters.
pub fn lay(notes: &[Note], (room, x): (f64, f64), y: &mut f64, laid: &mut Laid) {
    laid.decos.push(Deco::Fill { x, y: *y, width: LINE.min(room), height: 1., radius: 0., alpha: 0xff, ink: Ink::Tertiary, pan: 0 });
    *y += OVER;
    let name = notes.iter().map(|note| text::wide(Style::Note, &note.name).ceil()).fold(8., f64::max).min(room / 4.);
    for (k, note) in notes.iter().enumerate() {
        if k > 0 {
            *y += BETWEEN;
        }
        let (top, high) = (*y, text::high(HIGH));
        laid.decos.push(Deco::Part { x, y: top, width: name, height: high, press: Press::new(Does::Back, note.at, &note.name) });
        text::put(&note.blocks, (room - name - AFTER).max(0.), x + name + AFTER, y, Ink::Secondary, laid);
        *y = y.max(top + high);
    }
}

#[cfg(test)]
mod tests {
    use super::super::drawing;
    use super::super::parts::Parts;
    use super::*;

    const TEXT: &str = "It is built[^1] and[^far] tested.\n\n[^1]: With `cargo`.\n[^far]: On two computers,\n\n    one after the other.";

    #[test]
    fn the_name_of_a_note_stands_raised_in_the_words_and_beside_what_it_says() {
        let laid = drawing::laid(&markdown::parse(TEXT, false), 600., Ink::Label, &Parts::default());
        let words = |n: usize| laid.lines[n].runs.iter().map(|run| run.text.as_str()).collect::<String>();
        assert_eq!([words(0), words(1), words(2), words(3)], ["It is built1 andfar tested.", "With cargo.", "On two computers,", "one after the other."]);
        let name = laid.lines[0].runs.iter().find(|run| run.text == "far").unwrap();
        assert!(name.looks & NOTE != 0 && name.ink == Ink::Accent && name.link.as_deref() == Some("#^far"));
        assert!(name.style.font().0 < Style::Body.font().0);
        // Its words are quieter, and begin where those of the others do.
        assert!(laid.lines[1..].iter().all(|line| line.x == laid.lines[1].x && line.x > 0.) && laid.lines[1].runs[0].ink == Ink::Secondary);
        let backs: Vec<_> = laid.decos.iter().filter_map(|deco| if let Deco::Part { y, press, .. } = deco { Some((press.does, press.words.to_string(), press.at, *y)) } else { None }).collect();
        let at = |name: &str| TEXT.rfind(&format!("[^{name}]:")).unwrap() + 2;
        assert_eq!(backs, [(Does::Back, "1".into(), at("1"), laid.lines[1].y), (Does::Back, "far".into(), at("far"), laid.lines[2].y)]);
    }

    #[test]
    fn a_name_as_small_as_a_figure_is_pressed_right_beside_it_as_well() {
        let laid = drawing::laid(&markdown::parse("Built[^1][site](https://a.test) and `so`[^2], with\n\n[^1]: Cargo.\n[^2]: Make.", false), 600., Ink::Label, &Parts::default());
        let line = &laid.lines[0];
        let at = |x: f64| laid.run_at(line.x + x, line.y + 10., &[]).and_then(|run| run.link.as_deref());
        let of = |text: &str| line.runs.iter().find(|run| run.text == text).map(|run| (run.x, run.x + run.width)).unwrap();
        let ((from, to), (site, _), (second, end)) = (of("1"), of("site"), of("2"));
        assert_eq!([at(from - 5.), at(from - 3.), at((from + to) / 2.)], [None, Some("#^1"), Some("#^1")]);
        // What leads somewhere itself has all of its own.
        assert_eq!(at(site + 1.), Some("https://a.test"));
        // Over the end of a name in a box as well.
        assert_eq!([at(second - 5.), at(second - 3.), at(end + 3.), at(end + 5.)], [None, Some("#^2"), Some("#^2"), None]);
    }

    #[test]
    fn a_line_begins_a_note_only_with_its_whole_name() {
        let name = |line: &str| begins(line).map(|(name, says)| (line[name].to_owned(), line[says..].to_owned()));
        assert_eq!(name("  [^a-1]:  It is."), Some(("a-1".into(), "It is.".into())));
        assert_eq!(name("[^1]:"), Some(("1".into(), String::new())));
        for line in ["    [^1]: In code.", "[^1] : No.", "[^]: No.", "[^a b]: No.", "[^`a`]: No.", "So [^1]: no.", "[1]: No."] {
            assert_eq!(name(line), None, "{line}");
        }
        assert_eq!(["[^", "[^1", "  [^1]", "[^1]:", "[^1] and", "[", "a[^1"].map(begun), [true, true, true, false, false, false, false]);
    }
}
