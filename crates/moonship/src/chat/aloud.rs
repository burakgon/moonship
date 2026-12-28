//! What is said of an answer that is read aloud, and where each word of it
//! was written (0.52): its words as they are shown, a file by its name and its
//! line, an address by what it leads to, a table row by row, and of code how
//! long it is. A voice is given the sentences of `Speech::parts`, each with its
//! language; the word it says is lit where `Speech::written` finds it, and a
//! press on a word reads on from where `Speech::said_from` finds that.
//!
//! The cases are in `tests/aloud/cases.json`, for every client that reads
//! aloud. The rules and most of the cases are those of T3 Code's
//! `readAloud.ts`, under the MIT License: see LICENSE-T3CODE.
mod languages;
mod names;
mod sentences;

use crate::app::blocks_of_answer;
use crate::app::markdown::{self, Block, CODE, FORMULA, NOTE, Span};
use languages::{Words, words_of};
pub use sentences::{ended, ends, split, word_at};
use std::collections::HashMap;
use std::ops::Range;

/// The most letters a voice is given at once.
const PART: usize = 3500;
/// A line of an answer this long was broken only because it was full.
const FULL: usize = 60;
/// The marks a voice rests at, before which no blank stands that was put in.
const RESTS: &str = ",.;:!?…";
/// How far into its tag the words of a picture are looked for.
const TAG: usize = 4096;

/// What is said of an answer.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Speech {
    /// A line for each heading, paragraph, item and row, which ends as a
    /// sentence does: a voice reads the end of a line as a blank.
    pub text: String,
    /// Where its letters were written, stretch by stretch, but those of the
    /// words that are only said, as the "line" before a number is.
    runs: Vec<Run>,
    pub blocks: Vec<Said>,
    /// The language of most of it.
    pub language: Option<&'static str>,
}

/// A heading, a paragraph, a row or a block of code: what is said of it, and
/// where it was written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Said {
    pub said: Range<usize>,
    pub written: Range<usize>,
}

/// A stretch of what is said, from `at` on.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Run {
    at: usize,
    long: usize,
    written: Range<usize>,
    /// Letter for letter as it was written; else all of it stands for all of
    /// that, as a key's name does for its sign.
    same: bool,
}

/// A sentence of what is said, for a voice of its language.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Part {
    pub said: Range<usize>,
    /// As voices are asked for it, "tr"; none where nothing tells.
    pub language: Option<&'static str>,
}

/// A letter that is said, and where it was written: nowhere, where those two
/// are the same.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Letter {
    c: char,
    from: usize,
    to: usize,
}

impl Letter {
    fn only_said(&self) -> bool {
        self.from == self.to
    }
}

/// The parts that fold in an answer which its person opened (`true`) or shut,
/// by where each was written: the others are as the answer has them.
pub type Folds = HashMap<usize, bool>;

/// What is said of `answer`, which is whole: what is folded away in it is not
/// seen, and so its title alone is said.
pub fn speech(answer: &str, folds: &Folds) -> Speech {
    let mut blocks = blocks_of_answer(answer, false);
    fold(&mut blocks, folds);
    let mut plain = String::new();
    prose_of(&blocks, &mut plain);
    let language = languages::of(&plain);
    let mut telling = Telling { answer, words: words_of(language), speech: Speech { language, ..Speech::default() } };
    telling.blocks(&blocks);
    telling.speech
}

/// Leaves what is folded away out of `blocks`.
fn fold(blocks: &mut [Block], folds: &Folds) {
    for block in blocks {
        match block {
            Block::Folded { at, blocks, open, .. } if folds.get(at).copied().unwrap_or(*open) => fold(blocks, folds),
            Block::Folded { blocks, .. } => blocks.clear(),
            Block::Quote(blocks) | Block::Callout { blocks, .. } => fold(blocks, folds),
            Block::List { items, .. } => items.iter_mut().for_each(|item| fold(&mut item.blocks, folds)),
            Block::Notes(notes) => notes.iter_mut().for_each(|note| fold(&mut note.blocks, folds)),
            Block::Paragraph(_) | Block::Heading(..) | Block::Table { .. } | Block::Code { .. } | Block::Formula { .. } | Block::Rule | Block::Page(_) | Block::Pictures(_) => {}
        }
    }
}

