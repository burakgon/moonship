//! Blocks of code in a text that is being written: the lines between two
//! rows of ticks, or of tildes, as Markdown has them. A Return behind the
//! row that opens one makes the row that closes it, two lines down; in the
//! block it begins a line set in as the one before, and is none that sends;
//! and after two empty lines at its end it leaves the block, as it does
//! behind a closing row just typed. Tab sets the lines chosen in by two
//! blanks, and Shift+Tab out.
//!
//! The rules and their cases are those of T3 Code's composer, under the MIT
//! License: see LICENSE-T3CODE.

use super::lists::{Edit, blanks, line_at, reaches, wide};
use std::ops::Range;

/// How far Tab sets a line of code in.
const STEP: &str = "  ";

/// The row that opens a block: its ticks or tildes, how far they are set in,
/// and how far the words are of the item of a list it is in.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Row {
    sign: char,
    long: usize,
    column: usize,
    item: usize,
}

/// What a line is to the blocks of a text.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Line {
    Words,
    Opens,
    Code,
    Closes,
}

/// Reads a text line by line, from its first, for the blocks in it.
#[derive(Clone, Debug, Default)]
pub struct Fences {
    open: Option<Row>,
    item: usize,
}

/// The ticks or tildes a text begins with, if they are a row: which, and how
/// many.
fn row(text: &str) -> Option<(char, usize)> {
    let sign = text.chars().next().filter(|sign| matches!(sign, '`' | '~'))?;
    let long = text.len() - text.trim_start_matches(sign).len();
    (long > 2).then_some((sign, long))
}

/// A line that has nothing but such a row, and how far that is set in.
fn bare(line: &str) -> Option<(char, usize, usize)> {
    let words = line.trim_matches([' ', '\t']);
    row(words).filter(|(_, long)| *long == words.len()).map(|(sign, long)| (sign, long, wide(line, 0)))
}

impl Fences {
    /// The next line, and what it is.
    pub fn line(&mut self, line: &str) -> Line {
        let empty = line.trim().is_empty();
        let set_in = wide(line, 0);
        if let Some(open) = self.open {
            // One in an item of a list ends with the item.
            if empty || set_in >= open.item {
                let closes = bare(line).is_some_and(|(sign, long, column)| sign == open.sign && long >= open.long && column <= open.column.max(open.item + 3));
                self.open = (!closes).then_some(open);
                return if closes { Line::Closes } else { Line::Code };
            }
            self.open = None;
        }
        // It may stand behind the sign of an item.
        let mut words = &line[blanks(line).len()..];
        let mut column = set_in;
        if let Some(there) = reaches(line) {
            words = words.trim_start_matches(|letter| !matches!(letter, ' ' | '\t')).trim_start_matches([' ', '\t']);
            (self.item, column) = (there, there);
        } else if !empty && set_in < self.item {
            self.item = 0;
        }
        // Ticks that end in the same line are code in the words, and what is
        // set in by four is code whatever it says.
        self.open = row(words)
            .filter(|(sign, long)| column < self.item + 4 && !(*sign == '`' && words[*long..].contains('`')))
            .map(|(sign, long)| Row { sign, long, column, item: self.item });
        if self.open.is_some() { Line::Opens } else { Line::Words }
    }
}

/// A block of a text: the line that opens it, what is between, from that
/// line's end on, and the line that closes it, if one does.
#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    pub opens: Range<usize>,
    pub code: Range<usize>,
    pub closes: Option<Range<usize>>,
    row: Row,
}

impl Block {
    /// Where it ends, its closing row with it.
    pub fn end(&self) -> usize {
        self.closes.as_ref().map_or(self.code.end, |closes| closes.end)
    }
    /// A row that closes it, in a line of its own.
    fn closing(&self) -> String {
        format!("\n{}{}", " ".repeat(self.row.column), self.row.sign.to_string().repeat(self.row.long))
    }
}

/// The blocks of a text, in their order.
pub fn blocks(text: &str) -> Vec<Block> {
    let mut fences = Fences::default();
    let mut blocks: Vec<Block> = Vec::new();
    let mut start = 0;
    loop {
        let line = line_at(text, start);
        let is = fences.line(&text[line.clone()]);
        if let (Line::Opens, Some(row)) = (is, fences.open) {
            blocks.push(Block { opens: line.clone(), code: line.end..line.end, closes: None, row });
        } else if let Some(block) = blocks.last_mut() {
            match is {
                Line::Code => block.code.end = line.end,
                Line::Closes => block.closes = Some(line.clone()),
                Line::Opens | Line::Words => {}
            }
        }
        if line.end == text.len() {
            return blocks;
        }
        start = line.end + 1;
    }
}

/// The block whose code `from..to` is all in, or the caret at both. What
/// ends at the start of the closing row has nothing of that.
fn in_code(text: &str, from: usize, to: usize) -> Option<Block> {
    let its = |block: &Block| block.opens.end < from && from <= block.code.end && to <= block.code.end + usize::from(to > from);
    blocks(text).into_iter().find(its)
}

