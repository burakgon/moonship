//! The files an answer names in plain words are links (0.48), like those it
//! names as code, where they are there: the chat's program looks, on the
//! computer it runs on. It is asked once for each answer that comes near the
//! view, and again once its turn is over: a file may be made meanwhile.

use super::feed::Body;
use super::markdown::{Block, CODE, Span};
use super::model::Item;
use super::text::Laid;
use super::view::{Talk, linked};
use crate::chat::js::J;
use crate::chat::paths::{ANSWERS, begins_at, ends_at};
use std::collections::HashMap;
use std::fmt::Write;

/// The member of an answer that this window keeps them in.
const NAMED: &str = "named";

#[derive(Debug, Default)]
pub struct Paths {
    /// The answers that were asked for, each by its change, and whether its
    /// turn was over then.
    asked: HashMap<String, (u64, bool)>,
}

impl Talk {
    /// Whether the turn of an answer is over.
    fn told_out(&self, item: &Item) -> bool {
        item.turn.is_none() || self.conv.running().is_none_or(|turn| item.turn.as_ref() != Some(&turn.id))
    }

    /// Asks which files the answers near the view name, a screen either way;
    /// one question at a time.
    pub(super) fn ask_paths(&mut self, room: f64) {
        if !self.conv.ready || !self.conv.hello.flag("paths") || self.asked.iter().any(|(_, request)| request.str("do") == Some("paths")) {
            return;
        }
        let (from, to) = (self.top - room, self.top + 2. * room);
        let Some((_, built)) = &self.built else { return };
        let near = built.rows.iter().filter(|row| matches!(row.body, Body::Text { .. }) && row.y + row.height >= from && row.y <= to);
        let mut of = Vec::new();
        for item in near.filter_map(|row| self.conv.get(&row.id)).filter(|item| item.kind == "text" && !item.open()) {
            let now = (item.rev, self.told_out(item));
            if of.len() == ANSWERS || self.paths.asked.get(&item.id) == Some(&now) {
                continue;
            }
            self.paths.asked.insert(item.id.clone(), now);
            if item.str("text").contains('/') {
                of.push(J::from(item.id.as_str()));
            }
        }
        if !of.is_empty() {
            self.ask(J::obj().with("do", "paths").with("of", J::Arr(of)));
        }
    }

    /// The program's answer: those a press opens from here become links.
    /// What came near the view meanwhile is asked for as it is drawn next.
    pub(super) fn paths_told(&mut self, answer: &J) {
        let place = self.place();
        for (id, files) in answer.get("paths").map(J::members).unwrap_or_default() {
            let files = files.as_arr().iter().filter(|file| file.str("path").is_some_and(|path| place.opens(path))).cloned().collect();
            if let Some(rev) = self.conv.keep(id, NAMED, J::Arr(files))
                && let Some(asked) = self.paths.asked.get_mut(id)
            {
                asked.0 = rev;
            }
        }
    }
}

/// Makes links of the words in `blocks` that name the files of `item`.
pub fn link(blocks: &mut [Block], item: &Item) {
    let to = |file: &J| Some((file.str("words")?.to_owned(), format!("{}#L{}", file.str("path")?, file.num("line").unwrap_or(1.))));
    let mut files: Vec<(String, String)> = item.j.arr(NAMED).iter().filter_map(to).collect();
    if !files.is_empty() {
        files.sort_by_key(|(words, _)| std::cmp::Reverse(words.len()));
        in_blocks(blocks, &files);
    }
}

fn in_blocks(blocks: &mut [Block], files: &[(String, String)]) {
    for block in blocks {
        match block {
            Block::Paragraph(spans) | Block::Heading(_, spans) => in_spans(spans, files),
            Block::Quote(blocks) => in_blocks(blocks, files),
            Block::List { items, .. } => items.iter_mut().for_each(|item| in_blocks(&mut item.blocks, files)),
            Block::Table { head, rows, .. } => head.iter_mut().chain(rows.iter_mut().flatten()).for_each(|cell| in_spans(cell, files)),
            Block::Code { .. } | Block::Formula { .. } | Block::Rule => {}
        }
    }
}