/// The words of an answer that tell its language: all but code.
fn prose_of(blocks: &[Block], out: &mut String) {
    for block in blocks {
        match block {
            Block::Paragraph(spans) | Block::Heading(_, spans) => prose_in(spans, out),
            Block::Table { head, rows, .. } => head.iter().chain(rows.iter().flatten()).for_each(|cell| prose_in(cell, out)),
            Block::Quote(blocks) | Block::Callout { blocks, .. } => prose_of(blocks, out),
            Block::Folded { title, blocks, .. } => {
                prose_in(title, out);
                prose_of(blocks, out);
            }
            Block::List { items, .. } => items.iter().for_each(|item| prose_of(&item.blocks, out)),
            Block::Notes(notes) => notes.iter().for_each(|note| prose_of(&note.blocks, out)),
            Block::Code { .. } | Block::Formula { .. } | Block::Rule | Block::Page(_) | Block::Pictures(_) => {}
        }
    }
}

fn prose_in(spans: &[Span], out: &mut String) {
    spans.iter().filter(|span| span.style & (CODE | FORMULA | NOTE) == 0).for_each(|span| out.push_str(&span.text));
    out.push('\n');
}

struct Telling<'a> {
    answer: &'a str,
    /// What is said in place of something shown, in the answer's language.
    words: &'static Words,
    speech: Speech,
}

