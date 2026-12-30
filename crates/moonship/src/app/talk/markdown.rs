//! The Markdown of a chat, read as every client of Moonship reads it: one
//! small subset, the same on the desktop, the iPhone and Android, held to
//! the cases in `tests/markdown/cases.json`. Of raw HTML only what says how
//! words look or that they fold is read, all else is text; nothing is
//! fetched, and a message that still streams is read as what it will most
//! likely be, so that nothing jumps when the rest comes.
//!
//! Every span knows where its text lies in what the agent wrote, so that a
//! selection is copied as it was written.

use super::apart::{self, Callout};
use super::drawing::Drawn;
use super::footnotes::{self, Note};
use super::html;
use std::collections::HashMap;
use std::rc::Rc;

mod typed;
pub use typed::typed;

/// A block of a message.
#[derive(Debug, Clone, PartialEq)]
pub enum Block {
    Paragraph(Vec<Span>),
    Heading(u8, Vec<Span>),
    /// Fenced code: the first word after the fence, its lines, and where
    /// each line starts in the source.
    /// `name` is the file the agent said it is of, where it said one,
    /// `open` whether its fence is still to close, in a text that streams, and
    /// `closed` whether it did: a text that was cut off in it never does.
    Code { lang: String, text: String, lines: Vec<usize>, name: String, open: bool, closed: bool },
    /// A formula on lines of its own, between `$$` and `$$` or `\[` and
    /// `\]`: what stands between the signs, and all of it as written.
    Formula { text: String, written: Vec<Span> },
    Quote(Vec<Block>),
    /// A remark set apart from the words around it, by what it is.
    Callout { kind: Callout, blocks: Vec<Block> },
    /// A part that folds: where it was written, what its title says, nothing
    /// where it has none, what is in it, and whether it is open at first.
    Folded { at: usize, title: Vec<Span>, blocks: Vec<Block>, open: bool },
    List { ordered: bool, start: u32, items: Vec<Item> },
    /// What `[^1]: …` says for the `[^1]` in the words.
    Notes(Vec<Note>),
    Rule,
    Table { align: Vec<Align>, head: Vec<Vec<Span>>, rows: Vec<Vec<Vec<Span>>> },
    /// A page its agent drew, which an answer shows between its blocks
    /// (`visual`): no Markdown makes one.
    Page(super::visual::Shown),
    /// Pictures alone in their paragraph, which an answer shows there
    /// (`shown`): no Markdown makes them.
    Pictures(Vec<super::shown::Shown>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    /// A box, ticked or not, where the item has one.
    pub check: Option<bool>,
    /// Its sign or number, where that is another than the list would give it:
    /// as a person typed it.
    pub mark: String,
    pub blocks: Vec<Block>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Align {
    None,
    Left,
    Center,
    Right,
}

/// A run of text in one style, from one stretch of the source: its text
/// is the source's from byte `src` on, byte for byte. Only its last
/// character may be written longer, as a line's end is with the marks of a
/// quote on the next line.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Span {
    pub text: String,
    pub style: Flags,
    /// Where it leads; empty while a link that streams has no target yet.
    pub link: Option<String>,
    pub src: usize,
    /// Where the source of its last character ends; of a picture, where all
    /// that is written of it does.
    pub end: usize,
    /// The formula it is, where it is drawn: set as it is laid out.
    pub drawn: Option<Rc<Drawn>>,
}

impl Span {
    /// Whether what is written at `src` goes on in it.
    fn goes_on(&self, src: usize) -> bool {
        self.end == src && self.src + self.text.len() == src
    }
}

/// How the words of a span look, one bit each.
pub type Flags = u16;
pub const BOLD: Flags = 1;
pub const ITALIC: Flags = 2;
pub const STRIKE: Flags = 4;
pub const CODE: Flags = 8;
/// Beside the words that count: no Markdown writes it.
pub const ASIDE: Flags = 16;
/// A formula in a line, its signs with it: as it is written, where nothing
/// draws it.
pub const FORMULA: Flags = 32;
/// What only HTML writes: underlined, lowered, raised, marked and small.
pub const UNDER: Flags = 64;
pub const SUB: Flags = 128;
pub const SUP: Flags = 256;
pub const MARK: Flags = 512;
pub const SMALL: Flags = 1024;
/// The name of a note, which leads to it.
pub const NOTE: Flags = 2048;
/// The words of a picture, `![words](target)`: a link to it, where nothing
/// shows it.
pub const PICTURE: Flags = 4096;
/// Words that stand beside those of the agent, who did not write them: they
/// are not copied and not looked through (0.53).
pub const ADDED: Flags = 8192;

/// What a formula in a line says, without its signs.
pub fn formula(written: &str) -> &str {
    let signs = if written.starts_with("$$") || written.starts_with('\\') { 2 } else { 1 };
    written.get(signs..written.len().saturating_sub(signs)).unwrap_or_default().trim()
}

/// How deep quotes and lists nest, and spans: a mark deeper is text.
pub const DEPTH: usize = 8;

/// A line of the source, or what is left of one inside a quote or a list,
/// where its text starts in the source, and which line it is, from 0.
#[derive(Debug, Clone)]
pub struct Line {
    pub text: String,
    pub at: usize,
    pub n: usize,
}

/// Where a block was written: its first line and its last, from 0, and the
/// same of what is in it, a quote's blocks or a list's items with theirs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    pub from: usize,
    pub to: usize,
    pub within: Vec<Place>,
}

/// The blocks of `text`; `open` while it still streams.
pub fn parse(text: &str, open: bool) -> Vec<Block> {
    placed(text, open).0
}

/// The same, and where each was written.
pub fn placed(text: &str, open: bool) -> (Vec<Block>, Vec<Place>) {
    placed_from(text, 0, open)
}

/// The blocks `text` has from byte `from` on, where a line begins: what is in
/// them lies where it does in the whole, and their lines are counted from
/// there.
pub fn placed_from(text: &str, from: usize, open: bool) -> (Vec<Block>, Vec<Place>) {
    let (mut out, places) = a_part(text, from, open);
    if text[from..].contains("[^") {
        footnotes::settle(&mut out, open);
    }
    (out, places)
}

/// The same of what is only a part of its text: which of its notes are
/// written is for all of that to tell (`footnotes::settle`).
pub fn a_part(text: &str, from: usize, open: bool) -> (Vec<Block>, Vec<Place>) {
    let mut lines = vec![];
    let mut at = from;
    for (n, l) in text[from..].split('\n').enumerate() {
        lines.push(Line { text: l.strip_suffix('\r').unwrap_or(l).to_owned(), at, n });
        at += l.len() + 1;
    }
    if open {
        hold_back(&mut lines);
    }
    let mut places = vec![];
    let out = blocks(&lines, open, 0, &mut places);
    (out, places)
}

/// The blocks of Markdown that is given as code: its lines begin at `starts`
/// in the text it is of.
pub fn within(text: &str, starts: &[usize]) -> Vec<Block> {
    let lines: Vec<Line> = text.split('\n').zip(starts).enumerate().map(|(n, (line, at))| Line { text: line.to_owned(), at: *at, n }).collect();
    let mut out = blocks(&lines, false, 0, &mut vec![]);
    footnotes::settle(&mut out, false);
    out
}

/// Gives `with` all the words of `blocks`, a paragraph, a title or a cell at
/// a time.
pub fn each_text(blocks: &mut [Block], with: &mut dyn FnMut(&mut Vec<Span>)) {
    for block in blocks {
        match block {
            Block::Paragraph(spans) | Block::Heading(_, spans) => with(spans),
            Block::Quote(inner) | Block::Callout { blocks: inner, .. } => each_text(inner, with),
            Block::Folded { title, blocks, .. } => {
                with(title);
                each_text(blocks, with);
            }
            Block::List { items, .. } => items.iter_mut().for_each(|item| each_text(&mut item.blocks, with)),
            Block::Notes(notes) => notes.iter_mut().for_each(|note| each_text(&mut note.blocks, with)),
            Block::Table { head, rows, .. } => head.iter_mut().chain(rows.iter_mut().flatten()).for_each(&mut *with),
            Block::Code { .. } | Block::Formula { .. } | Block::Rule | Block::Page(_) | Block::Pictures(_) => {}
        }
    }
}

/// One or two of a mark that will be a fence, a rule or a list's mark
/// once the line goes on.
fn begun(l: &str) -> bool {
    let mut chars = l.chars();
    let Some(first) = chars.next() else { return false };
    "`~-*_+=".contains(first) && l.len() <= 2 && chars.all(|c| c == first)
}

/// Takes from the end of a text that streams what may still become something
/// else than it looks like: a line that is only begun; an item's words where
/// they are only such a mark yet, as the `*` of a bold word, which would be a
/// list in the item; and the number of a list's next item before its dot. The
/// answer would grow by a row there and lose it again with the next word.
fn hold_back(lines: &mut Vec<Line>) {
    let Some((last, before)) = lines.split_last() else { return };
    if begun(last.text.trim()) || apart::begun(&last.text) || footnotes::begun(&last.text) || is_next_number(&last.text, before) {
        lines.pop();
        return;
    }
    let (mut words, mut depth) = (last.clone(), 0);
    while let Some(mark) = marker(&words.text, depth).filter(|mark| mark.rest < words.text.trim_end().len()) {
        (_, words) = checked(Line { text: words.text[mark.rest..].to_owned(), at: words.at + mark.rest, n: words.n });
        depth += 1;
    }
    let kept = words.at - last.at;
    if kept > 0 && begun(words.text.trim())
        && let Some(last) = lines.last_mut()
    {
        last.text.truncate(kept);
    }
}

/// Whether `line` is only a number yet, after a numbered list that it may go
/// on.
fn is_next_number(line: &str, before: &[Line]) -> bool {
    let line = line.trim();
    if !(1..=9).contains(&line.len()) || !line.bytes().all(|b| b.is_ascii_digit()) {
        return false;
    }
    for (i, l) in before.iter().enumerate().rev() {
        if let Some(mark) = marker(&l.text, 0) {
            if mark.ordered {
                return true;
            }
        } else if !blank(l) && indent(&l.text) == 0 && (i == 0 || blank(&before[i - 1])) {
            // A paragraph of its own: no list goes on past it.
            return false;
        }
    }
    false
}