fn in_spans(spans: &mut Vec<Span>, files: &[(String, String)]) {
    let plain = |span: &Span| span.style & CODE == 0 && span.link.is_none() && span.drawn.is_none();
    if spans.iter().any(|span| plain(span) && span.text.contains('/')) {
        *spans = std::mem::take(spans).into_iter().flat_map(|span| if plain(&span) { apart(span, files) } else { vec![span] }).collect();
    }
}

/// The span with each of the words in it that name a file as one of its own,
/// a link to that at its line.
fn apart(span: Span, files: &[(String, String)]) -> Vec<Span> {
    let text = &span.text;
    let part = |from: usize, to: usize, link: Option<String>| Span {
        text: text[from..to].to_owned(),
        style: span.style,
        link,
        src: span.src + from,
        end: if to == text.len() { span.end } else { span.src + to },
        drawn: None,
    };
    let (mut parts, mut from, mut at) = (Vec::new(), 0, 0);
    while let Some(first) = text[at..].chars().next() {
        let named = files.iter().find(|(words, _)| text[at..].starts_with(words) && begins_at(text, at) && ends_at(text, at + words.len()));
        let Some((words, to)) = named else {
            at += first.len_utf8();
            continue;
        };
        if from < at {
            parts.push(part(from, at, None));
        }
        from = at + words.len();
        parts.push(part(at, from, Some(to.clone())));
        at = from;
    }
    if from < text.len() {
        parts.push(part(from, text.len(), None));
    }
    parts
}

/// The links to files in a row's words, for the control channel's `describe`.
pub fn describe(laid: &Laid, id: &str, x: i32, y: i32, scale: f64, out: &mut String) {
    let px = |v: f64| (v * scale).round() as i32;
    for line in &laid.lines {
        for run in &line.runs {
            if let Some((path, at)) = run.link.as_deref().and_then(linked) {
                let _ = writeln!(out, "talk-file {id} {} {} {} {} {path} {at}", x + px(line.x + run.x), y + px(line.y), px(run.width), px(line.height));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::talk::markdown;

    /// The links `text` shows, once the program said that `words` name files.
    fn links(text: &str, words: &[&str]) -> Vec<String> {
        let named: Vec<J> = words.iter().map(|words| J::obj().with("words", *words).with("path", format!("/w/{}", words.split(':').next().unwrap())).with("line", 7u64)).collect();
        let item = Item::of(J::obj().with("id", "i1").with("kind", "text").with("text", text).with(NAMED, J::Arr(named)), 1).unwrap();
        let mut blocks = markdown::parse(text, false);
        link(&mut blocks, &item);
        fn all(blocks: &[Block], out: &mut Vec<Span>) {
            for block in blocks {
                match block {
                    Block::Paragraph(spans) | Block::Heading(_, spans) => out.extend(spans.iter().cloned()),
                    Block::List { items, .. } => items.iter().for_each(|item| all(&item.blocks, out)),
                    Block::Table { rows, .. } => out.extend(rows.iter().flatten().flatten().cloned()),
                    _ => {}
                }
            }
        }
        let mut spans = Vec::new();
        all(&blocks, &mut spans);
        for span in &spans {
            assert!(text[span.src..].starts_with(&span.text), "{span:?}");
        }
        spans.iter().filter_map(|span| Some(format!("{} > {}", span.text, span.link.as_ref()?))).collect()
    }

    #[test]
    fn plain_words_that_name_a_file_are_a_link_and_code_and_parts_of_words_stay() {
        assert_eq!(links("Look at src/a.rs, src/a.rs:7 and **src/a.rs**.", &["src/a.rs", "src/a.rs:7"]), ["src/a.rs > /w/src/a.rs#L7", "src/a.rs:7 > /w/src/a.rs#L7", "src/a.rs > /w/src/a.rs#L7"]);
        assert_eq!(links("- `src/a.rs` and [src/a.rs](b.rs)\n- x/src/a.rs or src/a.rs2", &["src/a.rs"]), ["src/a.rs > b.rs"]);
        assert_eq!(links("| File |\n|---|\n| src/a.rs |", &["src/a.rs"]), ["src/a.rs > /w/src/a.rs#L7"]);
        assert!(links("Look at src/a.rs", &[]).is_empty());
        let to = "/w/my notes/a.md#L7";
        assert_eq!(linked(to), Some(("/w/my notes/a.md".into(), 7)));
    }
}