impl Telling<'_> {
    fn blocks(&mut self, blocks: &[Block]) {
        for block in blocks {
            match block {
                Block::Paragraph(spans) | Block::Heading(_, spans) => self.paragraph(spans),
                // What a remark is, as `[!NOTE]` says it, is not said.
                Block::Quote(blocks) | Block::Callout { blocks, .. } => self.blocks(blocks),
                Block::Folded { title, blocks, .. } => {
                    self.paragraph(title);
                    self.blocks(blocks);
                }
                // Nor is the name of a note, here and in the words.
                Block::Notes(notes) => notes.iter().for_each(|note| self.blocks(&note.blocks)),
                Block::List { items, .. } => items.iter().for_each(|item| self.blocks(&item.blocks)),
                Block::Table { head, rows, .. } => std::iter::once(head).chain(rows).for_each(|row| self.row(row)),
                Block::Code { lang, text, lines, .. } => self.code(lang, text, lines),
                Block::Formula { text, written } => {
                    let Some((from, to)) = written.first().zip(written.last()).map(|(first, last)| (first.src, last.end)) else { continue };
                    let mut said = vec![];
                    self.formula(text, from, to, &mut said);
                    self.tell(&said, from..to);
                }
                Block::Rule | Block::Page(_) | Block::Pictures(_) => {}
            }
        }
    }

    fn paragraph(&mut self, spans: &[Span]) {
        let Some((first, last)) = spans.first().zip(spans.last()) else { return };
        let mut said = vec![];
        self.spans(spans, &mut said);
        self.unwrap(&mut said);
        self.tell(&said, first.src..last.end);
    }

    /// The cells of a row, one after the other.
    fn row(&mut self, row: &[Vec<Span>]) {
        let mut said: Vec<Letter> = vec![];
        for cell in row {
            let mut letters = vec![];
            self.spans(cell, &mut letters);
            let blank = |letter: &Letter| letter.c.is_whitespace();
            let from = letters.iter().take_while(|letter| blank(letter)).count();
            let to = letters.len() - letters[from..].iter().rev().take_while(|letter| blank(letter)).count();
            if from == to {
                continue;
            }
            if !said.is_empty() {
                add(", ", &mut said);
            }
            said.extend(&letters[from..to]);
        }
        let mut written = row.iter().flatten();
        if let Some(first) = written.next() {
            // The signs that close its last words are written of it, too.
            let end = written.last().unwrap_or(first).end;
            let closes = self.answer[end..].bytes().take_while(|b| matches!(b, b'`' | b'*' | b'_' | b'~')).count();
            self.tell(&said, first.src..end + closes);
        }
    }

    /// Code is not read out, letter by letter: only how much there is of it.
    fn code(&mut self, lang: &str, text: &str, lines: &[usize]) {
        let count = text.lines().rev().skip_while(|line| line.trim().is_empty()).count();
        let Some((from, last)) = lines.first().zip(lines.last()).filter(|_| count > 0) else { return };
        let to = self.answer[*last..].find(['\r', '\n']).map_or(self.answer.len(), |end| last + end);
        let said = match lang {
            "mermaid" => self.words.diagram.to_owned(),
            _ if count == 1 => self.words.line_of_code.to_owned(),
            _ => self.words.code.replace("{a}", &count.to_string()),
        };
        let said: Vec<Letter> = said.chars().map(|c| Letter { c, from: *from, to }).collect();
        self.tell(&said, *from..to);
    }

    fn spans(&self, spans: &[Span], out: &mut Vec<Letter>) {
        let said: Vec<&Span> = spans.iter().filter(|span| span.style & NOTE == 0 && !self.of_a_picture(span)).collect();
        let mut rest = &said[..];
        while let Some(first) = rest.first() {
            let plain = |span: &Span| span.link.is_none() && span.style & (CODE | FORMULA) == 0;
            let long = match &first.link {
                Some(to) => rest.iter().take_while(|span| span.link.as_ref() == Some(to)).count(),
                None if plain(first) => rest.iter().take_while(|span| plain(span)).count(),
                None => 1,
            };
            let (now, after) = rest.split_at(long);
            let letters: Vec<Letter> = now.iter().copied().flat_map(letters).collect();
            match &first.link {
                // A path in plain words, which is a link only as it is shown.
                Some(to) if first.style & CODE == 0 && first.text == *to && !to.contains("://") && !self.answer[..first.src].ends_with('[') => self.prose(&letters, out),
                Some(to) => self.link(to, &letters, out),
                None if plain(first) => self.prose(&letters, out),
                None if first.style & FORMULA != 0 => self.formula(markdown::formula(&first.text), first.src, first.end, out),
                None => match names::file(first.text.trim(), true) {
                    Some(file) => self.file(&file, &letters[first.text.chars().take_while(|c| c.is_whitespace()).count()..], out),
                    None => keys(&letters, self.words, out),
                },
            }
            rest = after;
        }
    }

    /// Whether these are the words of a picture, which stands beside those that
    /// are said: `![a plan](…)`, `![](…)`, `<img alt="a plan" …>`.
    fn of_a_picture(&self, span: &Span) -> bool {
        let before = &self.answer.as_bytes()[..span.src];
        let in_a_tag = || {
            let back = before.iter().rev().take(TAG).take_while(|b| **b != b'>').position(|b| *b == b'<')?;
            before[before.len() - back..].get(..3).filter(|name| name.eq_ignore_ascii_case(b"img"))
        };
        span.link.is_some() && (before.ends_with(b"![") || before.ends_with(b"![](") || matches!(before.last(), Some(b'=' | b'"' | b'\'')) && in_a_tag().is_some())
    }

    /// A formula that is a few plain letters is read, any other named.
    fn formula(&self, tex: &str, from: usize, to: usize, out: &mut Vec<Letter>) {
        let plain = tex.chars().count() <= 12 && tex.chars().all(|c| c.is_alphanumeric() || " =+-*/<>().,'".contains(c));
        padded(if plain { tex } else { self.words.formula }, from, to, out);
    }

    fn link(&self, to: &str, label: &[Letter], out: &mut Vec<Letter>) {
        let label = &without_pictures(label)[..];
        let Some((first, last)) = label.first().zip(label.last()) else { return };
        let words: String = label.iter().map(|letter| letter.c).collect();
        if names::bare(&words, to) {
            padded(&names::address(to, self.words), first.from, last.to, out);
        } else if let Some((name, lines)) = names::linked(&words, to) {
            let whole = |text: &str| text.chars().map(|c| Letter { c, from: first.from, to: last.to }).collect::<Vec<_>>();
            self.file_said(&whole(&name), &lines.iter().map(|line| whole(line)).collect::<Vec<_>>(), out);
        } else {
            keys(label, self.words, out);
        }
    }

    /// A file by its name and its lines, where its path has them.
    fn file(&self, file: &names::File, written: &[Letter], out: &mut Vec<Letter>) {
        let part = |place: &Range<usize>| &written[place.clone()];
        self.file_said(part(&file.name), &file.lines.iter().map(|line| part(line).to_vec()).collect::<Vec<_>>(), out);
    }

    fn file_said(&self, name: &[Letter], lines: &[Vec<Letter>], out: &mut Vec<Letter>) {
        out.extend(name);
        let (words, a, b) = match lines {
            [] => return,
            [line] => (self.words.line, line, line),
            [from, to, ..] => (self.words.lines, from, to),
        };
        add(" ", out);
        fill(words, a, b, out);
    }

    /// Plain words, without what only marks: a file by its name, keys by
    /// theirs.
    fn prose(&self, letters: &[Letter], out: &mut Vec<Letter>) {
        let chars: Vec<char> = letters.iter().map(|letter| letter.c).collect();
        let mut said = vec![];
        let mut at = 0;
        while at < chars.len() {
            let rest = &chars[at..];
            if let Some(long) = names::silent(rest) {
                at += long;
                continue;
            }
            if let Some((c, long)) = names::entity(rest) {
                said.push(Letter { c, from: letters[at].from, to: letters[at + long - 1].to });
                at += long;
                continue;
            }
            if (at == 0 || names::before_a_path(chars[at - 1])) && !names::before_a_path(chars[at]) {
                let word = names::path_in(rest);
                if let Some(file) = names::file(&word, false) {
                    keys(&said, self.words, out);
                    said.clear();
                    self.file(&file, &letters[at..], out);
                    at += word.chars().count();
                    continue;
                }
            }
            said.push(letters[at]);
            at += 1;
        }
        keys(&said, self.words, out);
    }

    /// The lines of a paragraph are lines of their own, as they are shown; but
    /// a sentence that only had no more room on one goes on in the next.
    fn unwrap(&self, letters: &mut [Letter]) {
        let mut from = 0;
        while let Some(at) = letters[from..].iter().position(|letter| letter.c == '\n').map(|at| from + at) {
            let end = letters[at];
            let meant = end.only_said() || self.answer[end.from..].starts_with("  ") || self.answer[..end.from].ends_with('\\');
            let line: String = letters[from..at].iter().map(|letter| letter.c).collect();
            let small = letters.get(at + 1).is_some_and(|next| next.c.is_lowercase());
            if !meant && !line.trim().is_empty() && !ended(line.trim_end()) && (small || line.chars().count() >= FULL) {
                letters[at].c = ' ';
            }
            from = at + 1;
        }
    }

    /// Says the lines of a block written at `written`: one blank between two
    /// words, and an end where a line has none.
    fn tell(&mut self, letters: &[Letter], written: Range<usize>) {
        let speech = &mut self.speech;
        let mut from = None;
        for line in letters.split(|letter| letter.c == '\n') {
            let mut said: Vec<Letter> = Vec::with_capacity(line.len());
            for (n, letter) in line.iter().enumerate() {
                let letter = Letter { c: if letter.c.is_whitespace() { ' ' } else { letter.c }, ..*letter };
                let before = said.last().copied().filter(|before| before.c == ' ');
                match before {
                    Some(blank) if letter.c == ' ' => {
                        if blank.only_said() {
                            said.pop();
                            said.push(letter);
                        }
                        continue;
                    }
                    Some(blank) if blank.only_said() && RESTS.contains(letter.c) => {
                        let last = line.get(n + 1).is_none_or(|next| next.c.is_whitespace());
                        let rested = said.len() > 1 && RESTS.contains(said[said.len() - 2].c);
                        if last && !rested {
                            said.pop();
                        }
                    }
                    _ => {}
                }
                said.push(letter);
            }
            let blanks = said.iter().take_while(|letter| letter.c == ' ').count();
            while said.last().is_some_and(|letter| letter.c == ' ') && said.len() > blanks {
                said.pop();
            }
            let said = &said[blanks..];
            if said.is_empty() {
                continue;
            }
            if !speech.text.is_empty() {
                speech.text.push('\n');
            }
            let began = speech.text.len();
            from.get_or_insert(began);
            said.iter().for_each(|letter| speech.push(letter));
            if !ended(&speech.text[began..]) {
                speech.text.push('.');
            }
        }
        if let Some(from) = from {
            speech.blocks.push(Said { said: from..speech.text.len(), written });
        }
    }
}