/// Columns of space before the first other character; a tab goes to the
/// next multiple of four.
pub(super) fn indent(line: &str) -> usize {
    let mut n = 0;
    for c in line.chars() {
        match c {
            ' ' => n += 1,
            '\t' => n += 4 - n % 4,
            _ => break,
        }
    }
    n
}

/// `line` without up to `n` columns of its leading space.
pub(super) fn dedent(line: &Line, n: usize) -> Line {
    if n == 0 {
        return line.clone();
    }
    let mut col = 0;
    for (i, c) in line.text.char_indices() {
        let next = match c {
            ' ' => col + 1,
            '\t' => col + 4 - col % 4,
            _ => return Line { text: line.text[i..].to_owned(), at: line.at + i, n: line.n },
        };
        if next > n {
            // What follows the blanks a tab leaves is where it was written.
            return Line { text: format!("{}{}", " ".repeat(next - n), &line.text[i + 1..]), at: (line.at + i + 1).saturating_sub(next - n), n: line.n };
        }
        col = next;
        if col == n {
            return Line { text: line.text[i + 1..].to_owned(), at: line.at + i + 1, n: line.n };
        }
    }
    Line { text: String::new(), at: line.at + line.text.len(), n: line.n }
}

/// `line` without the space at its start, and where it starts then.
fn trimmed(line: &Line) -> (&str, usize) {
    let s = line.text.trim_start();
    (s.trim_end(), line.at + line.text.len() - s.len())
}

pub(super) fn blank(line: &Line) -> bool {
    line.text.trim().is_empty()
}

pub(super) struct Fence {
    mark: char,
    count: usize,
    indent: usize,
    lang: String,
    name: String,
}

/// The file a fence's words name, as agents write it: `rust:src/a.rs`,
/// `src/a.rs`, `rust title="src/a.rs"` (also `file=`, `filename=`,
/// `path=`). Empty where they name none.
fn named(info: &str) -> String {
    let path = |word: &str| {
        let stem = word.rsplit('/').next().unwrap_or(word);
        !word.contains(['=', '"', '\'', '`'])
            && (word.contains('/') || stem.rsplit_once('.').is_some_and(|(stem, ext)| !stem.is_empty() && (1..=8).contains(&ext.len()) && ext.chars().all(|c| c.is_ascii_alphanumeric())))
    };
    for key in ["title=", "file=", "filename=", "path="] {
        if let Some(at) = info.find(key).filter(|&at| at == 0 || info[..at].ends_with(char::is_whitespace)) {
            let rest = &info[at + key.len()..];
            let value = match rest.chars().next() {
                Some(quote @ ('"' | '\'')) => rest[1..].split(quote).next().unwrap_or_default(),
                _ => rest.split_whitespace().next().unwrap_or_default(),
            };
            if !value.trim().is_empty() {
                return value.trim().to_owned();
            }
        }
    }
    let first = info.split_whitespace().next().unwrap_or_default();
    match first.split_once(':') {
        Some((lang, name)) if !lang.is_empty() && !lang.contains(['/', '.']) && path(name) => name.to_owned(),
        _ if path(first) => first.to_owned(),
        _ => String::new(),
    }
}

pub(super) fn fence(line: &str) -> Option<Fence> {
    let indent = indent(line);
    let s = line.trim_start();
    let mark = s.chars().next().filter(|c| *c == '`' || *c == '~')?;
    let count = s.chars().take_while(|c| *c == mark).count();
    let info = s[count..].trim();
    (indent < 4 && count >= 3 && !(mark == '`' && info.contains('`'))).then(|| Fence {
        mark,
        count,
        indent,
        lang: info.split_whitespace().next().unwrap_or("").to_owned(),
        name: named(info),
    })
}

pub(super) fn closes(line: &str, f: &Fence) -> bool {
    let s = line.trim_start();
    let n = s.chars().take_while(|c| *c == f.mark).count();
    indent(line) < 4 && n >= f.count && s[n..].trim().is_empty()
}

/// A heading's level, its text, and where its text starts in `line`.
fn heading(line: &str) -> Option<(u8, usize, usize)> {
    if indent(line) >= 4 {
        return None;
    }
    let s = line.trim();
    let level = s.chars().take_while(|c| *c == '#').count();
    let rest = &s[level..];
    if !(1..=6).contains(&level) || !(rest.is_empty() || rest.starts_with([' ', '\t'])) {
        return None;
    }
    let mut text = rest.trim();
    let bare = text.trim_end_matches('#');
    if bare.is_empty() || bare.ends_with([' ', '\t']) {
        text = bare.trim_end();
    }
    let start = if text.is_empty() { 0 } else { text.as_ptr() as usize - line.as_ptr() as usize };
    Some((level as u8, start, start + text.len()))
}

fn rule(line: &str) -> bool {
    let s = line.trim();
    if s.starts_with('<') {
        return ["<hr>", "<hr/>", "<hr />"].iter().any(|tag| s.eq_ignore_ascii_case(tag));
    }
    let Some(mark) = s.chars().next().filter(|c| matches!(c, '-' | '*' | '_')) else { return false };
    indent(line) < 4 && s.chars().all(|c| c == mark || c == ' ' || c == '\t') && s.chars().filter(|c| *c == mark).count() >= 3
}

fn quote(line: &str, depth: usize) -> bool {
    depth < DEPTH && indent(line) < 4 && line.trim_start().starts_with('>')
}

struct Marker {
    indent: usize,
    ordered: bool,
    number: u32,
    /// The column its content starts at.
    content: usize,
    /// Its text after the mark, and where that starts in the line.
    rest: usize,
}

fn marker(line: &str, depth: usize) -> Option<Marker> {
    if depth >= DEPTH {
        return None;
    }
    let at = indent(line);
    let s = line.trim_start();
    let (ordered, number, width) = if s.starts_with(['-', '*', '+']) {
        (false, 1, 1)
    } else {
        let digits = s.chars().take_while(char::is_ascii_digit).count();
        if !(1..=9).contains(&digits) || !s[digits..].starts_with(['.', ')']) {
            return None;
        }
        (true, s[..digits].parse().ok()?, digits + 1)
    };
    let after = &s[width..];
    if !(after.is_empty() || after.starts_with([' ', '\t'])) || rule(line) {
        return None;
    }
    let spaces = indent(after);
    let content = if after.trim().is_empty() || spaces > 4 { at + width + 1 } else { at + width + spaces };
    let rest = line.len() - after.trim_start().len();
    Some(Marker { indent: at, ordered, number, content, rest })
}

/// Whether `line` ends a paragraph above it.
fn interrupts(line: &str, depth: usize) -> bool {
    fence(line).is_some()
        || depth < DEPTH && (apart::interrupts(line) || footnotes::begins(line).is_some())
        || heading(line).is_some()
        || rule(line)
        || quote(line, depth)
        || marker(line, depth).is_some_and(|m| !line[m.rest..].trim().is_empty() && (!m.ordered || m.number == 1))
}

/// Text and where each of its characters, and its end, lies in the source.
#[derive(Debug, Default)]
pub(super) struct Mapped {
    pub text: String,
    at: Vec<usize>,
}

impl Mapped {
    pub(super) fn push(&mut self, c: char, at: usize) {
        self.text.push(c);
        self.at.push(at);
    }
    pub(super) fn end(mut self, at: usize) -> Mapped {
        self.at.push(at);
        self
    }
}

/// The cells of a table's line, `\|` read as a pipe.
fn cells(line: &Line) -> Vec<Mapped> {
    let (mut s, mut at) = trimmed(line);
    if let Some(rest) = s.strip_prefix('|') {
        (s, at) = (rest, at + 1);
    }
    if s.ends_with('|') && !s.ends_with("\\|") {
        s = &s[..s.len() - 1];
    }
    let mut out = vec![];
    let mut cell = Mapped::default();
    let mut chars = s.char_indices().peekable();
    let finish = |cell: Mapped, end: usize| {
        let start = cell.text.len() - cell.text.trim_start().len();
        let keep = cell.text.trim().len();
        let skip = cell.text[..start].chars().count();
        let count = cell.text[start..start + keep].chars().count();
        let mut at: Vec<usize> = cell.at[skip..skip + count].to_vec();
        at.push(cell.at.get(skip + count).copied().unwrap_or(end));
        Mapped { text: cell.text[start..start + keep].to_owned(), at }
    };
    while let Some((i, c)) = chars.next() {
        match c {
            '\\' if chars.peek().map(|p| p.1) == Some('|') => {
                let (j, _) = chars.next().unwrap();
                cell.push('|', at + j);
            }
            '|' => out.push(finish(std::mem::take(&mut cell), at + i)),
            _ => cell.push(c, at + i),
        }
    }
    out.push(finish(cell, at + s.len()));
    out
}

fn piped(line: &str) -> bool {
    line.replace("\\|", "").contains('|')
}

fn delimiter(line: &Line) -> Option<Vec<Align>> {
    if !piped(&line.text) || indent(&line.text) >= 4 {
        return None;
    }
    cells(line)
        .iter()
        .map(|c| {
            let c = &c.text;
            let (left, right) = (c.starts_with(':'), c.len() > 1 && c.ends_with(':'));
            let dashes = c.trim_start_matches(':').trim_end_matches(':');
            (!dashes.is_empty() && dashes.chars().all(|d| d == '-')).then_some(match (left, right) {
                (true, true) => Align::Center,
                (true, false) => Align::Left,
                (false, true) => Align::Right,
                _ => Align::None,
            })
        })
        .collect()
}

/// Where a table starts at `lines[i]`: its alignments and whether its
/// line of dashes is there yet.
fn table(lines: &[Line], i: usize, open: bool) -> Option<(Vec<Align>, bool)> {
    let line = &lines[i].text;
    if !piped(line) || indent(line) >= 4 {
        return None;
    }
    let width = cells(&lines[i]).len();
    if let Some(align) = lines.get(i + 1).and_then(delimiter).filter(|a| a.len() == width) {
        return Some((align, true));
    }
    // While it streams, a line that starts with a pipe is most likely the
    // head of a table, and the line under it the dashes it will have.
    let partial = |l: &Line| l.text.trim().chars().all(|c| matches!(c, '|' | '-' | ':' | ' ' | '\t'));
    let last = i + 1 == lines.len() || (i + 2 == lines.len() && partial(&lines[i + 1]));
    (open && last && line.trim_start().starts_with('|')).then(|| (vec![Align::None; width], false))
}

