//! What is asked stands first and strong. An agent often says in one breath
//! what it asks and why: "Which store should I use? SQLite is there already,
//! but …". The question alone is the title then, and what explains it stands
//! under it as any words. Only where that is sure: whatever else is said
//! stands as it was written.

/// The most letters of a question that is a title by itself.
const MOST: usize = 160;

/// What `asked` begins by asking, and what it says after that; none where it
/// does not begin so, or where the marks in it would be torn apart.
pub(super) fn split(asked: &str) -> Option<(&str, &str)> {
    let asked = asked.trim();
    let line = asked.lines().next()?;
    let end = line.char_indices().filter(|(_, c)| matches!(c, '?' | '？')).map(|(at, c)| (at + c.len_utf8(), c)).find(|&(end, c)| ends_a_word(&line[end..], c == '？'))?.0;
    let (lead, rest) = (&asked[..end], asked[end..].trim_start());
    let whole = lead.chars().count() <= MOST && !rest.is_empty() && !marked(lead) && !address(lead);
    (whole && !only_asks(rest) && !underlines(rest)).then_some((lead, rest))
}

/// Whether the sign before `after` ends what is asked: a blank is after it,
/// or the line ends. A wide one, as Chinese and Japanese write it, has none.
fn ends_a_word(after: &str, wide: bool) -> bool {
    match after.chars().next() {
        None => true,
        Some(next) => next.is_whitespace() || wide && !matches!(next, '?' | '？' | '!' | '！' | '」' | '』' | '）' | ')' | '”' | '"'),
    }
}

/// Whether there are marks in the question that may go on after it, or it
/// begins as a heading or a line of a list does.
fn marked(lead: &str) -> bool {
    let (open, shut) = (lead.matches(['(', '（']).count(), lead.matches([')', '）']).count());
    let digits = lead.trim_start_matches(|c: char| c.is_ascii_digit());
    let listed = lead.starts_with(['-', '+', '•']) || digits.len() < lead.len() && digits.starts_with(['.', ')']);
    lead.contains(['`', '$', '[', ']', '*', '_', '<', '>', '|', '~']) || lead.starts_with('#') || listed || open > shut
}

/// Whether its last word is an address, whose own sign this is.
fn address(lead: &str) -> bool {
    lead.split_whitespace().next_back().is_some_and(|word| word.contains("://") || word.starts_with("www."))
}

/// Whether what comes after is one more question and nothing else: the two
/// are asked together.
fn only_asks(rest: &str) -> bool {
    let asks = rest.trim_end().ends_with(['?', '？']);
    let inside = rest.trim_end().trim_end_matches(['?', '？']);
    asks && !inside.contains(['\n', '？', '。']) && !["? ", "! ", ". ", ": "].iter().any(|end| inside.contains(end))
}

/// Whether the line after it makes a heading of it.
fn underlines(rest: &str) -> bool {
    let line = rest.lines().next().unwrap_or_default().trim();
    !line.is_empty() && (line.chars().all(|c| c == '=') || line.chars().all(|c| c == '-'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_question_stands_apart_from_what_explains_it() {
        for (asked, lead, rest) in [
            ("Which store should I use? SQLite is there already, but one file is slow over a network.", "Which store should I use?", "SQLite is there already, but one file is slow over a network."),
            ("Which store?\nSQLite is there already.", "Which store?", "SQLite is there already."),
            ("Hangi renk? Mavi, öteki sayfalarda da var.", "Hangi renk?", "Mavi, öteki sayfalarda da var."),
            ("どちらにしますか？赤は目立ちます。", "どちらにしますか？", "赤は目立ちます。"),
            ("Is a?b the right name? It is short.", "Is a?b the right name?", "It is short."),
            ("Keep it (as it is)? Nothing else uses it.", "Keep it (as it is)?", "Nothing else uses it."),
            ("Keep it? Or not? It is used once.", "Keep it?", "Or not? It is used once."),
        ] {
            assert_eq!(split(asked), Some((lead, rest)), "{asked}");
        }
    }

    #[test]
    fn what_is_not_surely_a_question_and_its_reason_stands_as_it_was_written() {
        let long = format!("{}? Because.", "a ".repeat(90));
        for asked in [
            "Which store should I use?",
            "SQLite is there already. Which store should I use?",
            "Keep `a ? b` in it? It is short.",
            "Keep **this? Or** that? It is short.",
            "Keep it (as before? or not) at all",
            "What is at https://example.com/a? Nothing I know.",
            "Which one? Or both?",
            "Which one?\n---\nMore.",
            "- Which one? The first.",
            "1. Which one? The first.",
            "# Which one? The first.",
            "",
            &long,
        ] {
            assert_eq!(split(asked), None, "{asked}");
        }
    }
}