/// Whether what is written at `at` is code.
pub fn inside(text: &str, at: usize) -> bool {
    in_code(text, at, at).is_some()
}

/// Whether the rows of these blocks, the last of a text, do not come out
/// even: a bare one is left open, or the row that opens another is in the
/// code of one. Then one was typed over what may follow, or under it.
fn uneven(text: &str, blocks: &[Block]) -> bool {
    blocks.iter().any(|block| {
        let left = block.closes.is_none() && bare(&text[block.opens.clone()]).is_some();
        let opens = |line: &str| bare(line).is_none() && row(line).is_some_and(|(sign, long)| sign == block.row.sign && long >= block.row.long && !line[long..].contains(sign));
        left || text[block.code.clone()].split('\n').any(opens)
    })
}

/// What a Return makes of a text that has `from..to` chosen, or the caret at
/// both: None where that is none of a block's.
pub fn goes_on(text: &str, from: usize, to: usize) -> Option<Edit> {
    let line = line_at(text, from);
    if let Some(block) = in_code(text, from, to) {
        if from == to && let Some(edit) = leaves(text, &line, &block) {
            return Some(edit);
        }
        let set_in = blanks(&text[line.start..from]);
        return Some(Edit::new(from..to, format!("\n{set_in}"), from + 1 + set_in.len()));
    }
    let blocks = blocks(text);
    let at = blocks.iter().position(|block| block.opens == line && from == to && from == line.end)?;
    let block = &blocks[at];
    // Closed already, it gets a line and no other row.
    let closing = if block.closes.is_none() || uneven(text, &blocks[at..]) { block.closing() } else { String::new() };
    let set_in = " ".repeat(block.row.column);
    Some(Edit::new(from..from, format!("\n{set_in}{closing}"), from + 1 + set_in.len()))
}

/// The Return on the second of two empty lines that end a block: they go,
/// and the caret to the line under it.
fn leaves(text: &str, line: &Range<usize>, block: &Block) -> Option<Edit> {
    let empty = |range: Range<usize>| text[range].trim().is_empty();
    let before = line_at(text, line.start.checked_sub(1)?);
    if before == block.opens || !empty(before.clone()) || !empty(line.start..block.code.end) {
        return None;
    }
    let closing = if block.closes.is_some() { text[block.code.end..block.end()].to_owned() } else { block.closing() };
    let cut = before.start - 1..block.end();
    let caret = cut.start + closing.len() + 1;
    // An empty line that is there already is the one it goes to.
    let next = text.get(cut.end + 1..).map(|_| line_at(text, cut.end + 1));
    let line = if next.is_some_and(empty) { "" } else { "\n" };
    Some(Edit::new(cut, closing + line, caret))
}

/// Whether the row that ends at `at` closes a block; and what goes with
/// that: the row that was made for it when it was opened, where that stands
/// right under this one, which takes its place.
pub fn closed(text: &str, at: usize) -> Option<Range<usize>> {
    let blocks = blocks(text);
    let its = blocks.iter().position(|block| block.closes.as_ref().is_some_and(|closes| closes.end == at))?;
    let made = blocks.get(its + 1).filter(|next| {
        let bare = bare(&text[next.opens.clone()]).is_some_and(|(sign, ..)| sign == blocks[its].row.sign);
        bare && text[at..next.opens.start].trim().is_empty() && uneven(text, &blocks[its + 1..])
    });
    Some(at..made.map_or(at, |made| made.opens.end))
}

/// What Tab makes of the code that is chosen, or with `out` Shift+Tab: None
/// where it is no code. A line that has nothing stays so, and what ends at a
/// line's start has nothing of that line.
pub fn moves(text: &str, from: usize, to: usize, out: bool) -> Option<Edit> {
    in_code(text, from, to)?;
    if from == to && !out {
        return Some(Edit::new(from..from, STEP.into(), from + STEP.len()));
    }
    let last = text[from..to].char_indices().next_back().map_or(to, |(at, _)| from + at);
    let cut = line_at(text, from).start..line_at(text, last).end;
    let mut edit = Edit { cut: cut.clone(), text: String::new(), from, to };
    let mut start = cut.start;
    for (at, line) in text[cut].split('\n').enumerate() {
        let (gone, new) = match line {
            _ if out && line.starts_with(STEP) => (STEP.len(), ""),
            _ if out => (usize::from(line.starts_with([' ', '\t'])), ""),
            "" => (0, ""),
            _ => (0, STEP),
        };
        edit.text += if at > 0 { "\n" } else { "" };
        edit.text += new;
        edit.text += &line[gone..];
        for (end, was) in [(&mut edit.from, from), (&mut edit.to, to)] {
            if was >= start {
                *end = *end + new.len() - gone.min(was - start);
            }
        }
        start += line.len() + 1;
    }
    Some(edit)
}

#[cfg(test)]
#[path = "code_cases.rs"]
mod cases;