/// The table that starts at `lines[i]`, its line of dashes there or not, and
/// the line after it. What a row has more than the head is left out, or gets
/// columns of its own where `all` of it is to be there. `words` reads a cell,
/// and is told whether its end is that of all the lines.
fn table_at(lines: &[Line], mut i: usize, mut align: Vec<Align>, (dashes, all): (bool, bool), words: &dyn Fn(&Mapped, bool) -> Vec<Span>) -> (Block, usize) {
    let n = lines.len();
    let end = |i: usize| lines[i].at + lines[i].text.len();
    // Each row with where its line ends.
    let mut rows = vec![(cells(&lines[i]), end(i))];
    let mut width = rows[0].0.len();
    let mut written = width;
    i += if dashes { 2 } else { n - i };
    while i < n && !blank(&lines[i]) && piped(&lines[i].text) {
        let mut row = cells(&lines[i]);
        if !all {
            row.truncate(width);
        }
        let wide = width.max(row.len());
        written += row.len();
        if wide * (rows.len() + 1) - written > MOST_GIVEN {
            break;
        }
        width = wide;
        rows.push((row, end(i)));
        i += 1;
    }
    align.resize(width, Align::None);
    let last = rows.len() - 1;
    let mut rows = rows.into_iter().enumerate().map(|(k, (mut row, end))| {
        row.resize_with(width, || Mapped::default().end(end));
        row.iter().enumerate().map(|(at, cell)| words(cell, i >= n && k == last && at + 1 == width)).collect::<Vec<_>>()
    });
    let head = rows.next().unwrap();
    let rows = rows.collect();
    (Block::Table { align, head, rows }, i)
}

/// The cells that rows shorter than their table are given, all together: rows
/// past that are text.
const MOST_GIVEN: usize = 10_000;

/// The signs round a formula on lines of its own.
const SIGNS: [(&str, &str); 2] = [("$$", "$$"), ("\\[", "\\]")];

/// The formula on lines of its own that begins at `lines[i]`, and the line
/// after it: nothing stands beside its signs, no line in it is blank, and it
/// does close. `none` is, for each pair of signs, the line before which
/// none that begins closes on another.
fn formula_at(lines: &[Line], i: usize, none: &mut [usize; 2]) -> Option<(Block, usize)> {
    let line = &lines[i];
    let (s, _) = trimmed(line);
    let k = SIGNS.iter().position(|(sign, _)| s.starts_with(sign)).filter(|_| indent(&line.text) < 4)?;
    let close = SIGNS[k].1;
    // Where the sign that closes stands in a line: at its end, or it is not
    // one of these.
    let closes = |s: &str| s.find(close).map(|at| at + close.len() == s.len());
    let mut last = i;
    let mut inner = &s[2..];
    let mut text = String::new();
    loop {
        match closes(inner) {
            Some(true) => break,
            Some(false) => return None,
            None => {}
        }
        text.push_str(inner);
        text.push('\n');
        last += 1;
        if last < none[k] || last >= lines.len() {
            none[k] = none[k].max(last);
            return None;
        }
        inner = trimmed(&lines[last]).0;
        if inner.is_empty() || closes(inner) == Some(false) {
            none[k] = last;
            return None;
        }
    }
    text.push_str(&inner[..inner.len() - close.len()]);
    let text = text.trim().to_owned();
    // `\[!NOTE\]` is the mark of a remark, written so that it is none.
    if text.is_empty() || k == 1 && Callout::marked(&format!("[{text}]")).is_some() {
        return None;
    }
    let mut written = Mapped::default();
    let mut end = 0;
    for line in &lines[i..=last] {
        let (s, at) = trimmed(line);
        if !written.text.is_empty() {
            written.push('\n', end);
        }
        for (k, c) in s.char_indices() {
            written.push(c, at + k);
        }
        end = at + s.len();
    }
    Some((Block::Formula { text, written: bare(&written.end(end)) }, last + 1))
}

fn blocks(lines: &[Line], open: bool, depth: usize, places: &mut Vec<Place>) -> Vec<Block> {
    let mut out = vec![];
    let mut none = [0; 2];
    // Where the parts that fold end, once it was looked for.
    let mut folds = None;
    let mut i = 0;
    let n = lines.len();
    // Whether what ends at `to` runs to the end of a text that streams.
    let last = |to: usize| open && to >= n;
    while i < n {
        let line = &lines[i];
        let l = line.text.as_str();
        let mut within = vec![];
        if blank(line) {
            i += 1;
            continue;
        }
        if let Some(f) = fence(l) {
            let (mut text, mut starts) = (vec![], vec![]);
            i += 1;
            while i < n && !closes(&lines[i].text, &f) {
                let kept = dedent(&lines[i], f.indent);
                starts.push(kept.at);
                text.push(kept.text);
                i += 1;
            }
            let (unclosed, closed) = (last(i), i < n);
            i += 1;
            out.push(Block::Code { lang: f.lang, text: text.join("\n"), lines: starts, name: f.name, open: unclosed, closed });
        } else if let Some((formula, next)) = formula_at(lines, i, &mut none) {
            i = next;
            out.push(formula);
        } else if let Some((level, from, to)) = heading(l) {
            i += 1;
            let mut text = Mapped::default();
            for (k, c) in l[from..to].char_indices() {
                text.push(c, line.at + from + k);
            }
            out.push(Block::Heading(level, inline(&text.end(line.at + to), last(i), depth)));
        } else if rule(l) {
            i += 1;
            out.push(Block::Rule);
        } else if let Some(blanks) = apart::insight(l, last(i + 1)).filter(|_| depth < DEPTH) {
            let (inner, next) = apart::insight_lines(lines, i + 1, blanks, open);
            i = next.unwrap_or(n);
            out.push(Block::Callout { kind: Callout::Insight, blocks: blocks(&inner, open && next.is_none(), depth + 1, &mut within) });
        } else if let Some(part) = (depth < DEPTH).then(|| apart::folded(lines, i, &mut folds, open)).flatten() {
            i = part.next;
            if part.comes() {
                continue;
            }
            let title = inline(&part.title, part.more, depth);
            out.push(Block::Folded { at: part.at, title, blocks: blocks(&part.lines, open && !part.closed, depth + 1, &mut within), open: part.open });
            if let Some(after) = part.after {
                // What stands behind its end is a paragraph of its own.
                places.push(Place { from: line.n, to: after.n, within });
                let mut also = vec![];
                out.extend(blocks(&[after], last(i), depth + 1, &mut also));
                places.extend(also);
                continue;
            }
        } else if quote(l, depth) {
            let mut inner = vec![];
            while i < n && quote(&lines[i].text, depth) {
                let s = &lines[i].text;
                let mark = s.len() - s.trim_start().len() + 1;
                let space = usize::from(s[mark..].starts_with([' ', '\t']));
                inner.push(Line { text: s[mark + space..].to_owned(), at: lines[i].at + mark + space, n: lines[i].n });
                i += 1;
            }
            let first = inner.iter().position(|line| !blank(line));
            let kind = first.and_then(|first| Callout::marked(&inner[first].text));
            out.push(match (kind, first) {
                (Some(kind), Some(first)) => Block::Callout { kind, blocks: blocks(&inner[first + 1..], last(i), depth + 1, &mut within) },
                // The mark is not shown while it is being written.
                (None, Some(first)) if last(i) && first + 1 == inner.len() && Callout::half(&inner[first].text) => Block::Quote(vec![]),
                _ => Block::Quote(blocks(&inner, last(i), depth + 1, &mut within)),
            });
        } else if depth < DEPTH && footnotes::begins(l).is_some() {
            let mut notes = vec![];
            while let Some((name, from)) = lines.get(i).and_then(|line| footnotes::begins(&line.text)) {
                let first = &lines[i];
                let (inner, next) = footnotes::lines_of(lines, i, from, |line| interrupts(line, depth));
                let mut places = vec![];
                let end = inner.last().map_or(first.at, |line| line.at + line.text.len());
                notes.push(Note { name: first.text[name.clone()].to_owned(), at: first.at + name.start, end, blocks: blocks(&inner, last(next), depth + 1, &mut places) });
                within.push(Place { from: first.n, to: lines[next - 1].n, within: places });
                // The next may stand after an empty line.
                let then = (next..n).find(|&k| !blank(&lines[k])).filter(|&k| footnotes::begins(&lines[k].text).is_some());
                i = then.unwrap_or(next);
                if then.is_none() {
                    break;
                }
            }
            out.push(Block::Notes(notes));
        } else if let Some(m) = marker(l, depth) {
            i = list(lines, i, m, open, depth, &mut none, (&mut out, &mut within));
        } else if let Some((align, dashes)) = table(lines, i, open) {
            let (table, next) = table_at(lines, i, align, (dashes, false), &|cell, end| inline(cell, open && end, depth));
            i = next;
            out.push(table);
        } else {
            let mut text = Mapped::default();
            let mut end = 0;
            loop {
                let (s, at) = trimmed(&lines[i]);
                if !text.text.is_empty() {
                    text.push('\n', end);
                }
                for (k, c) in s.char_indices() {
                    text.push(c, at + k);
                }
                end = at + s.len();
                i += 1;
                if i >= n || blank(&lines[i]) || interrupts(&lines[i].text, depth) || table(lines, i, open).is_some() || formula_at(lines, i, &mut none).is_some() {
                    break;
                }
            }
            out.push(Block::Paragraph(inline(&text.end(end), last(i), depth)));
        }
        places.push(Place { from: line.n, to: lines[i.min(n) - 1].n, within });
    }
    out
}

