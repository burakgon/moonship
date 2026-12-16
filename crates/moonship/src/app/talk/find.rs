//! Find in a chat (⌘F): the words looked for in the whole conversation,
//! folded turns and closed thoughts too, as they read and not as they were
//! written. The match shown is opened where it folds and brought into view.

use super::markdown::{self, Block};
use super::model::{Conversation, Item};
use std::collections::HashMap;

/// A character as find compares it: its case left aside, one character
/// for one, so that places in the folded text are places in the text.
pub fn fold(c: char) -> char {
    c.to_lowercase().next().unwrap_or(c)
}

pub fn folded(text: &str) -> String {
    text.chars().map(fold).collect()
}

#[derive(Debug, Default)]
pub struct Find {
    /// What the bar says, and that folded.
    typed: String,
    pub query: String,
    /// Each item's words, folded, by its id, with the change they are of.
    texts: HashMap<String, (u64, String)>,
    /// Every match, in the order of the conversation: an item, and which of
    /// its matches.
    pub hits: Vec<(String, usize)>,
    /// The one shown.
    pub at: Option<usize>,
    version: u64,
}

impl Find {
    /// Looks for `typed` again where it or the conversation changed; the
    /// match shown stays where it still is, else the last is shown.
    /// Whether what is looked for changed.
    pub fn look(&mut self, conv: &Conversation, typed: &str) -> bool {
        let query = if typed.trim().is_empty() { String::new() } else { folded(typed) };
        let new = query != self.query;
        if !new && conv.version() == self.version && typed == self.typed {
            return false;
        }
        let kept = if new { None } else { self.at.and_then(|k| self.hits.get(k).cloned()) };
        (self.typed, self.query, self.version) = (typed.to_owned(), query, conv.version());
        self.hits.clear();
        if self.query.is_empty() {
            self.at = None;
            return new;
        }
        for item in &conv.items {
            let entry = self.texts.entry(item.id.clone()).or_insert((u64::MAX, String::new()));
            if entry.0 != item.rev {
                *entry = (item.rev, folded(&words(item)));
            }
            let n = entry.1.matches(self.query.as_str()).count();
            self.hits.extend((0..n).map(|k| (item.id.clone(), k)));
        }
        self.at = kept.and_then(|hit| self.hits.iter().position(|h| *h == hit)).or_else(|| self.hits.len().checked_sub(1));
        new
    }

    /// Moves to the match before the one shown, or after it, round at the
    /// ends.
    pub fn step(&mut self, older: bool) {
        let n = self.hits.len();
        if n == 0 {
            return;
        }
        self.at = Some(match self.at {
            Some(k) if older => (k + n - 1) % n,
            Some(k) => (k + 1) % n,
            None => n - 1,
        });
    }

    /// The match shown: its item and which of the item's matches.
    pub fn current(&self) -> Option<&(String, usize)> {
        self.hits.get(self.at?)
    }

    /// Looks again for what the bar said, where the conversation changed.
    pub fn refresh(&mut self, conv: &Conversation) {
        let typed = std::mem::take(&mut self.typed);
        self.look(conv, &typed);
    }

    /// Which match is shown of how many, from 1 the newest as a Terminal's
    /// find bar counts, and whether none was found.
    pub fn count(&self) -> (Option<(u32, u32)>, bool) {
        let n = self.hits.len();
        let count = self.at.map(|k| ((n - k) as u32, n as u32));
        (count, !self.query.is_empty() && self.hits.is_empty())
    }
}

/// An item's words as the chat shows them, opened.
fn words(item: &Item) -> String {
    match item.kind.as_str() {
        "user" | "thought" => item.str("text").to_owned(),
        "text" => {
            let mut out = String::new();
            shown(&markdown::parse(item.str("text"), item.open()), &mut out);
            out
        }
        "step" => format!("{} {}", item.str("title"), item.str("what")),
        "note" => format!("{}\n{}", item.str("text"), item.str("more")),
        "plan" => item.j.arr("steps").iter().filter_map(|s| s.str("text")).collect::<Vec<_>>().join("\n"),
        "ask" => {
            let mut out = format!("{}\n{}", item.str("title"), item.str("code"));
            for q in item.j.arr("questions") {
                out += "\n";
                out += q.str("title").unwrap_or_default();
            }
            out
        }
        _ => String::new(),
    }
}