/// The letters of a span: as they were written, but for the last, which may
/// have been written longer.
fn letters(span: &Span) -> Vec<Letter> {
    let long = span.text.len();
    let letter = |(at, c): (usize, char)| {
        let end = at + c.len_utf8();
        Letter { c, from: span.src + at, to: if end == long { span.end.max(span.src + end) } else { span.src + end } }
    };
    span.text.char_indices().map(letter).collect()
}

/// The words of a link without the pictures among them, which are shown there
/// as they were written: `[![](log.svg) The log](…)`.
fn without_pictures(label: &[Letter]) -> Vec<Letter> {
    let find = |what: &str, from: usize| (from..label.len()).find(|at| what.chars().eq(label[*at..].iter().take(what.len()).map(|letter| letter.c)));
    let mut out = vec![];
    let mut at = 0;
    while let Some(begins) = find("![", at) {
        let Some(ends) = find("](", begins).and_then(|to| find(")", to)) else { break };
        out.extend(&label[at..begins]);
        at = ends + 1;
    }
    out.extend(&label[at..]);
    out
}

/// Words that are only said.
fn add(words: &str, out: &mut Vec<Letter>) {
    out.extend(words.chars().map(|c| Letter { c, from: 0, to: 0 }));
}

/// Words that stand for all that was written there, apart from the others.
fn padded(words: &str, from: usize, to: usize, out: &mut Vec<Letter>) {
    add(" ", out);
    out.extend(words.chars().map(|c| Letter { c, from, to }));
    add(" ", out);
}