/// The box that the words of an item begin with, and those after it.
fn checked(rest: Line) -> (Option<bool>, Line) {
    for (mark, ticked) in [("[ ]", false), ("[x]", true), ("[X]", true)] {
        if let Some(after) = rest.text.strip_prefix(mark).filter(|a| a.is_empty() || a.starts_with([' ', '\t'])) {
            let gone = rest.text.len() - after.trim_start().len();
            return (Some(ticked), Line { text: after.trim_start().to_owned(), at: rest.at + gone, n: rest.n });
        }
    }
    (None, rest)
}

/// Reads the list that starts at `lines[i]` with `m`, the lines of its items
/// into `places`; where it ends. `none` is what `formula_at` knows of these
/// lines.
fn list(lines: &[Line], mut i: usize, mut m: Marker, open: bool, depth: usize, none: &mut [usize; 2], (out, places): (&mut Vec<Block>, &mut Vec<Place>)) -> usize {
    let n = lines.len();
    let (ordered, start) = (m.ordered, m.number);
    let mut items = vec![];
    loop {
        let first = &lines[i];
        let (check, rest) = checked(Line { text: first.text[m.rest..].trim_end().to_owned(), at: first.at + m.rest, n: first.n });
        let mut content = vec![rest];
        i += 1;
        while i < n {
            let l = &lines[i];
            if blank(l) {
                content.push(Line { text: String::new(), at: l.at, n: l.n });
                i += 1;
                continue;
            }
            let at = indent(&l.text);
            let inner = marker(&l.text, depth + 1);
            if marker(&l.text, depth).is_some_and(|k| k.indent <= m.indent) {
                break;
            }
            let after_blank = content.last().is_some_and(|c| c.text.is_empty());
            if at >= m.content {
                content.push(dedent(l, m.content));
            } else if inner.is_some() {
                content.push(dedent(l, at));
            } else if !after_blank && !interrupts(&l.text, depth) && formula_at(lines, i, none).is_none() {
                let (s, from) = trimmed(l);
                content.push(Line { text: s.to_owned(), at: from, n: l.n });
            } else {
                break;
            }
            i += 1;
        }
        // Blank lines at its end belong to no item.
        while content.len() > 1 && content.last().is_some_and(|c| c.text.is_empty()) {
            content.pop();
            i -= 1;
        }
        let mut within = vec![];
        items.push(Item { check, mark: String::new(), blocks: blocks(&content, open && i >= n, depth + 1, &mut within) });
        places.push(Place { from: first.n, to: lines[i - 1].n, within });
        let mut next = i;
        while next < n && blank(&lines[next]) {
            next += 1;
        }
        match lines.get(next).and_then(|l| marker(&l.text, depth)) {
            Some(k) if k.ordered == ordered && k.indent <= m.indent => {
                i = next;
                m = k;
            }
            _ => break,
        }
    }
    out.push(Block::List { ordered, start, items });
    i
}

/// The words of `text` as one paragraph: its marks within a line are read,
/// and nothing at a line's start makes a list or a heading of it.
pub fn words(text: &str) -> Vec<Span> {
    let mut mapped = Mapped::default();
    for (at, c) in text.char_indices() {
        mapped.push(c, at);
    }
    let mut spans = inline(&mapped.end(text.len()), false, 0);
    spans.iter_mut().filter(|span| span.style & NOTE != 0).for_each(footnotes::as_written);
    spans
}

fn inline(text: &Mapped, open: bool, depth: usize) -> Vec<Span> {
    let c: Vec<char> = text.text.chars().collect();
    let mut out = vec![];
    let code = Code::of(&c);
    let mut reader = Reader { c: &c, at: &text.at, typed: false, brackets: brackets(&c, &code), formulas: formulas(&c, &text.at, &code), code, ends: None, unpaired: [usize::MAX; html::TAGS.len() + 1], uncommented: usize::MAX, out: &mut out };
    reader.spans(0, c.len(), 0, None, open, depth);
    out
}

/// The text as it is, none of its marks read.
fn bare(text: &Mapped) -> Vec<Span> {
    let c: Vec<char> = text.text.chars().collect();
    let mut out = vec![];
    Reader { c: &c, at: &text.at, typed: false, brackets: vec![], formulas: vec![], code: Code::default(), ends: None, unpaired: [0; html::TAGS.len() + 1], uncommented: 0, out: &mut out }.push_all(0, c.len(), 0, None);
    out
}

/// Where the formula in a line that begins at each place ends, 0 where none
/// begins; empty for a text without any. `\(…\)`; and `$…$` or `$$…$$` with
/// no space inside its signs, and nothing beside them that makes one the
/// sign of a price or of a shell's variable.
fn formulas(c: &[char], at: &[usize], code: &Code) -> Vec<usize> {
    if !c.contains(&'$') && !c.windows(2).any(|two| two == ['\\', '(']) {
        return vec![];
    }
    let mut ends = vec![0; c.len()];
    // Up to where no `\)` and no `$` comes any more on the line.
    let mut none = [0; 2];
    let mut i = 0;
    while i < c.len() {
        let end = match c[i] {
            '`' => {
                let n = run_of(c, i, c.len());
                i = code.end(i, c.len()).map_or(i + n, |e| e + n);
                continue;
            }
            '\\' if c.get(i + 1) == Some(&'(') => bracketed(c, i, &mut none[0]),
            '\\' => {
                i += 2;
                continue;
            }
            '$' => signed(c, i, &mut none[1]),
            _ => {
                i += 1;
                continue;
            }
        };
        // One whose source has more than it says, as a `|` in a table has,
        // is no formula, nor is any that begins before that.
        let more = end.and_then(|end| (i + 1..end).rfind(|k| at[*k] != at[k - 1] + c[k - 1].len_utf8()));
        match end {
            Some(end) if more.is_none() => {
                ends[i] = end;
                i = end;
            }
            _ if c[i] == '$' => i += run_of(c, i, c.len()),
            _ => {
                none[0] = none[0].max(more.unwrap_or(0));
                i += 2;
            }
        }
    }
    ends
}

/// How many letters stand for one at `i`: two where a mark takes the other's
/// meaning, but never the line's end.
fn escape(c: &[char], i: usize) -> usize {
    if c[i] == '\\' && c.get(i + 1).is_some_and(|x| *x != '\n') { 2 } else { 1 }
}

/// Where the formula that `\(` at `i` begins ends.
fn bracketed(c: &[char], i: usize, none: &mut usize) -> Option<usize> {
    if i < *none {
        return None;
    }
    let mut j = i + 2;
    while j < c.len() && c[j] != '\n' {
        if c[j] == '\\' && c.get(j + 1) == Some(&')') {
            return c[i + 2..j].iter().any(|x| !x.is_whitespace()).then_some(j + 2);
        }
        j += escape(c, j);
    }
    *none = j;
    None
}

/// Where the formula that the one or two `$` at `i` begin ends: at the very
/// next of these signs, or it is none.
fn signed(c: &[char], i: usize, none: &mut usize) -> Option<usize> {
    let n = run_of(c, i, c.len());
    if i < *none || n > 2 || (i > 0 && c[i - 1].is_ascii_alphanumeric()) || c.get(i + n).is_none_or(|x| x.is_whitespace()) {
        return None;
    }
    let mut j = i + n;
    while j < c.len() && !matches!(c[j], '$' | '`' | '\n') {
        j += escape(c, j);
    }
    if j >= c.len() || c[j] != '$' {
        *none = j.min(c.len());
        return None;
    }
    let end = j + n;
    // "$5-$10", "$HOME/bin:$PATH", "${a}${b}"; but the "$n$th" of many.
    let word: String = c[end.min(c.len())..].iter().take(3).take_while(|x| x.is_ascii_alphanumeric()).collect();
    let follows = matches!(word.as_str(), "" | "th" | "st" | "nd" | "rd" | "s") && !c.get(end).is_some_and(|x| "_{(".contains(*x));
    (run_of(c, j, c.len()) == n && !c[j - 1].is_whitespace() && follows).then_some(end)
}

/// Where each `[` closes, its code spans and escapes skipped.
fn brackets(c: &[char], code: &Code) -> Vec<usize> {
    let mut close = vec![usize::MAX; c.len()];
    let mut open = vec![];
    let mut j = 0;
    while j < c.len() {
        match c[j] {
            '\\' => j += 1,
            '`' => {
                let m = run_of(c, j, c.len());
                j = code.end(j, c.len()).map_or(j + m - 1, |e| e + m - 1);
            }
            '[' => open.push(j),
            ']' => {
                if let Some(o) = open.pop() {
                    close[o] = j;
                }
            }
            _ => {}
        }
        j += 1;
    }
    close
}

fn run_of(c: &[char], at: usize, to: usize) -> usize {
    c[at..to].iter().take_while(|x| **x == c[at]).count()
}

/// Where the code that begins at each backtick closes, at the next run of as
/// many: found once for a whole text, so that one of many that close nothing
/// reads in a time in step with its length.
#[derive(Default)]
struct Code(Vec<usize>);

impl Code {
    fn of(c: &[char]) -> Code {
        let mut close = vec![usize::MAX; if c.contains(&'`') { c.len() } else { 0 }];
        // The next run of each length.
        let mut next = HashMap::new();
        let mut from = c.len();
        while let Some(last) = c[..from].iter().rposition(|x| *x == '`') {
            from = c[..last].iter().rposition(|x| *x != '`').map_or(0, |k| k + 1);
            // A backslash takes the first of a run: the others begin one.
            for (at, end) in close.iter_mut().enumerate().take(last + 1).skip(from) {
                *end = next.get(&(last + 1 - at)).copied().unwrap_or(usize::MAX);
            }
            next.insert(last + 1 - from, from);
        }
        Code(close)
    }

    /// Where the code span that opens at `at` closes, before `to`.
    fn end(&self, at: usize, to: usize) -> Option<usize> {
        Some(self.0[at]).filter(|end| *end < to)
    }
}

/// Whether the run of `n` marks at `j` may close an emphasis: one of those
/// that do not within a word (`apart`) only at the end of one.
fn can_close(c: &[char], j: usize, n: usize, apart: bool) -> bool {
    !c[j - 1].is_whitespace() && (!apart || c.get(j + n).is_none_or(|x| !x.is_alphanumeric()))
}

