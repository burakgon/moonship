//! How the words of a message look while they are written (0.53): what will
//! read as bold, as a heading, as code or as a list is shown as that in the
//! field already. It is read by what reads the message once it is sent, so
//! both say the same. Nothing is hidden and no line is higher than another:
//! the signs stay where they were typed, paler than the words, and a list's
//! sign is a dot in its own room. The text is never changed.

use crate::app::files::syntax::{self, Tone};
use crate::app::{glyphs::Style, talk::markdown::{self, Block, Span}, talk::text::extension};
use std::ops::Range;
use std::sync::atomic::{AtomicBool, Ordering};

/// A text longer than this is shown as it is: it was pasted, and all of it is
/// read at each letter.
const MOST: usize = 40_000;

/// Whether anything looks so at all, as the settings say (0.54).
static SHOWN: AtomicBool = AtomicBool::new(true);

/// Whether what is written looks as it will read, from now on.
pub fn show(does: bool) {
    SHOWN.store(does, Ordering::Relaxed);
}

pub fn shown_now() -> bool {
    SHOWN.load(Ordering::Relaxed)
}

/// What the ink of a stretch is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ink {
    Words,
    Struck,
    Link,
    /// A word of code, by what it is in its language.
    Code(Tone),
    /// A sign that says how the words beside it look.
    Sign,
    /// The sign of a list, drawn as a dot.
    Dot,
}

/// How one stretch of a text looks. Those of a text are in its order and none
/// is over another; what lies between them looks as the field's words do.
#[derive(Debug, Clone, PartialEq)]
pub struct Shown {
    pub at: Range<usize>,
    pub style: Style,
    pub ink: Ink,
}

/// Gives each stretch of `blocks` that is said, with how it looks.
fn said(blocks: &mut [Block], out: &mut Vec<Shown>) {
    for block in blocks {
        let strong = matches!(block, Block::Heading(..));
        match block {
            Block::Code { lang, text, lines, .. } => {
                let language = syntax::language(&format!("x.{}", extension(lang)));
                let code = text.split('\n').zip(lines.iter()).filter(|(line, _)| !line.is_empty());
                for (line, at) in code {
                    let words = syntax::lex(language, line);
                    // Its words cover the line, or it is shown as it is.
                    let whole = words.iter().map(|(at, _)| at.len()).sum::<usize>() == line.len();
                    let words = if whole { words } else { vec![(0..line.len(), Tone::Plain)] };
                    out.extend(words.into_iter().map(|(word, tone)| Shown {
                        at: at + word.start..at + word.end,
                        style: Style::Mono,
                        ink: if tone == Tone::Plain { Ink::Words } else { Ink::Code(tone) },
                    }));
                }
            }
            Block::Quote(inner) => said(inner, out),
            Block::List { items, .. } => items.iter_mut().for_each(|item| said(&mut item.blocks, out)),
            block => markdown::each_text(std::slice::from_mut(block), &mut |spans| out.extend(spans.iter().map(|span| shown(span, strong)))),
        }
    }
}

fn shown(span: &Span, strong: bool) -> Shown {
    let has = |flag| span.style & flag != 0;
    let style = match (has(markdown::CODE), strong || has(markdown::BOLD), has(markdown::ITALIC)) {
        (true, ..) => Style::Mono,
        (_, true, true) => Style::StrongItalic,
        (_, true, _) => Style::Strong,
        (.., true) => Style::Italic,
        _ => Style::Body,
    };
    let ink = if span.link.is_some() { Ink::Link } else if has(markdown::STRIKE) { Ink::Struck } else { Ink::Words };
    Shown { at: span.src..(span.src + span.text.len()).min(span.end), style, ink }
}

/// The stretches of `text` that look otherwise than its other words.
pub fn of(text: &str) -> Vec<Shown> {
    const SIGNS: [char; 12] = ['*', '`', '~', '#', '-', '+', '>', '|', '[', '<', '=', ':'];
    if !shown_now() || text.len() > MOST || !text.contains(SIGNS) {
        return Vec::new();
    }
    let mut words = Vec::new();
    said(&mut markdown::typed(text, 0), &mut words);
    words.sort_by_key(|shown| shown.at.start);
    let mut all: Vec<Shown> = Vec::new();
    let mut at = 0;
    let ends = Shown { at: text.len()..text.len(), style: Style::Body, ink: Ink::Words };
    for shown in words.into_iter().chain([ends]) {
        if shown.at.start < at || shown.at.end < shown.at.start || text.get(at..shown.at.start).is_none() || text.get(shown.at.clone()).is_none() {
            continue;
        }
        signs(text, at..shown.at.start, &mut all);
        at = shown.at.end;
        if shown.style != Style::Body || shown.ink != Ink::Words {
            all.push(shown);
        }
    }
    all
}

