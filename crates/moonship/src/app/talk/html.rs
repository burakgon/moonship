//! The small HTML that is read in a line of an answer: what says how words
//! look, in pairs with nothing in them but their name; a link and a picture,
//! by where they lead; a line break and a comment. Nothing else of it is, and
//! what else a tag says goes: all that is no such tag is text, as words are
//! that name one.

use super::markdown::{BOLD, CODE, Flags, ITALIC, MARK, SMALL, STRIKE, SUB, SUP, UNDER};
use std::ops::Range;

/// The pairs, and how what is between them looks.
pub const TAGS: [(&str, Flags); 26] = [
    ("b", BOLD),
    ("strong", BOLD),
    ("i", ITALIC),
    ("em", ITALIC),
    ("cite", ITALIC),
    ("dfn", ITALIC),
    ("var", ITALIC),
    ("s", STRIKE),
    ("strike", STRIKE),
    ("del", STRIKE),
    ("u", UNDER),
    ("ins", UNDER),
    ("code", CODE),
    ("kbd", CODE),
    ("samp", CODE),
    ("tt", CODE),
    ("sub", SUB),
    ("sup", SUP),
    ("mark", MARK),
    ("small", SMALL),
    ("h1", BOLD),
    ("h2", BOLD),
    ("h3", BOLD),
    ("h4", BOLD),
    ("h5", BOLD),
    ("h6", BOLD),
];

/// A piece of HTML in a line, and where it ends.
pub enum Tag {
    Break(usize),
    Comment(usize),
    /// What is between `<b>` and `</b>`, for one, how it looks, and the end
    /// of the last.
    Pair(usize, usize, Flags, usize),
    /// What is between `<a href="…">` and `</a>`, where it leads, and the
    /// end.
    Link(usize, usize, String, usize),
    /// Where the words of `<img alt="…" src="…">` are, and where the picture
    /// is, and the end.
    Picture(Range<usize>, Range<usize>, usize),
}

/// Whether `name` stands at `at`, in letters of any size.
pub fn says(c: &[char], at: usize, to: usize, name: &str) -> bool {
    let end = at + name.len();
    end <= to && c[at..end].iter().zip(name.chars()).all(|(a, b)| a.eq_ignore_ascii_case(&b))
}

/// Whether `name` stands at `at`, in letters of any size, and `>` right
/// behind it.
pub fn named_at(c: &[char], at: usize, to: usize, name: &str) -> bool {
    let end = at + name.len();
    end < to && c[end] == '>' && says(c, at, to, name)
}

/// One of the things a tag says beside its name: its own name, in small
/// letters, and where its value stands.
pub type Said = (String, Range<usize>);

/// What the tag `name` that begins at `at` says, and where the tag ends. None
/// where it is no such tag, or does not end.
pub fn attributes(c: &[char], at: usize, to: usize, name: &str) -> Option<(Vec<Said>, usize)> {
    let mut i = at + 1 + name.len();
    if c.get(at) != Some(&'<') || !says(c, at + 1, to, name) || i >= to || !(c[i].is_whitespace() || matches!(c[i], '>' | '/')) {
        return None;
    }
    let mut said = vec![];
    loop {
        while i < to && (c[i].is_whitespace() || c[i] == '/') {
            i += 1;
        }
        if i < to && c[i] == '>' {
            return Some((said, i + 1));
        }
        let from = i;
        while i < to && !c[i].is_whitespace() && !matches!(c[i], '=' | '>' | '/' | '<' | '"' | '\'') {
            i += 1;
        }
        if i == from {
            return None;
        }
        let key: String = c[from..i].iter().collect();
        let mut value = i..i;
        if i < to && c[i] == '=' {
            i += 1;
            let quote = c[..to].get(i).copied().filter(|x| matches!(x, '"' | '\''));
            let from = i + usize::from(quote.is_some());
            let end = (from..to).find(|k| quote.map_or_else(|| c[*k].is_whitespace() || c[*k] == '>', |quote| c[*k] == quote));
            value = from..end?;
            i = value.end + usize::from(quote.is_some());
        }
        said.push((key.to_ascii_lowercase(), value));
    }
}

/// What stands in `value`, a sign that HTML spells out as the sign it is.
pub fn value(c: &[char], value: &Range<usize>) -> String {
    let written: String = c[value.clone()].iter().collect();
    let read = if written.contains('&') { written.replace("&quot;", "\"").replace("&#39;", "'").replace("&amp;", "&") } else { written };
    read.trim().to_owned()
}

/// Whether what a text that streams ends with is a tag half written: its
/// name, or a link or a picture before its `>`.
pub fn half(c: &[char], at: usize, to: usize) -> bool {
    let written: String = c[at + 1..to].iter().take(9).collect::<String>().to_ascii_lowercase();
    let name = written.strip_prefix('/').unwrap_or(&written);
    TAGS.iter().map(|(name, _)| *name).chain(["br/", "br /", "!--", "a ", "img "]).any(|tag| tag.starts_with(name))
        || ["a ", "img "].iter().any(|tag| written.starts_with(tag)) && !c[at..to].contains(&'>')
}
