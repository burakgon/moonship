//! A thing in a field's words, as a picture or a file, is held and dragged to
//! another place among them (0.54): the caret shows where it goes, and one
//! Undo has it back where it was.

use super::Editor;
use super::lists::Edit;
use std::ops::Range;

/// How far the pointer goes before a press is a drag, in points.
const FAR: f64 = 4.;

#[derive(Debug, Clone)]
pub struct Carried {
    at: Range<usize>,
    from: (f64, f64),
    moved: bool,
}

impl Carried {
    pub fn new(at: Range<usize>, from: (f64, f64)) -> Carried {
        Carried { at, from, moved: false }
    }
}

/// `text` with the piece `at` of it at `to`: it takes one of the blanks
/// around it along, and has one on either side where it comes between words.
/// None where that is where it is.
fn moved(text: &str, at: Range<usize>, to: usize) -> Option<Edit> {
    if (at.start..=at.end).contains(&to) {
        return None;
    }
    let piece = &text[at.clone()];
    let blank = |c: Option<char>| c.is_none_or(char::is_whitespace);
    // Between two blanks only one of them stays.
    let after = text[at.end..].starts_with(' ') && blank(text[..at.start].chars().next_back());
    let before = !after && text[at.end..].chars().next().is_none_or(|c| c == '\n') && text[..at.start].ends_with(' ');
    let cut = at.start - usize::from(before)..at.end + usize::from(after);
    if cut.contains(&to) || cut.end == to {
        return None;
    }
    let lead = if blank(text[..to].chars().next_back()) { "" } else { " " };
    let tail = if blank(text[to..].chars().next()) && (to < text.len()) { "" } else { " " };
    let put = format!("{lead}{piece}{tail}");
    let (whole, new, start) = if to < cut.start {
        (to..cut.end, format!("{put}{}", &text[to..cut.start]), to + lead.len())
    } else {
        (cut.start..to, format!("{}{put}", &text[cut.end..to]), to - (cut.end - cut.start) + lead.len())
    };
    Some(Edit::new(whole, new, start + piece.len()))
}

impl Editor {
    /// Whether a thing is on its way to another place.
    pub fn carrying(&self) -> bool {
        self.carried.as_ref().is_some_and(|carried| carried.moved)
    }

    /// The pointer went to a point, in pixels, over the place `to`.
    pub(super) fn carries(&mut self, to: usize, (x, y): (f64, f64), scale: f64) {
        let Some(carried) = &mut self.carried else { return };
        carried.moved |= (x - carried.from.0).hypot(y - carried.from.1) >= FAR * scale;
        if carried.moved {
            self.field.set_cursor(to, false);
            self.whole_things();
        }
    }

    /// It is let go: it stands where the caret is.
    pub(super) fn lets_go(&mut self) {
        let Some(carried) = self.carried.take().filter(|carried| carried.moved) else { return };
        if let Some(edit) = moved(&self.field.value, carried.at, self.field.cursor) {
            self.step(edit);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_thing_is_moved_among_the_words_with_a_blank_on_either_side() {
        for (text, piece, to, after) in [
            ("Look at @a.rs and mend it", "@a.rs", 0, "@a.rs Look at and mend it"),
            ("Look at @a.rs and mend it", "@a.rs", 25, "Look at and mend it @a.rs "),
            ("@a.rs mend", "@a.rs", 10, "mend @a.rs "),
            ("One @a.rs\ntwo", "@a.rs", 10, "One\n@a.rs two"),
            ("[one] [two] x", "[two]", 0, "[two] [one] x"),
            ("a[x]b c", "[x]", 7, "ab c [x] "),
        ] {
            let start = text.find(piece).unwrap();
            let edit = moved(text, start..start + piece.len(), to).unwrap();
            let mut new = text.to_owned();
            new.replace_range(edit.cut.clone(), &edit.text);
            assert_eq!(new, after, "{text}");
            assert!(new[..edit.to].ends_with(piece), "{text}");
        }
        assert_eq!(moved("a @b c", 2..4, 4), None);
        assert_eq!(moved("a @b c", 2..4, 5), None);
    }
}