/// The words of Markdown blocks, a line for each.
fn shown(blocks: &[Block], out: &mut String) {
    let spans = |spans: &[markdown::Span], out: &mut String| {
        for span in spans {
            out.push_str(&span.text);
        }
        out.push('\n');
    };
    for block in blocks {
        match block {
            Block::Paragraph(s) | Block::Heading(_, s) => spans(s, out),
            Block::Code { text, .. } => {
                out.push_str(text);
                out.push('\n');
            }
            Block::Quote(inner) => shown(inner, out),
            Block::List { items, .. } => items.iter().for_each(|item| shown(&item.blocks, out)),
            Block::Rule => {}
            Block::Table { head, rows, .. } => {
                for row in std::iter::once(head).chain(rows) {
                    for cell in row {
                        spans(cell, out);
                    }
                }
            }
        }
    }
}

/// Where `query`, folded, is in `line`: the first and last character of
/// each match, by count.
pub fn places(line: &str, query: &str) -> Vec<(usize, usize)> {
    let q: Vec<char> = query.chars().collect();
    let l: Vec<char> = line.chars().map(fold).collect();
    let mut out = vec![];
    if q.is_empty() {
        return out;
    }
    let mut k = 0;
    while k + q.len() <= l.len() {
        if l[k..k + q.len()] == q[..] {
            out.push((k, k + q.len()));
            k += q.len();
        } else {
            k += 1;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chat::js::J;

    fn conversation(lines: &[&str]) -> Conversation {
        let mut c = Conversation::default();
        c.apply(&J::parse(r#"{"hello":1,"epoch":"e","name":"Claude Code"}"#).unwrap());
        for line in lines {
            c.apply(&J::parse(line).unwrap());
        }
        c
    }

    #[test]
    fn find_reads_the_words_as_shown_in_every_item_and_goes_round() {
        let mut c = conversation(&[
            r#"{"set":[{"id":"i1","kind":"user","text":"Skip İdle frames"},{"id":"i2","kind":"turn","end":"done","ms":1000},{"id":"i3","kind":"thought","turn":"i2","text":"idle frames cost"},{"id":"i4","kind":"text","turn":"i2","text":"Idle **frames** cost *nothing*; idle\n\n| a | b |\n|---|---|\n| idle | x |"}]}"#,
        ]);
        let mut find = Find::default();
        assert!(find.look(&c, "IDLE"));
        // The bold and the table are read as shown; "İ" is "i" here.
        assert_eq!(find.hits.len(), 5, "{:?}", find.hits);
        assert_eq!(find.current(), Some(&("i4".to_owned(), 2)));
        assert!(find.look(&c, "idle frames cost"));
        assert_eq!(find.hits, [("i3".to_owned(), 0), ("i4".to_owned(), 0)]);
        assert_eq!(find.count(), (Some((1, 2)), false));
        find.step(false);
        assert_eq!(find.count(), (Some((2, 2)), false));
        find.step(true);
        find.step(true);
        assert_eq!(find.current(), Some(&("i3".to_owned(), 0)));
        // What streams in is found, and the match shown stays.
        c.apply(&J::parse(r#"{"set":[{"id":"i5","kind":"user","text":"idle frames cost more?"}]}"#).unwrap());
        let shown = find.current().cloned();
        assert!(!find.look(&c, "idle frames cost"));
        assert_eq!((find.hits.len(), find.current().cloned()), (3, shown));
        assert!(find.look(&c, "nowhere"));
        assert_eq!(find.count(), (None, true));
        assert!(find.look(&c, "  "));
        assert_eq!(find.count(), (None, false));
    }

    #[test]
    fn places_in_a_line_are_counted_in_characters() {
        assert_eq!(places("Şu İdle, şu idle", "idle"), [(3, 7), (12, 16)]);
        assert_eq!(places("aaaa", "aa"), [(0, 2), (2, 4)]);
        assert!(places("abc", "").is_empty());
    }
}
