//! What is drawn in the place of a text that may end the App. Others wrote it,
//! the system draws it, and where the system cannot, the App ends, and again at
//! each start, for the text is there again. A start that has to open whatever
//! happens gives the system letters that it has one picture of each for, and
//! nothing that it has to put together first: no marks, no signs that are not
//! seen, no emoji, no script whose letters change beside each other.
use std::borrow::Cow;
use std::sync::atomic::{AtomicBool, Ordering};

static PLAIN: AtomicBool = AtomicBool::new(false);

/// From now on this program draws plain letters alone.
pub fn only_plain_letters() {
    PLAIN.store(true, Ordering::Relaxed);
}

fn plain(letter: char) -> bool {
    // Latin, Greek, Cyrillic; the signs that stand between words; what a list
    // is drawn with; Japanese, Chinese and Korean.
    matches!(u32::from(letter), 0x20..=0x7e | 0xa1..=0xac | 0xae..=0x24f | 0x370..=0x482 | 0x48a..=0x52f
        | 0x2010..=0x2027 | 0x2030..=0x205e | 0x20a0..=0x20bf | 0x2190..=0x27bf
        | 0x3001..=0x3029 | 0x3030..=0x3098 | 0x309b..=0x30ff | 0x3400..=0x4dbf | 0x4e00..=0x9fff | 0xac00..=0xd7a3 | 0xff01..=0xff60)
}

/// `text` as it is to be drawn.
pub(crate) fn drawn(text: &str) -> Cow<'_, str> {
    let drawn = if PLAIN.load(Ordering::Relaxed) { plainly(text) } else { Cow::Borrowed(text) };
    #[cfg(debug_assertions)]
    {
        // In a test, a sign that ends the App as it is drawn.
        static ENDS_AT: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
        let ends_at = ENDS_AT.get_or_init(|| std::env::var("MOONSHIP_TEST_ENDS_AT").ok());
        assert!(!ends_at.as_ref().is_some_and(|sign| drawn.contains(sign)), "MOONSHIP_TEST_ENDS_AT ends it at {drawn:?}");
    }
    drawn
}

/// A dot for each that is no plain letter, and as many bytes: where a line
/// breaks is told in these.
fn plainly(text: &str) -> Cow<'_, str> {
    if text.chars().all(plain) {
        return Cow::Borrowed(text);
    }
    let mut drawn = String::with_capacity(text.len());
    for letter in text.chars() {
        match letter.len_utf8() {
            _ if plain(letter) => drawn.push(letter),
            1 => drawn.push(' '),
            2 => drawn.push('·'),
            3 => drawn.push('•'),
            _ => drawn.push_str("··"),
        }
    }
    Cow::Owned(drawn)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_no_plain_letter_is_a_dot_and_every_place_in_the_text_stays() {
        for own in ["Fix the login — “soon”", "Çağrı, İstanbul’da", "Привет", "Ελλάδα", "日本語の名前", "한국어", "→ ⌘K ✓ │ 12 €", ""] {
            assert!(matches!(plainly(own), Cow::Borrowed(text) if text == own), "{own:?}");
        }
        for (text, drawn) in [("\u{feff}using System;", "•using System;"), ("Fix 🚀", "Fix ··"), ("u\u{308}", "u·"), ("a\tb\u{7}", "a b "), ("مرحبا", "·····"), ("క్ష", "•••"), ("👩‍💻", "··•··")] {
            assert_eq!(plainly(text), drawn);
            assert_eq!(text.len(), drawn.len());
        }
        for letter in (0..=0x10ffff).filter_map(char::from_u32) {
            let text = letter.to_string();
            let drawn = plainly(&text);
            assert!(drawn.len() == text.len() && drawn.chars().all(plain), "{letter:?}");
        }
    }
}
