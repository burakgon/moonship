//! Letters as a search takes them for one another: small and great, and with
//! their marks or without. People write "isik" for "Işık" as often as not.

/// A letter in its small form. The small İ is an i and a dot apart: here it
/// is the i alone, one letter for one.
fn small(c: char) -> char {
    c.to_lowercase().next().unwrap_or(c)
}

/// A letter without its case and its marks. Every i is the same one: i and
/// İ, ı and I.
fn bare(c: char) -> char {
    match small(c) {
        'ç' => 'c',
        'ğ' => 'g',
        'ı' => 'i',
        'ş' => 's',
        'ä' | 'á' | 'â' | 'à' | 'ã' | 'å' => 'a',
        'é' | 'ë' | 'ê' | 'è' => 'e',
        'í' | 'ï' | 'î' | 'ì' => 'i',
        'ñ' => 'n',
        'ö' | 'ó' | 'ô' | 'ò' | 'õ' => 'o',
        'ü' | 'ú' | 'û' | 'ù' => 'u',
        c => c,
    }
}

/// Words so, for a list of names to be looked through: both what is typed
/// and what is there.
pub fn folded(words: &str) -> String {
    if words.is_ascii() { words.to_ascii_lowercase() } else { words.chars().filter(|c| !is_mark(*c)).map(bare).collect() }
}

/// Words that are looked for as they were typed, their case aside: their
/// marks count, see `meant`.
pub fn typed(words: &str) -> String {
    words.chars().map(small).collect()
}

/// Whether `c` can be the letter that was typed: one typed without a mark is
/// found with any, one with a mark with that alone. So "is" finds "iş", and
/// "iş" not every "is".
pub fn meant(typed: char, c: char) -> bool {
    let (want, found) = (small(typed), small(c));
    want == found || want.is_ascii() && want == bare(found) || same(typed, c)
}

/// Whether `c` is the letter `want`, its case alone aside: for what may be
/// written over where it is found. There ı and i are two letters, and an I is
/// the great one of both.
pub fn same(want: char, c: char) -> bool {
    want == c || small(want) == small(c) || matches!((want, c), ('ı', 'I') | ('I', 'ı'))
}

/// Whether what was typed is somewhere in `line`, as `meant` tells its
/// letters. Nothing typed is in all.
pub fn has(line: &str, typed: &str) -> bool {
    typed.is_empty() || next(line, &letters(typed), 0, &meant).is_some()
}

/// Whether `line` begins with what was typed, told so.
pub fn begins(line: &str, typed: &str) -> bool {
    let mut line = Letters { line, at: 0 };
    letters(typed).into_iter().all(|want| line.next().is_some_and(|(_, c)| meant(want, c)))
}

/// Whether the letters that were typed are in `line` one after another,
/// whatever stands between them: "wrtq" in "writing_queue".
pub fn in_order(line: &str, typed: &str) -> bool {
    let mut line = Letters { line, at: 0 };
    letters(typed).into_iter().all(|want| line.any(|(_, c)| meant(want, c)))
}

/// Where `words` are in `line`, one after another, as `same` tells a letter
/// of them from one there and where that place `fits`: ranges of its bytes.
pub fn places(line: &str, words: &str, same: impl Fn(char, char) -> bool, fits: impl Fn(usize, usize) -> bool) -> Vec<(usize, usize)> {
    let words = letters(words);
    let mut found = Vec::new();
    let mut from = 0;
    while let Some((at, end)) = next(line, &words, from, &same) {
        if fits(at, end) {
            found.push((at, end));
            from = end;
        } else {
            from = at + line[at..].chars().next().map_or(1, char::len_utf8);
        }
    }
    found
}

/// The first place of `words` that begins at `from` or after.
fn next(line: &str, words: &[char], from: usize, same: &impl Fn(char, char) -> bool) -> Option<(usize, usize)> {
    let (first, others) = words.split_first()?;
    let mut rest = Letters { line, at: from };
    while let Some((at, c)) = rest.next() {
        if same(*first, c) {
            let mut after = rest.clone();
            if others.iter().all(|want| after.next().is_some_and(|(_, c)| same(*want, c))) {
                return Some((at, after.at));
            }
        }
    }
    None
}

fn letters(words: &str) -> Vec<char> {
    Letters { line: words, at: 0 }.map(|(_, c)| c).collect()
}

/// The letters of a line and where each begins; `at` is where the last one
/// ends. One whose mark stands apart after it, as in the names of files on a
/// Mac, is one letter with it.
#[derive(Clone)]
struct Letters<'a> {
    line: &'a str,
    at: usize,
}

impl Iterator for Letters<'_> {
    type Item = (usize, char);

    fn next(&mut self) -> Option<(usize, char)> {
        let at = self.at;
        let mut rest = self.line[at..].chars();
        let mut letter = rest.next()?;
        self.at += letter.len_utf8();
        // The bytes such marks begin with.
        while matches!(self.line.as_bytes().get(self.at), Some(0xcc | 0xcd)) {
            let Some(mark) = rest.next().filter(|c| is_mark(*c)) else { break };
            letter = joined(letter, mark);
            self.at += mark.len_utf8();
        }
        Some((at, letter))
    }
}

/// Whether it is a mark that stands apart from its letter.
fn is_mark(c: char) -> bool {
    ('\u{300}'..='\u{36f}').contains(&c)
}

