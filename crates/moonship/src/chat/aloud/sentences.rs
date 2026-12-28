//! Where sentences end, and words, in the scripts that voices read.
use std::ops::Range;

/// The marks a line may end with as a sentence does.
const LAST: &str = ".!?؟۔।॥…:;。！？：；";
/// Those that end a sentence where a blank comes after.
const SPACED: &str = ".!?۔।॥";
/// Those of Chinese and Japanese, after which none comes.
const CLOSE: &str = "。！？";
/// The question mark of Arabic, after which one may be left out.
const ARABIC: char = '؟';
/// What closes after them: quotes and brackets.
const CLOSERS: &str = "\"'”’“)]）」』";

/// Where what closes from `at` on ends: any of `CLOSERS`, then, with a blank
/// or without, a French one with what closes after that.
fn closed(chars: &[char], mut at: usize) -> usize {
    let skip = |mut at: usize, of: &str| {
        while chars.get(at).is_some_and(|c| of.contains(*c)) {
            at += 1;
        }
        at
    };
    at = skip(at, CLOSERS);
    french(chars, at)
}

fn french(chars: &[char], at: usize) -> usize {
    let mut after = at;
    while chars.get(after).is_some_and(|c| matches!(c, ' ' | '\u{a0}' | '\u{202f}')) {
        after += 1;
    }
    if chars.get(after) != Some(&'»') {
        return at;
    }
    after += 1;
    while chars.get(after).is_some_and(|c| "\"'”’)]".contains(*c)) {
        after += 1;
    }
    after
}

/// One mark that closes, of any kind, then only those that cannot open: a
/// second straight quote may open the next sentence.
fn closed_once(chars: &[char], mut at: usize, any: &str, only: &str) -> usize {
    if chars.get(at).is_some_and(|c| any.contains(*c)) {
        at += 1;
        while chars.get(at).is_some_and(|c| only.contains(*c)) {
            at += 1;
        }
    }
    at
}

fn blanks(chars: &[char], mut at: usize) -> usize {
    while chars.get(at).is_some_and(|c| c.is_whitespace()) {
        at += 1;
    }
    at
}

/// Where the sentence that the mark at `at` may end does end, with what
/// closes after it: `Ok` where the next one may begin right there, `Err`
/// where only a blank would end it.
fn end_at(chars: &[char], at: usize) -> Option<Result<usize, usize>> {
    match chars[at] {
        c if CLOSE.contains(c) => Some(Ok(closed_once(chars, at + 1, "\"'”’）」』", "”’）」』"))),
        ARABIC => Some(Ok(french(chars, closed_once(chars, at + 1, "\"'”’)]", "”’)]")))),
        c if SPACED.contains(c) => Some(Err(closed(chars, at + 1))),
        _ => None,
    }
}

/// Whether `line` ends as a sentence does.
pub fn ended(line: &str) -> bool {
    let chars: Vec<char> = line.chars().collect();
    let from = chars.len().saturating_sub(16);
    (from..chars.len()).rev().any(|at| LAST.contains(chars[at]) && closed(&chars, at + 1) == chars.len())
}

/// Where each sentence of `text` ends, after the blanks that follow it; the
/// last is where the text does.
pub fn ends(text: &str) -> Vec<usize> {
    let chars: Vec<char> = text.chars().collect();
    let bytes: Vec<usize> = text.char_indices().map(|(at, _)| at).chain([text.len()]).collect();
    let mut all = vec![];
    let (mut at, mut last) = (0, 0);
    while at < chars.len() {
        let end = match end_at(&chars, at) {
            _ if chars[at] == '\n' => at + 1,
            Some(Ok(end)) => blanks(&chars, end),
            Some(Err(end)) if chars.get(end).is_some_and(|c| c.is_whitespace()) => blanks(&chars, end),
            _ => {
                at += 1;
                continue;
            }
        };
        if end < chars.len() && chars[last..end].iter().any(|c| !c.is_whitespace()) {
            all.push(bytes[end]);
            last = end;
        }
        at = end;
    }
    all.push(text.len());
    all
}

/// `text` in pieces of at most `most` letters, each up to the end of a
/// sentence, or of a word where one is longer.
pub fn split(text: &str, most: usize) -> Vec<Range<usize>> {
    let chars: Vec<char> = text.chars().collect();
    let bytes: Vec<usize> = text.char_indices().map(|(at, _)| at).chain([text.len()]).collect();
    let mut pieces = vec![];
    let mut to = chars.len();
    while to > 0 && chars[to - 1].is_whitespace() {
        to -= 1;
    }
    let mut from = blanks(&chars, 0).min(to);
    while to - from > most {
        let mut cut = from;
        let mut at = from;
        while at < from + most {
            let end = match end_at(&chars, at) {
                Some(Ok(end)) if chars[at] != ARABIC || chars.get(end).is_none_or(|c| c.is_whitespace()) => end,
                Some(Err(end)) if chars.get(end).is_none_or(|c| c.is_whitespace()) => end,
                _ => {
                    at += 1;
                    continue;
                }
            };
            if end <= from + most {
                cut = end;
            }
            at = end;
        }
        if cut == from {
            cut = (from + 1..from + most).rev().find(|at| chars[*at] == ' ').unwrap_or(from + most);
        }
        let end = (from..cut).rev().find(|at| !chars[*at].is_whitespace()).map_or(cut, |at| at + 1);
        pieces.push(bytes[from]..bytes[end]);
        from = blanks(&chars, cut).min(to);
    }
    if from < to {
        pieces.push(bytes[from]..bytes[to]);
    }
    pieces
}

/// The word of `text` at the byte `at`, or the next: from blank to blank, and
/// in Chinese, Japanese and Arabic also to where a sentence ends.
pub fn word_at(text: &str, at: usize) -> Range<usize> {
    let mut at = at.min(text.len());
    while !text.is_char_boundary(at) {
        at -= 1;
    }
    at += text[at..].len() - text[at..].trim_start().len();
    let from = text[..at].char_indices().rev().take_while(|(_, c)| !c.is_whitespace()).last().map_or(at, |(from, _)| from);
    let to = text[at..].find(char::is_whitespace).map_or(text.len(), |end| at + end);
    let chars: Vec<char> = text[from..to].chars().collect();
    let bytes: Vec<usize> = text[from..to].char_indices().map(|(n, _)| from + n).chain([to]).collect();
    let ends = |c: char| CLOSE.contains(c) || c == ARABIC;
    let mut first = 0;
    while first < chars.len() {
        let mut last = first;
        while last < chars.len() && !ends(chars[last]) {
            last += 1;
        }
        while last < chars.len() && ends(chars[last]) {
            last += 1;
        }
        last = closed_once(&chars, last, if last > first && ends(chars[last - 1]) { "\"'”’)]）」』" } else { "" }, "”’)]）」』");
        if bytes[last] > at {
            return bytes[first]..bytes[last];
        }
        first = last;
    }
    from..to
}
