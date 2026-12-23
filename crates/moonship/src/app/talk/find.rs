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
    /// The one shown is another than was, not brought into view yet.
    pub comes: bool,
    /// The letters before the match Search found, on its line, and those
    /// from it on: until that is shown, or another was gone to.
    sought: Option<(String, String)>,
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
    /// What it looks for next was found by Search, with `before` before it
    /// on its line and `on` from it on: that match is the one shown.
    pub fn begin(&mut self, before: &str, on: &str) {
        *self = Find { sought: Some((alone(before), alone(on))).filter(|(_, on)| !on.is_empty()), ..Find::default() };
    }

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
        let had = self.at.take().filter(|_| !new);
        self.at = kept.and_then(|hit| self.hits.iter().position(|h| *h == hit)).or_else(|| self.hits.len().checked_sub(1));
        self.comes |= had.is_none() && self.at.is_some();
        if let Some(at) = self.there() {
            self.sought = None;
            (self.at, self.comes) = (Some(at), true);
        }
        new
    }

    /// The match Search found: the last with those letters about it.
    fn there(&self) -> Option<usize> {
        let (before, on) = self.sought.as_ref()?;
        self.hits.iter().enumerate().rev().find_map(|(at, (id, n))| {
            let words = &self.texts.get(id)?.words;
            let (from, _) = *places(words, &self.query).get(*n)?;
            let line = words[..from].rfind('\n').map_or(0, |end| end + 1)..words[from..].find('\n').map_or(words.len(), |end| from + end);
            // A list is shown without the figures it was written with.
            let shown = alone(&words[line.start..from]);
            ((shown.ends_with(before) || before.ends_with(&shown)) && alone(&words[from..line.end]).starts_with(on)).then_some(at)
        })
    }

    /// Whether older messages may have what is looked for: none held has, or
    /// not the match Search found.
    pub fn seeks(&self) -> bool {
        !self.query.is_empty() && (self.hits.is_empty() || self.sought.is_some())
    }

    /// Moves to the match before the one shown, or after it, round at the
    /// ends.
    pub fn step(&mut self, older: bool) {
        let n = self.hits.len();
        if n == 0 {
            return;
        }
        self.sought = None;
        self.comes = true;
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

/// The letters and figures of a line alone, as a chat shows it and as it was
/// written.
fn alone(line: &str) -> String {
    letters::folded(line).chars().filter(|c| c.is_alphanumeric()).collect()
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
            Block::Formula { written, .. } => spans(written, out),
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

    /// What is counted is there where it is drawn too, as the whole of it.
    #[test]
    fn what_is_counted_is_there_where_it_is_drawn_too() {
        use super::super::drawing::{self, What, tests::said};
        let source = "Idle $idle$ words\n\n```mermaid\ngantt\n  idle :idle, 1d\n```\n\n$$idle$$";
        said(What::Line, "idle", Ok((30., 20.)));
        said(What::Diagram, "gantt\n  idle :idle, 1d", Ok((300., 120.)));
        said(What::Block, "idle", Ok((30., 20.)));
        let (mut c, mut find) = (conversation(&[]), Find::default());
        c.apply(&J::obj().with("set", J::Arr(vec![J::obj().with("id", "i1").with("kind", "text").with("text", source)])));
        find.look(&c, "idle");
        let drawn = drawing::markdown(source, false, 600., super::super::text::Ink::Label, &Default::default());
        let bare = super::super::text::markdown(source, false, 600., super::super::text::Ink::Label);
        assert_eq!((find.hits.len(), on_lines(&drawn, "idle").len(), on_lines(&bare, "idle").len()), (5, 5, 5));
        assert!(on_lines(&drawn, "idle").iter().all(|on| !on.is_empty()));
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

    /// Pressed in Search, a message is shown at the words found in it, by
    /// what stands about them, and older ones are asked for until it is
    /// there.
    #[test]
    fn a_find_that_begins_at_a_message_shows_that_one_as_soon_as_it_is_there() {
        let said = |id: &str, text: &str| format!(r#"{{"set":[{{"id":"{id}","kind":"text","text":{}}}]}}"#, crate::json::quoted(text));
        let mut c = conversation(&[&said("i4", "Jitter comes last"), &said("i5", "nothing of it")]);
        let mut find = Find::default();
        find.begin("use the **full** ", "jitter, so that ");
        assert!(find.look(&c, "jitter"));
        // Not there yet: the last there is, and older ones are looked for.
        assert_eq!((find.current(), find.seeks()), (Some(&("i4".to_owned(), 0)), true));
        assert!(std::mem::take(&mut find.comes));
        let older = J::parse(r#"{"items":[{"id":"i2","kind":"text","text":"Jitter first.\n\nWe use the *full* jitter, so that a hundred clients do not come at once; jitter it is."},{"id":"i3","kind":"user","text":"jitter?"}],"more":true}"#).unwrap();
        c.older(&older);
        find.refresh(&c);
        assert!(std::mem::take(&mut find.comes) && !find.seeks());
        assert_eq!(find.current(), Some(&("i2".to_owned(), 1)));
        // It stays as the conversation goes on.
        c.apply(&J::parse(&said("i6", "the full jitter, so that")).unwrap());
        find.refresh(&c);
        assert_eq!((find.current(), find.comes), (Some(&("i2".to_owned(), 1)), false));
        // In a list, which is shown without its figures.
        c.apply(&J::parse(&said("i7", "1. Wait\n2. Add jitter to it\n\nNo jitter to it")).unwrap());
        find.begin("2. Add ", "jitter to it");
        find.look(&c, "jitter");
        assert_eq!((find.current(), find.seeks()), (Some(&("i7".to_owned(), 0)), false));
        // One gone to by hand is the one shown, whatever was sought.
        find.begin("nowhere to be", "seen");
        find.look(&c, "jitter");
        find.step(true);
        assert!(!find.seeks() && find.comes);
        // Of words that none has, older ones may.
        find.look(&c, "backoff");
        assert!(find.seeks() && find.current().is_none());
        c.older(&J::parse(r#"{"items":[{"id":"i1","kind":"user","text":"Which backoff?"}],"more":false}"#).unwrap());
        find.comes = false;
        find.refresh(&c);
        assert!(!find.seeks() && find.comes && find.current() == Some(&("i1".to_owned(), 0)));
    }
}