/// A letter with the mark that stood apart after it: the letter alone where
/// they are none that is known.
fn joined(letter: char, mark: char) -> char {
    let (plain, whole) = match mark {
        '\u{300}' => ("aeiou", "àèìòù"),
        '\u{301}' => ("aeiou", "áéíóú"),
        '\u{302}' => ("aeiou", "âêîôû"),
        '\u{303}' => ("ano", "ãñõ"),
        '\u{306}' => ("g", "ğ"),
        '\u{307}' if letter == 'I' => return 'İ',
        '\u{308}' => ("aeiou", "äëïöü"),
        '\u{30a}' => ("a", "å"),
        '\u{327}' => ("cs", "çş"),
        _ => return letter,
    };
    let of = small(letter);
    let whole = plain.chars().zip(whole.chars()).find(|(plain, _)| *plain == of).map_or(letter, |(_, whole)| whole);
    if letter == of { whole } else { whole.to_uppercase().next().unwrap_or(whole) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found<'a>(line: &'a str, words: &str, same: fn(char, char) -> bool) -> Vec<&'a str> {
        places(line, words, same, |_, _| true).into_iter().map(|(at, end)| &line[at..end]).collect()
    }

    #[test]
    fn names_are_looked_through_without_case_and_marks() {
        for words in ["İstanbul’da ışık", "istanbul’da ışık", "ISTANBUL’DA IŞIK", "İSTANBUL’DA İSİK", "i\u{307}stanbul’da ıs\u{327}ık"] {
            assert_eq!(folded(words), "istanbul’da isik", "{words}");
        }
        assert_eq!(folded("Çok GÜZEL öğe"), "cok guzel oge");
        assert_eq!(folded("Crème BRÛLÉE №5 — ẞ"), "creme brulee №5 — ß");
    }

    #[test]
    fn a_letter_typed_without_its_mark_is_found_with_it_and_not_the_other_way_round() {
        assert_eq!(found("Işık IŞIK isik İsik ışık", "isik", meant), ["Işık", "IŞIK", "isik", "İsik", "ışık"]);
        assert_eq!(found("Işık IŞIK isik İsik ışık", "ışık", meant), ["Işık", "IŞIK", "ışık"]);
        // As it is kept of what was typed, or as it was typed.
        for words in ["İstanbul", "ISTANBUL", "istanbul", &typed("İstanbul"), &typed("ISTANBUL")] {
            assert_eq!(found("istanbul İSTANBUL Istanbul", words, meant), ["istanbul", "İSTANBUL", "Istanbul"], "{words}");
        }
        assert_eq!(found("This is an iş, bu İŞ", "iş", meant), ["iş", "İŞ"]);
        assert_eq!(found("This is an iş", "is", meant), ["is", "is", "iş"]);
        assert_eq!(found("Çözüm çözüm cozum", "Cozum", meant), ["Çözüm", "çözüm", "cozum"]);
        assert_eq!(found("çözüm cozum ÇÖZÜM", "çözüm", meant), ["çözüm", "ÇÖZÜM"]);
    }

    #[test]
    fn a_mark_that_stands_apart_is_its_letters() {
        for typed in ["içerik", "icerik", "İÇERİK", "ICER", "ÇER", "i\u{307}c\u{327}er", ""] {
            assert!(has("İçerik.md", typed) && has("I\u{307}c\u{327}erik.md", typed) && has("docs/içerik.md", typed), "{typed}");
        }
        assert!(!has("icerik.md", "içerik") && !has("İçerik.md", "içerikler") && !has("", "a"));
        assert!(begins("Işık", "isi") && begins("Işık", "IŞ") && begins("Işık", "") && !begins("Işık", "ş") && !begins("Iş", "ışı"));
        assert!(begins("U\u{308}st", "üs") && begins("ÜST", "us") && has("Bu\u{308}yu\u{308}k", "yük"));
        // Its place holds the mark, a known one or not, and one is the same
        // letter however it is written.
        assert_eq!(found("bir s\u{327}ey, x\u{33f}y", "şey", same), ["s\u{327}ey"]);
        assert_eq!(found("bir s\u{327}ey, x\u{33f}y", "xy", meant), ["x\u{33f}y"]);
        assert_eq!(found("C\u{327}, ç, Ç", "Ç", |want, c| want == c), ["C\u{327}", "Ç"]);
        assert_eq!(found("I\u{307} İ i I", "İ", |want, c| want == c), ["I\u{307}", "İ"]);
    }

    #[test]
    fn what_may_be_written_over_is_found_letter_for_letter() {
        assert_eq!(found("kır Kır KIR kir Kir KİR", "kır", same), ["kır", "Kır", "KIR"]);
        assert_eq!(found("kır Kır KIR kir Kir KİR", "kir", same), ["KIR", "kir", "Kir", "KİR"]);
        assert_eq!(found("kır KIR kir KİR", "KIR", same), ["kır", "KIR", "kir", "KİR"]);
        assert_eq!(found("İstanbul istanbul ISTANBUL", "istanbul", same), ["İstanbul", "istanbul", "ISTANBUL"]);
        assert_eq!(found("is and iş", "is", same), ["is"]);
        assert_eq!(found("is and iş", "iş", same), ["iş"]);
    }

    #[test]
    fn places_follow_one_another_and_one_that_does_not_fit_hides_none() {
        assert_eq!(found("aaaaa", "aa", same), ["aa", "aa"]);
        assert!(found("aaaa", "", same).is_empty() && found("", "a", same).is_empty() && found("ab", "abc", same).is_empty());
        assert_eq!(places("xa a a", "a a", same, |at, _| at != 1), [(3, 6)]);
        assert_eq!(places("文🌙文", "文", same, |_, _| true), [(0, 3), (7, 10)]);
    }
}