/// What lies between two stretches that are said are signs. The numbers of a
/// list are read as they are.
fn signs(text: &str, of: Range<usize>, all: &mut Vec<Shown>) {
    let mut start = of.start;
    for part in text[of.clone()].split('\n') {
        let end = start + part.len();
        let begins = start == 0 || text[..start].ends_with('\n');
        let followed = end == of.end && end < text.len() && !text[end..].starts_with('\n');
        let mut from = start;
        // Past the signs of a quote, the list's own; of a list in a list
        // begun on one line each.
        let mut rest = if begins && followed { part } else { "" };
        loop {
            let bare = rest.trim_start_matches([' ', '\t']);
            let sign = end - bare.len();
            let Some(first) = bare.chars().next() else { break };
            let after = &bare[first.len_utf8()..];
            let number = bare.trim_start_matches(|c: char| c.is_ascii_digit());
            if first == '>' {
                rest = after;
            } else if matches!(first, '-' | '*' | '+') && after.starts_with([' ', '\t']) {
                sign_at(text, from..sign, all);
                all.push(Shown { at: sign..sign + 1, style: Style::Body, ink: Ink::Dot });
                from = sign + 1;
                rest = after;
            } else if number.len() < bare.len() && number.starts_with(['.', ')']) {
                sign_at(text, from..sign, all);
                from = end - number.len() + 1;
                rest = &number[1..];
            } else {
                break;
            }
        }
        sign_at(text, from..end, all);
        start = end + 1;
    }
}

fn sign_at(text: &str, of: Range<usize>, all: &mut Vec<Shown>) {
    let bare = text[of.clone()].trim_start();
    let from = of.end - bare.len();
    let to = from + bare.trim_end().len();
    if from < to {
        all.push(Shown { at: from..to, style: Style::Body, ink: Ink::Sign });
    }
}

/// Those of `all` that lie in `of`, cut to it, with what is between them: each
/// stretch, and how it looks if that is not as the field's words do.
pub fn within(all: &[Shown], of: Range<usize>) -> impl Iterator<Item = (Range<usize>, Option<&Shown>)> {
    let first = all.partition_point(|shown| shown.at.end <= of.start);
    let (mut next, mut at) = (all[first..].iter().peekable(), of.start);
    std::iter::from_fn(move || {
        if at >= of.end {
            return None;
        }
        let begun = next.peek().filter(|shown| shown.at.start < of.end);
        let (to, shown) = match begun {
            Some(shown) if shown.at.start <= at => (shown.at.end.min(of.end), next.next()),
            Some(shown) => (shown.at.start, None),
            None => (of.end, None),
        };
        let stretch = at..to;
        at = to;
        Some((stretch, shown))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn told(text: &str) -> Vec<(&str, Style, Ink)> {
        of(text).into_iter().map(|shown| (&text[shown.at.clone()], shown.style, shown.ink)).collect()
    }

    #[test]
    fn what_is_written_looks_as_it_will_read_and_its_signs_stay() {
        let sign = |sign| (sign, Style::Body, Ink::Sign);
        assert_eq!(told("Make it **bold** and *soft*, with `code`"), [sign("**"), ("bold", Style::Strong, Ink::Words), sign("**"), sign("*"), ("soft", Style::Italic, Ink::Words), sign("*"), sign("`"), ("code", Style::Mono, Ink::Words), sign("`")]);
        assert_eq!(told("# What to do\nAll"), [sign("#"), ("What to do", Style::Strong, Ink::Words)]);
        assert_eq!(told("> said\n\n~~gone~~"), [sign(">"), sign("~~"), ("gone", Style::Body, Ink::Struck), sign("~~")]);
        assert_eq!(told("```\nlet a;\n\nlet b;\n```"), [sign("```"), ("let a;", Style::Mono, Ink::Words), ("let b;", Style::Mono, Ink::Words), sign("```")]);
    }

    #[test]
    fn code_has_the_colours_of_its_language() {
        let word = |word, tone| (word, Style::Mono, Ink::Code(tone));
        let plain = |word| (word, Style::Mono, Ink::Words);
        let sign = |sign| (sign, Style::Body, Ink::Sign);
        assert_eq!(told("```rust\nlet n = 12; // ä\n```"), [sign("```rust"), word("let", Tone::Keyword), plain(" n = "), word("12", Tone::Number), plain("; "), word("// ä", Tone::Comment), sign("```")]);
        assert_eq!(told("- a\n  ```sh\n  echo \"b\"\n  ```")[2..4], [plain("echo "), word("\"b\"", Tone::Value)]);
    }

    #[test]
    fn the_sign_of_a_list_is_a_dot_and_its_numbers_are_words() {
        let dot = |sign| (sign, Style::Body, Ink::Dot);
        assert_eq!(told("- one\n  * two\n+ three"), [dot("-"), dot("*"), dot("+")]);
        assert_eq!(told("1. one\n2) **two**"), [("**", Style::Body, Ink::Sign), ("two", Style::Strong, Ink::Words), ("**", Style::Body, Ink::Sign)]);
        assert_eq!(told("- **a** b")[0], dot("-"));
    }

    #[test]
    fn names_of_files_and_what_is_not_finished_stay_words() {
        for plain in ["See src/*.ts and __init__.py", "#", "# ", "- ", "2 * 3 * 4", "**not yet", "```\nlet a;", "Heading\n-", "a - b"] {
            assert_eq!(told(plain), [], "{plain}");
        }
    }

    #[test]
    fn a_line_is_gone_through_whole_in_its_order() {
        let text = "a **b** c";
        let all = of(text);
        for (from, to) in [(0, 9), (3, 5), (1, 8), (7, 9)] {
            let parts: Vec<_> = within(&all, from..to).collect();
            assert_eq!(parts.iter().map(|(at, _)| &text[at.clone()]).collect::<String>(), text[from..to]);
            assert!(parts.iter().all(|(at, _)| !at.is_empty()));
        }
    }
}