/// `words` with `a` and `b` where they stand in them.
fn fill(words: &str, a: &[Letter], b: &[Letter], out: &mut Vec<Letter>) {
    let mut rest = words;
    while let Some(at) = rest.find('{') {
        add(&rest[..at], out);
        out.extend(if rest[at..].starts_with("{a}") { a } else { b });
        rest = &rest[at + 3..];
    }
    add(rest, out);
}

/// `letters` with the signs of keys by their names.
fn keys(letters: &[Letter], words: &Words, out: &mut Vec<Letter>) {
    let chars: Vec<char> = letters.iter().map(|letter| letter.c).collect();
    let mut at = 0;
    while at < letters.len() {
        let long = names::keys(&chars[at..]);
        if long == 0 {
            out.push(letters[at]);
            at += 1;
            continue;
        }
        for key in &letters[at..at + long] {
            padded(names::key(key.c, words), key.from, key.to, out);
        }
        at += long;
    }
}

impl Speech {
    fn push(&mut self, letter: &Letter) {
        let at = self.text.len();
        self.text.push(letter.c);
        if letter.only_said() {
            return;
        }
        let long = letter.c.len_utf8();
        let same = letter.to - letter.from == long;
        match self.runs.last_mut() {
            Some(run) if run.at + run.long == at && run.same && same && run.written.end == letter.from => {
                run.long += long;
                run.written.end = letter.to;
            }
            Some(run) if run.at + run.long == at && run.written == (letter.from..letter.to) => {
                run.long += long;
                run.same = false;
            }
            _ => self.runs.push(Run { at, long, written: letter.from..letter.to, same }),
        }
    }

    /// Whether nothing of the answer is said.
    pub fn is_empty(&self) -> bool {
        self.blocks.is_empty()
    }

    /// Where in the answer what is said at `said` was written: none for words
    /// that are only said.
    pub fn written(&self, said: Range<usize>) -> Option<Range<usize>> {
        let first = self.runs.partition_point(|run| run.at + run.long <= said.start);
        let mut all: Option<Range<usize>> = None;
        for run in self.runs[first..].iter().take_while(|run| run.at < said.end) {
            let part = if run.same {
                let before = said.start.saturating_sub(run.at);
                let after = (run.at + run.long).saturating_sub(said.end);
                run.written.start + before..run.written.end - after
            } else {
                run.written.clone()
            };
            all = Some(all.map_or(part.clone(), |all| all.start.min(part.start)..all.end.max(part.end)));
        }
        all
    }

    /// The block that is said at `at`.
    pub fn block_at(&self, at: usize) -> Option<&Said> {
        self.blocks.get(self.blocks.partition_point(|block| block.said.end <= at)).filter(|block| block.said.start <= at)
    }

    /// Where what was written at `at` of the answer is said, or what comes
    /// next: the word there, or all that is said of its block where none of
    /// its words was written there or after.
    pub fn said_from(&self, at: usize) -> Option<usize> {
        let block = self.blocks.get(self.blocks.partition_point(|block| block.written.end <= at))?;
        let of_block = self.runs.iter().skip_while(|run| run.at < block.said.start).take_while(|run| run.at < block.said.end);
        let run = of_block.filter(|run| run.written.end > at).min_by_key(|run| run.written.start.max(at));
        let Some(run) = run else { return Some(block.said.start) };
        let mut said = if run.same { run.at + at.saturating_sub(run.written.start) } else { run.at };
        while !self.text.is_char_boundary(said) {
            said -= 1;
        }
        Some(word_at(&self.text, said).start.max(block.said.start))
    }

    /// The sentences that are left to say from `from` on, which may be within
    /// the first of them: each of one line and in one language, and in pieces
    /// where it is longer than a voice takes.
    pub fn parts(&self, from: usize) -> Vec<Part> {
        let mut parts = vec![];
        let mut began = 0;
        for line in self.text.split('\n') {
            let mut last = began;
            for end in ends(line).into_iter().map(|end| began + end) {
                // After "e.g." the sentence goes on.
                if self.text[end..].starts_with(char::is_lowercase) {
                    continue;
                }
                let sentence = self.text[last..end].trim_end();
                let said = last.max(from)..last + sentence.len();
                last = end;
                if said.is_empty() {
                    continue;
                }
                let language = languages::of_sentence(sentence, self.language);
                parts.extend(split(&self.text[said.clone()], PART).into_iter().map(|piece| Part { said: said.start + piece.start..said.start + piece.end, language }));
            }
            began += line.len() + 1;
        }
        parts
    }
}

#[cfg(test)]
mod tests;