struct Reader<'a> {
    c: &'a [char],
    /// A line that a person typed, not an agent's text.
    typed: bool,
    /// From where on none of the pairs ends any more, a link's the last.
    unpaired: [usize; html::TAGS.len() + 1],
    uncommented: usize,
    at: &'a [usize],
    brackets: Vec<usize>,
    formulas: Vec<usize>,
    code: Code,
    ends: Option<Ends>,
    out: &'a mut Vec<Span>,
}

/// Where the parts of a link that starts at each place end, found once
/// for a whole paragraph, so that a text of many brackets reads in a time
/// in step with its length.
struct Ends {
    /// The end of a target written bare: a space, or a `)` it did not open.
    target: Vec<usize>,
    /// The first `>` or line break.
    angle: Vec<usize>,
    /// The first that is no space.
    written: Vec<usize>,
    /// The next `"`, `'` and `)`.
    quotes: [Vec<usize>; 3],
}

impl Ends {
    fn of(c: &[char]) -> Ends {
        let n = c.len();
        let mut target = vec![n; n + 1];
        let mut s = 0;
        while s < n {
            if c[s].is_whitespace() {
                target[s] = s;
                s += 1;
                continue;
            }
            let mut e = s;
            while e < n && !c[e].is_whitespace() {
                e += 1;
            }
            // How deep in parentheses each place is, escaped ones left out;
            // a target ends where it first falls below where it began.
            let mut depth = vec![0i64; e - s + 1];
            let mut escaped = false;
            for k in s..e {
                let step = match c[k] {
                    _ if escaped => 0,
                    '(' => 1,
                    ')' => -1,
                    _ => 0,
                };
                escaped = !escaped && c[k] == '\\' && c.get(k + 1).is_some_and(char::is_ascii_punctuation);
                depth[k - s + 1] = depth[k - s] + step;
            }
            let mut lower: Vec<usize> = vec![];
            for k in (0..=e - s).rev() {
                while lower.last().is_some_and(|&l| depth[l] >= depth[k]) {
                    lower.pop();
                }
                if k < e - s {
                    target[s + k] = lower.last().map_or(e, |&l| s + l - 1);
                }
                lower.push(k);
            }
            s = e;
        }
        let next = |wanted: &dyn Fn(char) -> bool| {
            let mut out = vec![n; n + 1];
            for k in (0..n).rev() {
                out[k] = if wanted(c[k]) { k } else { out[k + 1] };
            }
            out
        };
        Ends {
            target,
            angle: next(&|x| x == '>' || x == '\n'),
            written: next(&|x| x != ' '),
            quotes: [next(&|x| x == '"'), next(&|x| x == '\''), next(&|x| x == ')')],
        }
    }

    fn next(&self, quote: char, from: usize) -> usize {
        let which = match quote {
            '"' => 0,
            '\'' => 1,
            _ => 2,
        };
        self.quotes[which][from.min(self.target.len() - 1)]
    }
}

/// What one reading of the stretch of spans that begins at `from` has
/// learnt, by mark and count: openers that found no closer, from where on,
/// and at which letters a search for just as many marks has come by.
#[derive(Default)]
struct Learnt {
    from: usize,
    unclosed: [[usize; 3]; 3],
    passed: Vec<u16>,
}

