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

/// Whether the letters of `word` come in `text` in their order, each after
/// the first right after the one before it or at the start of a word: "gst"
/// is "git status", but "ren" is not "work in a terminal", where they only
/// stand somewhere.
fn in_order(word: &str, text: &str) -> bool {
    let text: Vec<char> = text.chars().collect();
    let begins = |at: usize| text[at].is_alphanumeric() && (at == 0 || !text[at - 1].is_alphanumeric());
    let mut letters = word.chars();
    let Some(first) = letters.next() else { return true };
    // Where the letters so far can end: an earlier choice may be the one
    // that goes on, so every place is kept.
    let mut ends: Vec<bool> = text.iter().map(|&c| c == first).collect();
    for wanted in letters {
        let mut before = false;
        let mut next = vec![false; text.len()];
        for at in 0..text.len() {
            next[at] = text[at] == wanted && ((at > 0 && ends[at - 1]) || (before && begins(at)));
            before |= ends[at];
        }
        ends = next;
    }
    ends.contains(&true)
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

#[cfg(test)]
mod tests {
    use super::*;

    fn found(word: &str, name: &str) -> Option<usize> {
        score(&fold(word), &fold(name), "", "")
    }

    #[test]
    fn letters_in_their_order_count_only_where_they_follow_or_begin_a_word() {
        assert_eq!(found("nw", "New workspace"), Some(5));
        assert_eq!(found("cc", "Claude Code"), Some(5));
        assert_eq!(found("gst", "git status"), Some(5));
        // An earlier place of a letter can be the one that goes on.
        assert_eq!(found("gst", "gs git status"), Some(5));
        // Letters that only stand somewhere in it in their order.
        assert_eq!(found("ren", "Claude Code · Work in a Terminal"), None);
        assert_eq!(found("ren", "Work in a Terminal"), None);
        assert_eq!(found("wrk", "New workspace"), None);
        // Where it belongs, by the same rule.
        assert_eq!(score("ob", "x", "orbit board", ""), Some(6));
        assert_eq!(score("ob", "x", "orange tablet", ""), None);
    }

    #[test]
    fn letters_of_other_scripts_are_letters_too() {
        assert_eq!(found("yça", "Yeni Çalışma Alanı"), Some(5));
        assert_eq!(found("yçl", "Yeni Çalışma Alanı"), None);
        assert_eq!(found("нрп", "Новое рабочее пространство"), Some(5));
        assert_eq!(found("нвр", "Новое рабочее пространство"), None);
        assert_eq!(found("νχε", "Νέος χώρος εργασίας"), Some(5));
        // Where words have no space between them, a letter follows.
        assert_eq!(found("作業", "新しい作業スペース"), Some(2));
        assert_eq!(found("新作", "新しい作業スペース"), None);
    }

    #[test]
    fn a_row_found_by_an_earlier_rank_keeps_it() {
        assert_eq!(found("ren", "Rename Tab"), Some(0));
        assert_eq!(found("tab", "Rename Tab"), Some(1));
        assert_eq!(found("nam", "Rename Tab"), Some(2));
        assert_eq!(score("orb", "skip idle frames", "orbit", ""), Some(3));
        assert_eq!(score("ren", "settings", "moonship", "preferences"), Some(4));
        assert_eq!(score("rbit", "skip idle frames", "orbit", ""), Some(4));
        assert_eq!(found("sif", "Skip idle frames"), Some(5));
    }
}
