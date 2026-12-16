//! Query normalization shared by the terminal and computer pickers.

pub(super) fn fold(value: &str) -> String {
    if value.is_ascii() {
        return value.to_ascii_lowercase();
    }
    value
        .chars()
        .flat_map(char::to_lowercase)
        .filter_map(|c| {
            Some(match c {
                '\u{300}'..='\u{36f}' => return None,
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
                other => other,
            })
        })
        .collect()
}

/// How well `word` is found in a name, where it belongs or what else is said
/// of it, all folded: the less, the better; None if it is not.
pub(super) fn score(word: &str, name: &str, place: &str, more: &str) -> Option<usize> {
    let starts_a_word = |text: &str| text.split(|c: char| !c.is_alphanumeric()).any(|part| part.starts_with(word));
    if name.starts_with(word) {
        Some(0)
    } else if starts_a_word(name) {
        Some(1)
    } else if name.contains(word) {
        Some(2)
    } else if starts_a_word(place) || starts_a_word(more) {
        Some(3)
    } else if place.contains(word) || more.contains(word) {
        Some(4)
    } else if in_order(word, name) {
        Some(5)
    } else if in_order(word, place) {
        Some(6)
    } else {
        None
    }
}

/// Whether the letters of `word` come in `text` in their order.
fn in_order(word: &str, text: &str) -> bool {
    let mut letters = text.chars();
    word.chars().all(|wanted| letters.any(|c| c == wanted))
}

/// Retain grapheme boundaries when matching normalized Unicode.
pub(super) fn search_line(
    text: &str,
    term: &str,
    mut add: impl FnMut(std::ops::Range<usize>) -> bool,
) {
    if term.is_empty() {
        return;
    }
    let normalized = fold(text);
    if !normalized.contains(term) {
        return;
    }
    if text.is_ascii() {
        for (at, part) in normalized.match_indices(term) {
            if !add(at..at + part.len()) {
                break;
            }
        }
        return;
    }
    // A match in folded text must address the *original* character, even
    // when lowercasing expands it or a combining accent is stripped.
    let mut offsets = Vec::new();
    let mut start = 0;
    for cluster in vt::graphemes(text) {
        offsets.extend(std::iter::repeat_n(
            start..start + cluster.len(),
            fold(cluster).len(),
        ));
        start += cluster.len();
    }
    for (i, part) in normalized.match_indices(term) {
        if let (Some(a), Some(b)) = (offsets.get(i), offsets.get(i + part.len() - 1))
            && !add(a.start..b.end)
        {
            break;
        }
    }
}
