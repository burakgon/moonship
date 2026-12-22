//! Find in a chat (⌘F): the words looked for in the whole conversation,
//! folded turns and closed thoughts too, as they read and not as they were
//! written. The match shown is opened where it folds and brought into view.

use super::markdown::{self, Block};
use super::model::{Conversation, Item};
use super::text::Laid;
use crate::letters;
use std::collections::HashMap;
use std::ops::Range;

#[derive(Debug, Default)]
pub struct Find {
    /// What the bar says, and that as it is looked for: nothing for blanks.
    typed: String,
    pub query: String,
    /// What each item says, by its id.
    texts: HashMap<String, Text>,
    /// Every match, in the order of the conversation: an item, and which of
    /// its matches.
    pub hits: Vec<(String, usize)>,
    /// The one shown.
    pub at: Option<usize>,
    version: u64,
}

/// An item's words, the change they are of, and how many matches they have:
/// none where they were not looked through for what is looked for now.
#[derive(Debug)]
struct Text {
    rev: u64,
    words: String,
    hits: Option<usize>,
}

impl Find {
    /// Looks for `typed` again where it or the conversation changed; the
    /// match shown stays where it still is, else the last is shown.
    /// Whether what is looked for changed.
    pub fn look(&mut self, conv: &Conversation, typed: &str) -> bool {
        let query = if typed.trim().is_empty() { String::new() } else { letters::typed(typed) };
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
        if new {
            self.texts.values_mut().for_each(|text| text.hits = None);
        }
        for item in &conv.items {
            let read = || Text { rev: item.rev, words: words(item), hits: None };
            let text = self.texts.entry(item.id.clone()).or_insert_with(read);
            if text.rev != item.rev {
                *text = read();
            }
            let n = *text.hits.get_or_insert_with(|| places(&text.words, &self.query).len());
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

/// Where what is looked for is, as `letters::meant` tells it.
fn places(text: &str, query: &str) -> Vec<(usize, usize)> {
    letters::places(text, query, letters::meant, |_, _| true)
}

/// Where `query` is in text laid out in lines, a match after another as they
/// are counted: each line it is on, and its characters there. One where a
/// line was full is on two or more.
pub fn on_lines(laid: &Laid, query: &str) -> Vec<Vec<(usize, Range<usize>)>> {
    // The text as it was before it was broken, and each line's part of it.
    let (mut text, mut lines) = (String::new(), Vec::with_capacity(laid.lines.len()));
    for line in &laid.lines {
        match line.goes_on {
            Some(blanks) => text.extend(std::iter::repeat_n(' ', blanks)),
            None => text.push('\n'),
        }
        let start = text.len();
        text.extend(line.runs.iter().map(|run| run.text.as_str()));
        lines.push(start..text.len());
    }
    let parts = |(from, to): (usize, usize)| {
        let first = lines.partition_point(|line| line.end <= from);
        let on = lines.iter().enumerate().skip(first).take_while(|(_, line)| line.start < to);
        let chars = |line: &Range<usize>, at: usize| text[line.start..at.clamp(line.start, line.end)].chars().count();
        on.map(|(n, line)| (n, chars(line, from)..chars(line, to))).filter(|(_, part)| !part.is_empty()).collect()
    };
    places(&text, query).into_iter().map(parts).collect()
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
    fn a_word_is_found_as_it_was_typed_in_any_case_and_its_place_is_counted_in_characters() {
        let laid = super::super::text::markdown("Şu Işık, bu isik ve IŞIK, this is iş", false, 700., super::super::text::Ink::Label);
        let on = |query: &str| on_lines(&laid, query).into_iter().flatten().collect::<Vec<_>>();
        assert_eq!(on("isik"), [(0, 3..7), (0, 12..16), (0, 20..24)]);
        assert_eq!(on("ışık"), [(0, 3..7), (0, 20..24)]);
        // An I is the great i too; "this" and "is" have no ş.
        assert_eq!(on("iş"), [(0, 3..5), (0, 20..22), (0, 34..36)]);
        assert!(on("").is_empty());
        let mut find = Find::default();
        let c = conversation(&[r#"{"set":[{"id":"i1","kind":"user","text":"Şu Işık, bu isik ve IŞIK, this is iş"}]}"#]);
        for (typed, n) in [("isik", 3), ("IŞIK", 2), ("ışık", 2), ("iş", 3), ("İŞ", 3), ("is", 6)] {
            find.look(&c, typed);
            assert_eq!(find.hits.len(), n, "{typed}");
        }
    }

    /// Every match that is counted is on the lines, however narrow they are:
    /// also one that a full line broke at a space, or within a long word.
    #[test]
    fn what_is_counted_is_on_the_lines_where_they_break_it_too() {
        let said = "Idle frames cost nothing, and idle  frames are skipped.\n\nA_very_long_name_with_idle_frames_in_it\n\n```\nlet idle frames = idle_frames(1);\n```\n\n| idle frames | cost |\n|---|---|\n| idle frames | idle |";
        let item = J::obj().with("set", J::Arr(vec![J::obj().with("id", "i1").with("kind", "text").with("text", said)]));
        let mut c = conversation(&[]);
        c.apply(&item);
        for query in ["idle frames", "idle", "frames cost", "very_long_name_with", "let idle", "idle frames ="] {
            let mut find = Find::default();
            find.look(&c, query);
            assert!(!find.hits.is_empty(), "{query}");
            for room in [60., 90., 140., 200., 320., 720.] {
                let laid = super::super::text::markdown(said, false, room, super::super::text::Ink::Label);
                let found = on_lines(&laid, query);
                assert_eq!(found.len(), find.hits.len(), "{query} in {room}");
                for lines in found {
                    let read = |(n, part): &(usize, Range<usize>)| laid.lines[*n].runs.iter().flat_map(|run| run.text.chars()).skip(part.start).take(part.len()).collect::<String>();
                    let read: Vec<String> = lines.iter().map(read).collect();
                    assert_eq!(letters::typed(&read.concat()).replace(' ', ""), query.replace(' ', ""), "{query} in {room}: {read:?}");
                }
            }
        }
        // Lines that were written apart are never one.
        let laid = super::super::text::markdown("idle\n\nframes", false, 300., super::super::text::Ink::Label);
        assert!(on_lines(&laid, "idle frames").is_empty() && on_lines(&laid, "idleframes").is_empty());
    }
}
