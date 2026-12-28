//! A name after an "@" that goes on past a blank, as those of conversations
//! and of some files do. The list stays open while one is there that goes on
//! so, and what is only a sentence closes it.
//!
//! When it goes on and when it ends are as in T3 Code's
//! `composerEditor/triggerContinuation.ts`, with cases of its test (MIT, see
//! LICENSE-T3CODE).

/// What is looked for: where its "@" is, and the words as they stood when
/// it was looked for last, with where the caret was, which is its end.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Search {
    pub at: usize,
    end: usize,
    text: String,
}

impl Search {
    pub fn new(at: usize, end: usize, text: &str) -> Search {
        Search { at, end, text: text.to_owned() }
    }

    /// What was written after the "@" by now, in `text` with the caret at
    /// `cursor`; none where it is no longer that name which is written: the
    /// caret went elsewhere, or the words are prose.
    pub fn goes_on(&self, text: &str, cursor: usize) -> Option<String> {
        let same = text == self.text;
        if same && cursor != self.end || cursor <= self.at || text.get(..=self.at) != self.text.get(..=self.at) {
            return None;
        }
        let typed = text.get(self.at + 1..cursor)?;
        let prose = typed.starts_with(char::is_whitespace) || typed.contains(['\n', '\r', '\t', '@']);
        // The bracket it began in is closed.
        let closed = text[..self.at].ends_with('(') && typed.matches(')').count() > typed.matches('(').count();
        (!prose && !closed && !of_lines(typed)).then(|| typed.to_owned())
    }
}

/// Whether a name ends in lines of its file, as `feed.rs:12` and
/// `feed.rs:12-30` do: it is whole then, and what follows is no part of it.
fn of_lines(typed: &str) -> bool {
    let bare = typed.trim_end_matches(|c: char| !(c.is_alphanumeric() || c == '_' || c == '/' || c == '\\'));
    let digits = |words: &str| words.len() - words.trim_end_matches(|c: char| c.is_ascii_digit()).len();
    let of = |words: &str| {
        let head = &words[..words.len() - digits(words)];
        digits(words) > 0 && head.ends_with(':') && head.len() > 1 && !head[..head.len() - 1].ends_with(':')
    };
    let range = || {
        let head = &bare[..bare.len() - digits(bare)];
        digits(bare) > 0 && head.strip_suffix('-').is_some_and(of)
    };
    of(bare) || range()
}

/// What of a name has its last blank behind it: of these words one must have
/// all for the search to go on.
pub fn finished(typed: &str) -> &str {
    let end = typed.char_indices().rev().find(|(_, c)| c.is_whitespace()).map_or(0, |(at, c)| at + c.len_utf8());
    &typed[..end]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What is looked for as each of `texts` is written after the one before.
    fn written(texts: &[&str]) -> Vec<Option<String>> {
        let mut search = Search::new(texts[0].find('@').unwrap(), texts[0].len(), texts[0]);
        let mut all = Vec::new();
        for text in &texts[1..] {
            let typed = search.goes_on(text, text.len());
            if typed.is_some() {
                search = Search::new(search.at, text.len(), text);
            }
            all.push(typed);
        }
        all
    }

    #[test]
    fn a_name_goes_on_past_its_blanks_as_it_is_written_and_taken_back() {
        let some = |words: &str| Some(words.to_owned());
        assert_eq!(written(&["See @Foreign", "See @Foreign ", "See @Foreign Sub", "See @Foreign ", "See @Foreign"]), [some("Foreign "), some("Foreign Sub"), some("Foreign "), some("Foreign")]);
    }

    /// Each of these ends it: a new line, an address, the lines of a file, the
    /// bracket it began in, and a blank right after the "@".
    #[test]
    fn what_is_no_name_any_more_ends_it() {
        for (before, after) in [("@Foreign", "@Foreign\n"), ("@alice and bob", "@alice and bob@example.com"), ("@My File", "@My File.ts:12"), ("@My File", "@My File.ts:12-30"), ("(@My File", "(@My File)"), ("@", "@ "), ("@a", "@a\tb")] {
            let search = Search::new(before.find('@').unwrap(), before.len(), before);
            assert_eq!(search.goes_on(after, after.len()), None, "{after:?}");
        }
        for (before, after) in [("(@app/(home) and", "(@app/(home) and more"), ("@at 12", "@at 12:"), ("@std::12", "@std::12 a")] {
            let search = Search::new(before.find('@').unwrap(), before.len(), before);
            assert!(search.goes_on(after, after.len()).is_some(), "{after:?}");
        }
    }

    /// An "@" that was left is not opened again by what is written behind it.
    #[test]
    fn it_ends_as_the_caret_goes_away() {
        let text = "Check @Foreign and more";
        let search = Search::new(6, 14, text);
        assert_eq!(search.goes_on(text, 14).as_deref(), Some("Foreign"));
        assert_eq!(search.goes_on(text, text.len()), None);
        assert_eq!(search.goes_on("Look @Foreign and more", 13), None);
        assert_eq!(finished("foreign sub"), "foreign ");
        assert_eq!(finished("foreign"), "");
        assert_eq!(finished("a\u{a0}b"), "a\u{a0}");
    }
}