impl Reader<'_> {
    fn push(&mut self, k: usize, style: Flags, link: Option<&str>) {
        let (ch, src) = (self.c[k], self.at[k]);
        let end = self.at[k + 1].max(src);
        match self.out.last_mut() {
            Some(last) if last.style == style && last.link.as_deref() == link && last.goes_on(src) => {
                last.text.push(ch);
                last.end = end;
            }
            _ => self.out.push(Span { text: ch.to_string(), style, link: link.map(str::to_owned), src, end, drawn: None }),
        }
    }

    fn push_all(&mut self, from: usize, to: usize, style: Flags, link: Option<&str>) {
        for k in from..to {
            self.push(k, style, link);
        }
    }

    /// Where the emphasis that opens at `at` with `n` marks closes: first a
    /// run of exactly `n`, else the end of a longer one, whose last marks
    /// it takes.
    fn closer(&self, learnt: &mut Learnt, at: usize, n: usize, to: usize) -> Option<usize> {
        let c = self.c;
        let kind = match c[at] {
            '*' => 0,
            '_' => 1,
            _ => 2,
        };
        let gave_up = learnt.unclosed[kind][n - 1];
        if gave_up != 0 && at >= gave_up - 1 {
            return None;
        }
        let bit = 1 << (3 * kind + n - 1);
        learnt.passed.resize(to - learnt.from, 0);
        for exact in [true, false] {
            let mut j = at + n;
            while j < to {
                if exact {
                    // One that came by here found none, else it would have
                    // taken all up to there.
                    let passed = &mut learnt.passed[j - learnt.from];
                    if *passed & bit != 0 {
                        break;
                    }
                    *passed |= bit;
                }
                match c[j] {
                    '\\' | '$' if self.formula(j, to).is_some() => j = self.formula(j, to).unwrap(),
                    '\\' => j += 2,
                    '`' => {
                        let m = run_of(c, j, to);
                        j = self.code.end(j, to).map_or(j + m, |e| e + m);
                    }
                    x if x == c[at] => {
                        let m = run_of(c, j, to);
                        if (if exact { m == n } else { m > n }) && can_close(c, j, m, self.typed || c[j] == '_') {
                            return Some(j + m - n);
                        }
                        j += m;
                    }
                    _ => j += 1,
                }
            }
        }
        learnt.unclosed[kind][n - 1] = at + 1;
        None
    }

    /// A link's label and target at `at` (`[`): where its label ends, its
    /// target, and where the whole ends.
    fn link_at(&mut self, at: usize, to: usize) -> Option<(usize, String, usize)> {
        let c = self.c;
        let close = self.brackets[at];
        if close >= to || close + 1 >= to || c[close + 1] != '(' {
            return None;
        }
        let ends = self.ends.get_or_insert_with(|| Ends::of(c));
        let written = |at: usize| ends.written[at.min(c.len())].min(to);
        let mut j = written(close + 2);
        let (from, upto, escapes) = if c.get(j) == Some(&'<') {
            let k = ends.angle[j + 1];
            if k >= to || c[k] == '\n' {
                return None;
            }
            (j + 1, k, false)
        } else {
            (j, ends.target[j].min(to), true)
        };
        j = written(upto + usize::from(!escapes));
        if j < to && matches!(c[j], '"' | '\'' | '(') {
            let quote = if c[j] == '(' { ')' } else { c[j] };
            j = written(ends.next(quote, j + 1) + 1);
        }
        if !(j < to && c[j] == ')') {
            return None;
        }
        let mut target = String::new();
        let mut k = from;
        while k < upto {
            if escapes && c[k] == '\\' && c.get(k + 1).is_some_and(char::is_ascii_punctuation) {
                k += 1;
            }
            target.push(c[k]);
            k += 1;
        }
        Some((close, target, j + 1))
    }

    /// A bare `http://` or `https://` address at `at`, and where it ends.
    fn bare(&self, at: usize, to: usize) -> Option<usize> {
        let c = self.c;
        let starts = |p: &str| p.chars().enumerate().all(|(k, x)| at + k < to && c[at + k] == x);
        if (at > 0 && c[at - 1].is_alphanumeric()) || !(starts("http://") || starts("https://")) {
            return None;
        }
        let mut end = at;
        let (mut opened, mut shut) = (0, 0);
        while end < to && !c[end].is_whitespace() && c[end] != '<' {
            opened += usize::from(c[end] == '(');
            shut += usize::from(c[end] == ')');
            end += 1;
        }
        loop {
            let x = c[end - 1];
            if ".,:;!?'\"*_~".contains(x) || (x == ')' && shut > opened) {
                shut -= usize::from(x == ')');
                end -= 1;
            } else {
                break;
            }
        }
        let scheme = if starts("https://") { 8 } else { 7 };
        (end > at + scheme).then_some(end)
    }

    /// A whole path to a file standing as it is at `at`, `/…/name.ext` or
    /// `~/…/name.ext`, and where it ends: a link to that file (0.31).
    fn path(&self, at: usize, to: usize) -> Option<usize> {
        let c = self.c;
        if at > 0 && !(c[at - 1].is_whitespace() || "\"'(“[`".contains(c[at - 1])) {
            return None;
        }
        let from = if c[at] == '~' {
            (c.get(at + 1) == Some(&'/')).then_some(at + 2)?
        } else {
            (c.get(at + 1) != Some(&'/')).then_some(at + 1)?
        };
        let mut end = from;
        while end < to && !c[end].is_whitespace() && !"\"'<>()[]`“”".contains(c[end]) {
            end += 1;
        }
        while end > from && ".,:;!?*_".contains(c[end - 1]) {
            end -= 1;
        }
        let path: String = c[at..end].iter().collect();
        let name = path.rsplit('/').next()?;
        let (stem, extension) = name.rsplit_once('.')?;
        let fits = path[1..].contains('/') && !stem.is_empty() && (1..=8).contains(&extension.len()) && extension.chars().all(|x| x.is_ascii_alphanumeric());
        fits.then_some(end)
    }

    /// Where the name of a note ends that stands at `at` in the words, as
    /// `[^1]`: a link of that name is one.
    fn note(&mut self, at: usize, to: usize) -> Option<usize> {
        let c = self.c;
        let close = self.brackets[at];
        let named = !self.typed && c.get(at + 1) == Some(&'^') && close < to && footnotes::is_name(&c[at + 2..close]);
        (named && self.link_at(at, to).is_none()).then(|| close + 1)
    }

    /// Where the formula at `at` ends.
    fn formula(&self, at: usize, to: usize) -> Option<usize> {
        self.formulas.get(at).copied().filter(|end| *end > 0 && *end <= to)
    }

    /// The HTML at a `<`. In a text that streams (`open`) one that has not
    /// ended yet goes to its end. No link is read in one: `linked`.
    fn tag(&mut self, at: usize, to: usize, open: bool, linked: bool) -> Option<html::Tag> {
        let c = self.c;
        if ["br", "br/", "br /"].iter().any(|name| html::named_at(c, at + 1, to, name)) {
            let end = (at..to).find(|k| c[*k] == '>')? + 1;
            // The line it ends in the source, too, is the same end.
            let after = (end..to).find(|k| c[*k] != ' ').unwrap_or(to);
            return Some(html::Tag::Break(after + usize::from(after < to && c[after] == '\n')));
        }
        if c[at..to].starts_with(&['<', '!', '-', '-']) {
            let found = (at + 4 < self.uncommented).then(|| c[at + 4..to].windows(3).position(|w| w == ['-', '-', '>'])).flatten();
            if found.is_none() {
                self.uncommented = self.uncommented.min(at);
            }
            return found.map(|k| html::Tag::Comment(at + 4 + k + 3)).or(open.then_some(html::Tag::Comment(to)));
        }
        if let Some((said, end)) = html::attributes(c, at, to, "img") {
            let part = |name: &str| said.iter().find(|(one, _)| one == name).map(|(_, value)| value.clone()).filter(|value| !value.is_empty());
            return Some(html::Tag::Picture(part("alt").unwrap_or(at..at), part("src")?, end));
        }
        if !linked && let Some((said, from)) = html::attributes(c, at, to, "a") {
            let target = said.iter().find(|(one, _)| one == "href").map(|(_, value)| html::value(c, value)).filter(|target| !target.is_empty())?;
            return match self.pair(from, to, "a", html::TAGS.len()) {
                Some(close) => Some(html::Tag::Link(from, close, target, close + 4)),
                None => open.then_some(html::Tag::Link(from, to, target, to)),
            };
        }
        let kind = html::TAGS.iter().position(|(name, _)| html::named_at(c, at + 1, to, name))?;
        let (name, style) = html::TAGS[kind];
        let from = at + 1 + name.len() + 1;
        match self.pair(from, to, name, kind) {
            Some(close) => Some(html::Tag::Pair(from, close, style, close + 2 + name.len() + 1)),
            None => open.then_some(html::Tag::Pair(from, to, style, to)),
        }
    }

    /// Where the first `</name>` from `from` on begins.
    fn pair(&mut self, from: usize, to: usize, name: &str, kind: usize) -> Option<usize> {
        let c = self.c;
        let close = (from..to.min(self.unpaired[kind])).find(|k| c[*k] == '<' && c.get(k + 1) == Some(&'/') && html::named_at(c, k + 2, to, name));
        if close.is_none() {
            self.unpaired[kind] = self.unpaired[kind].min(from);
        }
        close
    }

    /// `<scheme:…>`, and where it ends.
    fn autolink(&self, at: usize, to: usize) -> Option<usize> {
        let c = self.c;
        let mut j = at + 1;
        let scheme = c[j.min(to)..to].iter().take(33).take_while(|x| x.is_ascii_alphanumeric() || matches!(x, '+' | '.' | '-')).count();
        if !(2..=32).contains(&scheme) || !c[j].is_ascii_alphabetic() || c.get(j + scheme) != Some(&':') {
            return None;
        }
        j += scheme;
        while j < to && c[j] != '>' {
            if c[j].is_whitespace() || c[j] == '<' {
                return None;
            }
            j += 1;
        }
        (j < to).then_some(j + 1)
    }

    fn spans(&mut self, from: usize, to: usize, style: Flags, link: Option<&str>, open: bool, depth: usize) {
        let c = self.c;
        let mut learnt = Learnt { from, ..Learnt::default() };
        let deep = depth >= DEPTH;
        // In a text that streams, the first `]` after each place.
        let mut next_close: Option<Vec<usize>> = None;
        let mut i = from;
        while i < to {
            let x = c[i];
            match x {
                '\\' | '$' if !deep && link.is_none() && self.formula(i, to).is_some() => {
                    let end = self.formula(i, to).unwrap();
                    // One of its own, also right after another.
                    let text = c[i..end].iter().collect();
                    self.out.push(Span { text, style: style | FORMULA, src: self.at[i], end: self.at[end - 1] + 1, ..Span::default() });
                    i = end;
                }
                '\\' if !self.typed && i + 1 < to && (c[i + 1].is_ascii_punctuation() || c[i + 1] == '\n') => {
                    self.push(i + 1, style, link);
                    i += 2;
                }
                '`' => {
                    let n = run_of(c, i, to);
                    match self.code.end(i, to) {
                        Some(e) => {
                            let (mut a, mut b) = (i + n, e);
                            let inside = &c[a..b];
                            if inside.len() > 2 && inside[0] == ' ' && inside[inside.len() - 1] == ' ' && inside.iter().any(|y| *y != ' ' && *y != '\n') {
                                (a, b) = (a + 1, b - 1);
                            }
                            // A whole path to a file in backticks leads to it
                            // (0.31).
                            let whole: String = c[a..b].iter().collect();
                            let named = (link.is_none() && !deep && (whole.starts_with("~/") || whole.starts_with('/') || whole.starts_with("file:///")) && self.path(a, b).is_some_and(|end| end == b)).then_some(whole);
                            let link = named.as_deref().or(link);
                            for (k, &ch) in c.iter().enumerate().take(b).skip(a) {
                                if ch == '\n' {
                                    let at = self.at[k];
                                    let end = self.at[k + 1].max(at);
                                    match self.out.last_mut() {
                                        Some(last) if last.style == style | CODE && last.link.as_deref() == link && last.goes_on(at) => {
                                            last.text.push(' ');
                                            last.end = end;
                                        }
                                        _ => self.out.push(Span { text: " ".into(), style: style | CODE, link: link.map(str::to_owned), src: at, end, drawn: None }),
                                    }
                                } else {
                                    self.push(k, style | CODE, link);
                                }
                            }
                            i = e + n;
                        }
                        None if open => {
                            self.push_all(i + n, to, style | CODE, link);
                            i = to;
                        }
                        None => {
                            self.push_all(i, i + n, style, link);
                            i += n;
                        }
                    }
                }
                '[' if !deep && link.is_none() && self.note(i, to).is_some() => {
                    let end = self.note(i, to).unwrap();
                    let name: String = c[i + 2..end - 1].iter().collect();
                    let link = Some(format!("{}{name}", footnotes::TO));
                    self.out.push(Span { text: name, style: style | NOTE, link, src: self.at[i + 2], end: self.at[end - 1], drawn: None });
                    i = end;
                }
                // One that is being written.
                '[' if !deep && open && link.is_none() && c.get(i + 1) == Some(&'^') && (i + 2 == to || footnotes::is_name(&c[i + 2..to])) => i = to,
                // What follows a word right away is code, in what one typed.
                '[' | '!' if self.typed && i > 0 && (c[i - 1].is_alphanumeric() || "_)]".contains(c[i - 1])) => {
                    self.push(i, style, link);
                    i += 1;
                }
                '[' | '!' if !deep && link.is_none() && (x == '[' || i + 1 < to && c[i + 1] == '[') => {
                    let image = x == '!';
                    let at = i + usize::from(image);
                    if let Some((close, target, end)) = self.link_at(at, to) {
                        if image {
                            let (words, till) = (self.out.len(), self.at[end - 1] + 1);
                            if close > at + 1 {
                                self.push_all(at + 1, close, style | PICTURE, Some(&target));
                            } else {
                                // The target itself stands for a picture without words.
                                let src = self.at[close + 2];
                                self.out.push(Span { text: target.clone(), style: style | PICTURE, link: Some(target.clone()), src, end: till, drawn: None });
                            }
                            if let Some(last) = self.out[words..].last_mut() {
                                last.end = till;
                            }
                        } else {
                            self.spans(at + 1, close, style, Some(&target), false, depth + 1);
                        }
                        i = end;
                    } else if open && !image && (i == 0 || !c[i - 1].is_alphanumeric()) && {
                        let next = next_close.get_or_insert_with(|| {
                            let mut next = vec![to; to - from + 1];
                            for k in (from..to).rev() {
                                next[k - from] = if c[k] == ']' { k } else { next[k - from + 1] };
                            }
                            next
                        });
                        let close = next[i + 1 - from];
                        close >= to.saturating_sub(1) || c[close + 1] == '(' && self.ends.get_or_insert_with(|| Ends::of(c)).next(')', close + 1) >= to
                    } {
                        let close = next_close.as_ref().map_or(to, |n| n[i + 1 - from]);
                        self.spans(i + 1, close, style, Some(""), close == to, depth + 1);
                        i = to;
                    } else {
                        self.push(i, style, link);
                        i += 1;
                    }
                }
                '<' if !deep && link.is_none() && self.autolink(i, to).is_some() && (!self.typed || self.bare(i + 1, to).is_some()) => {
                    let end = self.autolink(i, to).unwrap();
                    let target: String = c[i + 1..end - 1].iter().collect();
                    self.push_all(i + 1, end - 1, style, Some(&target));
                    i = end;
                }
                '<' if !deep && open && html::half(c, i, to) => i = to,
                '<' if !deep && !self.typed => match self.tag(i, to, open, link.is_some()) {
                    Some(html::Tag::Break(end)) => {
                        self.out.push(Span { text: "\n".into(), style, link: link.map(str::to_owned), src: self.at[i], end: self.at[end - 1] + 1, drawn: None });
                        i = end;
                    }
                    Some(html::Tag::Comment(end)) => i = end,
                    Some(html::Tag::Pair(a, b, look, end)) => {
                        self.spans(a, b, style | look, link, open && b == to, depth + 1);
                        i = end;
                    }
                    Some(html::Tag::Link(a, b, target, end)) => {
                        self.spans(a, b, style, Some(&target), open && b == to, depth + 1);
                        i = end;
                    }
                    Some(html::Tag::Picture(words, source, end)) => {
                        let target = html::value(c, &source);
                        let shown = if words.is_empty() { source } else { words };
                        let from = self.out.len();
                        // In a link it is the words of that.
                        self.push_all(shown.start, shown.end, if link.is_some() { style } else { style | PICTURE }, link.or(Some(&target)));
                        if let Some(last) = self.out[from..].last_mut().filter(|_| link.is_none()) {
                            last.end = self.at[end - 1] + 1;
                        }
                        i = end;
                    }
                    None => {
                        self.push(i, style, link);
                        i += 1;
                    }
                },
                '/' | '~' if !deep && link.is_none() && self.path(i, to).is_some() => {
                    let end = self.path(i, to).unwrap();
                    let target: String = c[i..end].iter().collect();
                    self.push_all(i, end, style, Some(&target));
                    i = end;
                }
                'h' if !deep && link.is_none() && self.bare(i, to).is_some() => {
                    let end = self.bare(i, to).unwrap();
                    let target: String = c[i..end].iter().collect();
                    self.push_all(i, end, style, Some(&target));
                    i = end;
                }
                '*' | '_' | '~' => {
                    let n = run_of(c, i, to);
                    let flag = match (x, n) {
                        _ if deep || self.typed && x == '_' => 0,
                        ('~', 2) => STRIKE,
                        ('~', _) => 0,
                        (_, 1) => ITALIC,
                        (_, 2) => BOLD,
                        (_, 3) => BOLD | ITALIC,
                        _ => 0,
                    };
                    let opens = flag != 0
                        && i + n < to
                        && !c[i + n].is_whitespace()
                        && (x != '_' && !self.typed || i == 0 || !c[i - 1].is_alphanumeric());
                    if open && i + n == to {
                        // A mark at the very end of a text that streams is
                        // most likely the start of an emphasis.
                        i = to;
                    } else if let Some(j) = opens.then(|| self.closer(&mut learnt, i, n, to)).flatten() {
                        self.spans(i + n, j, style | flag, link, false, depth + 1);
                        i = j + n;
                    } else if opens && open {
                        self.spans(i + n, to, style | flag, link, true, depth + 1);
                        i = to;
                    } else {
                        self.push_all(i, i + n, style, link);
                        i += n;
                    }
                }
                _ => {
                    self.push(i, style, link);
                    i += 1;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chat::js::J;
    use std::time::Duration;

    /// Neighbours of one style and link are one span in the shared cases,
    /// wherever their source lies. A formula is always one of its own.
    fn spans(s: &[Span]) -> J {
        let mut merged: Vec<&Span> = vec![];
        let mut texts: Vec<String> = vec![];
        for span in s {
            match merged.last() {
                Some(last) if last.style == span.style && last.link == span.link && span.style & FORMULA == 0 => texts.last_mut().unwrap().push_str(&span.text),
                _ => {
                    merged.push(span);
                    texts.push(span.text.clone());
                }
            }
        }
        J::Arr(
            merged
                .iter()
                .zip(texts)
                .map(|(s, text)| {
                    let mut j = J::obj().with("text", text);
                    for (flag, name) in [(BOLD, "bold"), (ITALIC, "italic"), (STRIKE, "strike"), (CODE, "code"), (UNDER, "under"), (SUB, "sub"), (SUP, "sup"), (MARK, "mark"), (SMALL, "small"), (NOTE, "note")] {
                        if s.style & flag != 0 {
                            j.set(name, true);
                        }
                    }
                    if s.style & FORMULA != 0 {
                        j.set("formula", formula(&s.text));
                    }
                    if let Some(link) = s.link.as_ref().filter(|_| s.style & NOTE == 0) {
                        j.set("link", link.as_str());
                    }
                    j
                })
                .collect(),
        )
    }

    fn block(b: &Block) -> J {
        match b {
            Block::Paragraph(s) => J::obj().with("kind", "paragraph").with("spans", spans(s)),
            Block::Heading(level, s) => {
                J::obj().with("kind", "heading").with("level", f64::from(*level)).with("spans", spans(s))
            }
            Block::Code { lang, text, open, .. } => {
                let j = J::obj().with("kind", "code").with("lang", lang.as_str()).with("text", text.as_str());
                if *open { j.with("open", true) } else { j }
            }
            Block::Formula { text, .. } => J::obj().with("kind", "formula").with("text", text.as_str()),
            Block::Quote(inner) => J::obj().with("kind", "quote").with("blocks", J::Arr(inner.iter().map(block).collect())),
            Block::Callout { kind, blocks } => J::obj().with("kind", "callout").with("of", kind.word().to_lowercase()).with("blocks", J::Arr(blocks.iter().map(block).collect())),
            Block::Folded { title, blocks, open, .. } => {
                let mut j = J::obj().with("kind", "folded");
                if !title.is_empty() {
                    j.set("title", spans(title));
                }
                if *open {
                    j.set("open", true);
                }
                j.with("blocks", J::Arr(blocks.iter().map(block).collect()))
            }
            Block::List { ordered, start, items } => {
                let mut j = J::obj().with("kind", "list").with("ordered", *ordered);
                if *ordered {
                    j.set("start", f64::from(*start));
                }
                let items = items.iter().map(|item| {
                    let mut i = J::obj();
                    if let Some(check) = item.check {
                        i.set("check", check);
                    }
                    if !item.mark.is_empty() {
                        i.set("mark", item.mark.as_str());
                    }
                    i.with("blocks", J::Arr(item.blocks.iter().map(block).collect()))
                });
                j.with("items", J::Arr(items.collect()))
            }
            Block::Notes(notes) => {
                let notes = notes.iter().map(|note| J::obj().with("name", note.name.as_str()).with("blocks", J::Arr(note.blocks.iter().map(block).collect())));
                J::obj().with("kind", "notes").with("notes", J::Arr(notes.collect()))
            }
            Block::Rule => J::obj().with("kind", "rule"),
            Block::Page(shown) => J::obj().with("kind", "page").with("title", shown.title.as_str()),
            Block::Pictures(all) => J::obj().with("kind", "pictures").with("n", all.len()),
            Block::Table { align, head, rows } => {
                let align = align.iter().map(|a| {
                    J::from(match a {
                        Align::None => "none",
                        Align::Left => "left",
                        Align::Center => "center",
                        Align::Right => "right",
                    })
                });
                J::obj()
                    .with("kind", "table")
                    .with("align", J::Arr(align.collect()))
                    .with("head", J::Arr(head.iter().map(|c| spans(c)).collect()))
                    .with("rows", J::Arr(rows.iter().map(|r| J::Arr(r.iter().map(|c| spans(c)).collect())).collect()))
            }
        }
    }

    fn cases() -> J {
        J::parse(include_str!("../../../tests/markdown/cases.json")).expect("cases.json is JSON")
    }

    /// Each platform's tests read the same file: what a text gives.
    #[test]
    fn every_shared_case_gives_its_blocks() {
        let cases = cases();
        let mut failed = vec![];
        for (list, case) in ["cases", "drawn", "more", "typed"].into_iter().flat_map(|list| cases.arr(list).iter().map(move |case| (list, case))) {
            let (name, md) = (case.str("name").unwrap(), case.str("md").unwrap());
            let mut got: Vec<J> = if list == "typed" { typed(md, 0) } else { parse(md, case.flag("open")) }.iter().map(block).collect();
            if list == "cases" {
                got.iter_mut().for_each(|b| drop(b.remove("open")));
            }
            let (got, want) = (J::Arr(got), case.get("blocks").unwrap());
            if &got != want {
                failed.push(format!("{name}\n  want {}\n  got  {}", want.text(), got.text()));
            }
        }
        assert!(cases.arr("cases").len() > 90 && cases.arr("drawn").len() > 30 && cases.arr("more").len() > 30 && cases.arr("typed").len() > 15);
        assert!(failed.is_empty(), "{}", failed.join("\n"));
    }

    /// The lines of a block as the shared cases write them, from 1.
    fn lines(block: &Block, place: &Place) -> J {
        let all = |blocks: &[Block], places: &[Place]| {
            assert_eq!(blocks.len(), places.len());
            J::Arr(blocks.iter().zip(places).map(|(block, place)| lines(block, place)).collect())
        };
        let of = |place: &Place| J::obj().with("from", place.from + 1).with("to", place.to + 1);
        match block {
            Block::Quote(inner) | Block::Callout { blocks: inner, .. } | Block::Folded { blocks: inner, .. } => of(place).with("blocks", all(inner, &place.within)),
            Block::List { items, .. } => {
                assert_eq!(items.len(), place.within.len());
                let items = items.iter().zip(&place.within).map(|(item, place)| of(place).with("blocks", all(&item.blocks, &place.within)));
                of(place).with("items", J::Arr(items.collect()))
            }
            Block::Notes(notes) => {
                assert_eq!(notes.len(), place.within.len());
                let notes = notes.iter().zip(&place.within).map(|(note, place)| of(place).with("blocks", all(&note.blocks, &place.within)));
                of(place).with("notes", J::Arr(notes.collect()))
            }
            _ => of(place),
        }
    }

    #[test]
    fn every_shared_case_says_on_which_lines_a_block_was_written() {
        let cases = cases();
        assert!(cases.arr("lines").len() > 12);
        for case in cases.arr("lines").iter().chain(cases.arr("more").iter().filter(|case| case.get("lines").is_some())) {
            let (blocks, places) = placed(case.str("md").unwrap(), false);
            assert_eq!(blocks.len(), places.len());
            let got = J::Arr(blocks.iter().zip(&places).map(|(block, place)| lines(block, place)).collect());
            assert_eq!(&got, case.get("lines").unwrap(), "{}", case.str("name").unwrap());
        }
    }

    /// Every span's text is found, in order, in the source from where it
    /// says to where it ends: the source may have more, as an escape's
    /// backslash or the marks of a quote on the line after a break.
    fn sourced(blocks: &[Block], source: &str) {
        let check = |spans: &[Span]| {
            for s in spans {
                assert!(s.src <= s.end && s.end <= source.len(), "{s:?} in {source:?}");
                if s.link.as_deref() == Some(s.text.as_str()) && source[s.src..s.end] != s.text {
                    continue;
                }
                let mut slice = source[s.src..s.end].chars();
                for c in s.text.chars().filter(|c| !c.is_whitespace()) {
                    assert!(slice.any(|d| d == c), "{c:?} of {s:?} in {source:?}");
                }
            }
        };
        for b in blocks {
            match b {
                Block::Paragraph(s) | Block::Heading(_, s) | Block::Formula { written: s, .. } => check(s),
                Block::Quote(inner) | Block::Callout { blocks: inner, .. } => sourced(inner, source),
                Block::Folded { at, title, blocks, .. } => {
                    assert!(source[*at..].to_ascii_lowercase().starts_with("<details"), "{at} in {source:?}");
                    check(title);
                    sourced(blocks, source);
                }
                Block::List { items, .. } => items.iter().for_each(|i| sourced(&i.blocks, source)),
                Block::Notes(notes) => {
                    for note in notes {
                        assert!(source[note.at..].starts_with(&note.name) && source[..note.at].ends_with("[^") && note.end >= note.at, "{note:?} in {source:?}");
                        sourced(&note.blocks, source);
                    }
                }
                Block::Table { head, rows, .. } => {
                    head.iter().for_each(|c| check(c));
                    rows.iter().flatten().for_each(|c| check(c));
                }
                Block::Code { text, lines, .. } => {
                    for (line, at) in text.split('\n').zip(lines) {
                        assert!(source[*at..].trim_start().starts_with(line.trim_start()), "{line:?} at {at} in {source:?}");
                    }
                }
                Block::Rule | Block::Page(_) | Block::Pictures(_) => {}
            }
        }
    }

    #[test]
    fn every_span_knows_where_it_was_written() {
        let cases = cases();
        for case in ["cases", "drawn", "more"].into_iter().flat_map(|list| cases.arr(list)) {
            let md = case.str("md").unwrap();
            sourced(&parse(md, case.flag("open")), md);
        }
        for case in ["cases", "drawn", "more", "typed"].into_iter().flat_map(|list| cases.arr(list)) {
            let md = case.str("md").unwrap();
            sourced(&typed(md, 0), md);
            // Also of what follows a quote of the message.
            let quoted = format!("> Orbit\n\n{md}");
            sourced(&typed(&quoted, 9), &quoted);
        }
    }

    /// Nothing one typed is left out of one's message but what says how it
    /// looks: each letter and figure is there, once.
    #[test]
    fn a_message_has_all_that_was_typed() {
        fn read(blocks: &[Block], out: &mut String) {
            let spans = |spans: &[Span], out: &mut String| spans.iter().for_each(|span| out.push_str(&span.text));
            for block in blocks {
                match block {
                    Block::Paragraph(s) | Block::Heading(_, s) => spans(s, out),
                    Block::Code { text, .. } => out.push_str(text),
                    Block::Quote(inner) => read(inner, out),
                    Block::List { ordered, start, items } => {
                        for (k, item) in items.iter().enumerate() {
                            if item.mark.is_empty() && *ordered {
                                out.push_str(&(*start as usize + k).to_string());
                            }
                            out.push_str(&item.mark);
                            out.push_str(if item.check == Some(true) { "x" } else { "" });
                            read(&item.blocks, out);
                        }
                    }
                    Block::Rule => {}
                    Block::Table { head, rows, .. } => std::iter::once(head).chain(rows).flatten().for_each(|cell| spans(cell, out)),
                    Block::Formula { .. } | Block::Callout { .. } | Block::Folded { .. } | Block::Notes(_) | Block::Page(_) | Block::Pictures(_) => panic!("no person types {block:?}"),
                }
            }
        }
        // A box that is ticked is drawn, whether with a small x or a large one.
        let letters = |text: &str| text.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect::<String>();
        let (cases, mut whole) = (cases(), 0);
        for case in ["cases", "drawn", "more", "typed"].into_iter().flat_map(|list| cases.arr(list)) {
            let md = case.str("md").unwrap();
            let mut shown = String::new();
            read(&typed(md, 0), &mut shown);
            // Where a link leads to and what a fence is of are not among its
            // words.
            if !md.contains("](") && !md.contains("```") && !md.contains("~~~") {
                assert_eq!(letters(&shown), letters(md), "{}", case.str("name").unwrap());
                whole += 1;
            }
        }
        assert!(whole > 80, "{whole}");
    }

    /// A text that streams is read at every length it has on its way, and
    /// so is every text of the long script.
    #[test]
    fn every_beginning_of_a_text_reads() {
        let cases = cases();
        let mut texts: Vec<String> = ["cases", "drawn", "more", "typed"].into_iter().flat_map(|list| cases.arr(list)).map(|c| c.str("md").unwrap().to_owned()).collect();
        for line in include_str!("../../../tests/chat/play/long.jsonl").lines() {
            let line = J::parse(line).unwrap();
            for item in line.arr("set") {
                if let Some(text) = item.str("text") {
                    texts.push(text.to_owned());
                }
            }
        }
        for text in &texts {
            let step = (text.len() / 400).max(1);
            for (k, _) in text.char_indices().step_by(step) {
                for open in [true, false] {
                    sourced(&parse(&text[..k], open), &text[..k]);
                }
                sourced(&typed(&text[..k], 0), &text[..k]);
            }
            parse(text, false);
        }
    }

    /// Rows are as long as their table's head: those that would be given
    /// more cells than any table needs are text.
    #[test]
    fn rows_much_too_short_for_their_table_are_text() {
        let blocks = parse(&("|a".repeat(1_000) + "\n" + &"|-".repeat(1_000) + "\n" + &"|x|\n".repeat(5_000)), false);
        let [Block::Table { head, rows, .. }, Block::Paragraph(spans)] = blocks.as_slice() else { panic!("{} blocks", blocks.len()) };
        assert_eq!((head.len(), rows.len()), (1_000, 10));
        assert!(rows.iter().all(|row| row.len() == 1_000));
        assert_eq!(spans.iter().map(|span| span.text.as_str()).collect::<String>(), ["|x|"; 4_990].join("\n"));
    }

    /// What no agent writes, but a file shown might: deep nesting, marks
    /// that never close, brackets with no end. Each is read in a moment
    /// and none overflows the stack.
    #[test]
    fn hostile_texts_read_in_a_moment() {
        let long_line = "[a *b ".repeat(35_000);
        let texts = [
            ">".repeat(50_000),
            format!("{}x", "- ".repeat(20_000)),
            "*_".repeat(50_000),
            format!("{}x{}", "*_".repeat(20_000), "_*".repeat(20_000)),
            long_line.clone(),
            format!("{long_line}\n{long_line}"),
            "`` `` ` ``` ```` `".repeat(10_000),
            format!("https://x{}", ")".repeat(100_000)),
            "<a".repeat(50_000),
            "<b>".repeat(40_000),
            "<b>x</b".repeat(20_000) + ">",
            "<!-- ".repeat(30_000),
            "<b>".repeat(20_000) + &"</b>".repeat(20_000),
            "1. ".repeat(30_000),
            "| a ".repeat(20_000) + "\n" + &"|---".repeat(20_000),
            "  - x\n".repeat(20_000),
            "> - > - > - x\n".repeat(5_000),
            "$a ".repeat(40_000),
            "$a$ $".repeat(30_000),
            "\\(a ".repeat(40_000),
            "$$x\n".repeat(30_000),
            "\\[x\n".repeat(30_000),
            format!("- x\n{}", "\\[x\n".repeat(30_000)),
            "- x\n\\[x\n1. x\n\\[x\n".repeat(5_000),
            format!("{}$$", "$$\n".repeat(30_001)),
            "*$a* ".repeat(20_000),
            "*a** ".repeat(20_000),
            "_a__ ".repeat(20_000),
            "\\``".repeat(30_000),
            format!("|a|\n|-|\n|{}\\|\\)|", "\\(".repeat(40_000)),
            // Links whose ends are looked for past the same spaces, or for the same `)`.
            "[](x (".repeat(15_000) + ")" + &" ".repeat(60_000),
            "[a](".repeat(15_000) + &" ".repeat(60_000) + "\"",
            "[a](".repeat(30_000) + ")",
            // Parts that fold and never end, one in another or one after
            // another, and links and pictures as HTML that do not.
            "<details>\n".repeat(20_000),
            "<details>".repeat(20_000),
            "<details><summary>".repeat(10_000),
            "<details>x</details>".repeat(10_000),
            "<details>\n".repeat(10_000) + &"</details>\n".repeat(10_000),
            "<details><summary>x</summary>\n\ny\n\n</details>\n".repeat(4_000),
            "<a href='x'>".repeat(15_000),
            "<a href=\"".repeat(15_000),
            "<img src=x ".repeat(15_000),
            "★ Insight ───\n".repeat(8_000),
            "```\n".repeat(20_001),
            "~~~a\n```\n".repeat(10_000),
            "1. x\n   ```\n".repeat(8_000),
            "> [!NOTE]\n".repeat(20_000),
            // Rows of one cell under a head of very many.
            "|a".repeat(2_000) + "\n" + &"|-".repeat(2_000) + "\n" + &"|\n".repeat(4_000),
        ];
        for text in &texts {
            for read in [|text| parse(text, false), |text| parse(text, true), |text| typed(text, 0)] as [fn(&str) -> Vec<Block>; 3] {
                let started = crate::sys::worked();
                read(text);
                let worked = crate::sys::worked() - started;
                assert!(worked < Duration::from_millis(1500), "{} bytes of {:?}: {worked:?}", text.len(), &text[..20]);
            }
        }
        // Nesting stops at its depth, the rest is text.
        let deep = parse(&">".repeat(40), false);
        let mut level = &deep;
        let mut quotes = 0;
        while let [Block::Quote(inner)] = level.as_slice() {
            quotes += 1;
            level = inner;
        }
        assert_eq!(quotes, DEPTH);
    }

    #[test]
    fn copying_a_stretch_gives_its_source() {
        let md = "Run **`cargo test`** \\*now\\* and\nsee [the docs](https://x.com).";
        let blocks = parse(md, false);
        let Block::Paragraph(spans) = &blocks[0] else { panic!() };
        let first = spans.first().unwrap();
        let last = spans.last().unwrap();
        assert_eq!(&md[first.src..last.end], md);
        let code = spans.iter().find(|s| s.style & CODE != 0).unwrap();
        assert_eq!(&md[code.src..code.end], "cargo test");
    }

    #[test]
    fn a_fence_names_its_file_as_agents_write_it() {
        for (info, name) in [("rust title=\"src/render.rs\"", "src/render.rs"), ("rust:src/a.rs", "src/a.rs"), ("src/a.rs", "src/a.rs"), ("ts file=web/app.tsx", "web/app.tsx"), ("rust", ""), ("sh", ""), ("", ""), ("diff --git", "")] {
            assert_eq!(named(info), name, "{info}");
        }
    }
}
