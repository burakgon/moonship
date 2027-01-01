//! A source position is a UTF-8 byte offset. Rows are only a projection
//! for this window. Reflow cannot change a copy, edit or line reference.
use super::conflicts::{self, Conflict};
use crate::{
    app::{
        search::search_line,
        text_field::TextField,
        undo::Run,
    },
    letters,
    review::files::{Document, MAX},
};
use std::ops::Range;

#[derive(Clone, Copy, Debug)]
pub(super) struct Row {
    pub start: usize,
    pub end: usize,
    pub line: usize,
}
impl Row {
    pub fn range(self) -> Range<usize> {
        self.start..self.end
    }
}
pub(super) fn cells(c: &str) -> usize {
    if c == "\t" {
        4
    } else if c.is_ascii() {
        1
    } else if matches!(
        c.chars().next(),
        Some(
            '\u{202a}'..='\u{202e}'
            | '\u{2066}'..='\u{2069}'
            | '\u{200e}'
            | '\u{200f}'
            | '\u{061c}',
        )
    ) {
        c.chars().next().unwrap().escape_unicode().count()
    } else {
        vt::cluster_width(c).max(1)
    }
}
/// The most columns a row has while lines are not wrapped: a longer line
/// goes on in the row under it, so that what is drawn of a row is bounded.
pub(super) const LONGEST: usize = 4096;

/// Whether a row may end after the byte `b`: a space, or a mark that ends
/// a part of a sentence, a path or an expression.
fn breaks(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b',' | b'.' | b';' | b':' | b'-' | b'/' | b'\\' | b')' | b']' | b'}' | b'>' | b'|' | b'&' | b'?' | b'!' | b'=')
}

/// Whether a row may end after the character `c`.
pub(super) fn breaks_after(c: &str) -> bool {
    matches!(c.as_bytes(), [b] if breaks(*b))
}

/// Where the row of the ASCII `line` that starts at `start` ends, no more
/// than `columns` on: after the last space or mark in its last third, and
/// within a word only where there is none.
pub(super) fn ascii_end(line: &[u8], start: usize, columns: usize) -> usize {
    let columns = columns.max(1);
    let hard = start + columns;
    if hard >= line.len() {
        return line.len();
    }
    let least = (hard - columns / 3).max(start + 1);
    (least..=hard).rev().find(|&at| line.get(at - 1).is_some_and(|&b| breaks(b))).unwrap_or(hard)
}

/// Splits a line, given as its characters' bytes, cells and whether a row
/// may end after each, into rows of no more than `columns` cells: a row ends
/// after the last space or mark in its last third, and within a word only
/// where there is none. Each row is told by where it ends, in bytes from
/// the line's start, and its cells; the last ends where the line does.
pub(super) fn wrap(pieces: impl Iterator<Item = (usize, usize, bool)>, columns: usize, mut row: impl FnMut(usize, usize)) {
    let columns = columns.max(1);
    let least = columns - columns / 3;
    let (mut used, mut end) = (0, 0);
    // Where the last place a row may end is, and the cells before it.
    let mut after: Option<(usize, usize)> = None;
    for (len, width, breaks) in pieces {
        if used > 0 && used + width > columns {
            if let Some((at, cells)) = after.take().filter(|&(_, cells)| cells >= least) {
                row(at, cells);
                used -= cells;
            }
            if used > 0 && used + width > columns {
                row(end, used);
                used = 0;
            }
        }
        used += width;
        end += len;
        if breaks {
            after = Some((end, used));
        }
    }
    row(end, used);
}

/// Its rows of at most `columns` cells, where each of its lines starts, and
/// how many cells its widest row has.
fn rows(text: &str, columns: usize) -> (Vec<Row>, Vec<usize>, usize) {
    let mut rows = vec![];
    let mut lines = vec![];
    let mut start = 0;
    let mut widest = 0;
    for (line, part) in text.split('\n').enumerate() {
        lines.push(start);
        if part.is_ascii() && !part.contains('\t') {
            let bytes = part.as_bytes();
            let mut at = 0;
            loop {
                let end = ascii_end(bytes, at, columns);
                rows.push(Row { start: start + at, end: start + end, line });
                widest = widest.max(end - at);
                if end >= bytes.len() {
                    break;
                }
                at = end;
            }
            start += part.len() + 1;
            continue;
        }
        let mut from = start;
        wrap(vt::graphemes(part).map(|c| (c.len(), cells(c), breaks_after(c))), columns, |end, used| {
            rows.push(Row { start: from, end: start + end, line });
            from = start + end;
            widest = widest.max(used);
        });
        start += part.len() + 1;
    }
    (rows, lines, widest)
}

/// How far a key moves or deletes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum By {
    Character,
    Word,
    /// To the edge of the line. Its start is its first word, and from there
    /// before its indentation.
    Edge,
    /// To the edge of the line, the indentation with it.
    Line,
}

#[derive(Debug)]
struct Edit {
    start: usize,
    old: String,
    new: String,
    cursor: usize,
    anchor: usize,
}
impl Edit {
    fn weight(&self) -> usize {
        self.old.len() + self.new.len()
    }
    /// Takes in the change after it that goes on with it.
    fn grow(&mut self, next: Edit) {
        self.new += &next.new;
        if next.start < self.start {
            self.start = next.start;
            self.old.insert_str(0, &next.old);
        } else {
            self.old += &next.old;
        }
    }
}
#[derive(Default)]
pub(super) struct Find {
    pub query: TextField,
    pub hits: Vec<Range<usize>>,
    pub index: Option<usize>,
    pub focus: bool,
    /// What a match is replaced with, when replacing; and whether that
    /// field, rather than the query, has the keys.
    pub replace: Option<TextField>,
    pub on_replace: bool,
}
impl Find {
    /// How a letter that was typed is told in the file. With a Replace under
    /// it what is found is what goes, letter for letter: "kir" there is no
    /// "kır".
    fn letters(&self) -> fn(char, char) -> bool {
        if self.replace.is_some() { letters::same } else { letters::meant }
    }
}

pub(super) struct Editor {
    pub doc: Document,
    pub field: TextField,
    pub lines: Vec<usize>,
    pub rows: Vec<Row>,
    pub top: f64,
    pub reveal: bool,
    pub find: Option<Find>,
    pub gutter_drag: Option<usize>,
    pub center: bool,
    pub columns: usize,
    pub preferred: Option<usize>,
    /// Rows of the screen under a line of the file, by the line, in its
    /// order: the cards of the notes on it. `top` counts them too.
    pub gaps: Vec<(usize, usize)>,
    /// Whether its long lines are wrapped; when not, how far to the left
    /// they are moved, in pixels, how many cells the widest row has, and
    /// whether the caret is to be brought into sight across.
    pub wrap: bool,
    /// The line its caret is on is not told apart: nobody asked for it.
    pub unlit: bool,
    pub left: i32,
    pub widest: usize,
    pub across: bool,
    /// The conflicts Git wrote into its text, in their order.
    pub conflicts: Vec<Conflict>,
    undo: Vec<Edit>,
    redo: Vec<Edit>,
    run: Run,
    history_size: usize,
}
impl Editor {
    pub fn new(doc: Document, line: usize) -> Self {
        let text = doc.text.clone();
        let (rows, lines, widest) = rows(&text, 96);
        let mut this = Self {
            conflicts: conflicts::of(&text, &lines),
            doc,
            field: TextField::new(text, false),
            rows,
            lines,
            top: 0.,
            reveal: true,
            center: true,
            columns: 96,
            preferred: None,
            find: None,
            undo: vec![],
            redo: vec![],
            run: Run::default(),
            history_size: 0,
            gutter_drag: None,
            gaps: Vec::new(),
            wrap: true,
            unlit: false,
            left: 0,
            widest,
            across: true,
        };
        this.goto(line);
        if line == conflicts::FIRST {
            this.show_conflict();
        }
        this
    }
    /// What changes whenever its text does: its length and its steps.
    pub fn stamp(&self) -> (usize, usize, usize) {
        (self.field.value.len(), self.undo.len(), self.redo.len())
    }
    /// The rows of the screen under rows of the file: under the last row
    /// of each line that has some.
    fn gap_rows(&self) -> impl Iterator<Item = (usize, usize)> + '_ {
        self.gaps.iter().map(|&(line, n)| (self.rows.partition_point(|r| r.line <= line).max(1) - 1, n))
    }
    /// Where row `row` of the file is on the screen, in rows.
    pub fn shown(&self, row: usize) -> usize {
        row + self.gap_rows().take_while(|&(r, _)| r < row).map(|(_, n)| n).sum::<usize>()
    }
    /// How many rows the screen has for the file whole.
    pub fn shown_rows(&self) -> usize {
        self.rows.len() + self.gaps.iter().map(|&(_, n)| n).sum::<usize>()
    }
    /// The row of the file at row `shown` of the screen, and whether the
    /// screen has a card there, under that row.
    pub fn at_shown(&self, shown: usize) -> (usize, bool) {
        let mut extra = 0;
        for (row, n) in self.gap_rows() {
            let start = row + 1 + extra;
            if shown < start {
                break;
            }
            if shown < start + n {
                return (row, true);
            }
            extra += n;
        }
        (shown.saturating_sub(extra).min(self.rows.len().saturating_sub(1)), false)
    }
    pub fn dirty(&self) -> bool {
        self.doc.text != self.field.value
    }
    #[cfg(test)]
    pub fn undoable(&self) -> bool {
        !self.undo.is_empty()
    }
    #[cfg(test)]
    pub fn redoable(&self) -> bool {
        !self.redo.is_empty()
    }
    pub fn row(&self, pos: usize) -> usize {
        self.rows
            .partition_point(|row| row.start <= pos)
            .saturating_sub(1)
    }
    pub fn line(&self, pos: usize) -> usize {
        self.lines
            .partition_point(|&at| at <= pos)
            .saturating_sub(1)
    }
    pub fn line_span(&self) -> (usize, usize) {
        let f = &self.field;
        if let Some((a, b)) = f.selection() {
            (self.line(a), self.line(b.saturating_sub(1)))
        } else {
            let at = self.line(f.cursor);
            (at, at)
        }
    }
    pub fn range(&self, first: usize, last: usize) -> Range<usize> {
        self.lines[first]
            ..self
                .lines
                .get(last + 1)
                .map_or(self.field.value.len(), |&n| n - 1)
    }
    pub fn reference(&self) -> String {
        let (a, b) = self.line_span();
        if a == b {
            format!("{}:{}", self.doc.path, a + 1)
        } else {
            format!("{}:{}-{}", self.doc.path, a + 1, b + 1)
        }
    }
    pub fn quote(&self) -> Result<String, &'static str> {
        let (a, b) = self.line_span();
        let f = &self.field;
        let content = f
            .selected_text()
            .unwrap_or_else(|| &f.value[self.range(a, b)]);
        if content.trim().is_empty() {
            return Err("Select a line of code or text to ask about.");
        }
        let kind = if self.dirty() {
            "Unsaved draft"
        } else {
            "Source"
        };
        let header = format!("{kind} · {}\n", self.reference());
        let mut out = header;
        for line in content.split_terminator('\n') {
            out.push_str("> ");
            out.push_str(line);
            out.push('\n');
            if out.len() > crate::consult::QUESTION - 1024 {
                return Err("Select a shorter passage to leave room for your question.");
            }
        }
        out.push('\n');
        Ok(out)
    }
    pub fn goto(&mut self, line: usize) {
        self.unlit = false;
        let n = line.saturating_sub(1).min(self.lines.len() - 1);
        self.move_to(self.lines[n], false);
        self.center = true
    }
    pub fn fit(&mut self, cols: usize, page: f64) {
        let cols = if self.wrap { cols.max(1) } else { LONGEST };
        let page = page.max(1.);
        if cols != self.columns {
            let at = self.rows[self.at_shown(self.top.max(0.) as usize).0].start;
            self.columns = cols;
            (self.rows, self.lines, self.widest) = rows(&self.field.value, cols);
            self.top = self.shown(self.row(at)) as f64;
            self.across = true;
        }
        if self.reveal {
            self.across = true;
            let row = self.shown(self.row(self.field.cursor)) as f64;
            self.top = if self.center {
                row - (page - 1.) * 0.43
            } else {
                crate::between(self.top, (row + 1. - page.floor()).max(0.), row)
            };
            self.reveal = false;
            self.center = false;
        }
        self.scroll(0., page);
    }
    pub fn scroll(&mut self, delta: f64, page: f64) {
        self.top = crate::between(self.top + delta, 0., (self.shown_rows() as f64 - page.max(1.)).max(0.));
    }
    /// The file was saved as `doc`. An Undo after it does not go past it
    /// with what is typed next.
    pub fn saved(&mut self, doc: Document) {
        self.doc = doc;
        self.run.end();
    }
    pub fn move_to(&mut self, to: usize, extend: bool) {
        self.run.end();
        self.field.clear_composing();
        self.field.set_cursor(to, extend);
        self.preferred = None;
        self.reveal = true;
    }
    pub fn select_lines(&mut self, anchor: usize, line: usize) {
        let r = self.range(anchor.min(line), anchor.max(line));
        let (a, b) = if anchor <= line {
            (r.start, r.end)
        } else {
            (r.end, r.start)
        };
        self.move_to(a, false);
        self.move_to(b, true)
    }
    /// The file as it is on disk now in the place of its text, as one
    /// edit: an Undo gives back what was here. The cursor and the view stay
    /// where they were, as far as the new text goes.
    pub fn reload(&mut self, doc: Document) {
        self.run.end();
        let (cursor, top) = (self.field.cursor, self.top);
        let f = &mut self.field;
        f.clear_composing();
        let edit = Edit { start: 0, cursor: f.cursor, anchor: f.anchor, old: std::mem::take(&mut f.value), new: doc.text.clone() };
        f.value.clone_from(&doc.text);
        let mut at = cursor.min(f.value.len());
        while !f.value.is_char_boundary(at) {
            at -= 1;
        }
        f.set_cursor(at, false);
        self.history_size += edit.weight();
        self.undo.push(edit);
        while self.history_size > 4 << 20 || self.undo.len() > 512 {
            self.history_size -= self.undo.remove(0).weight()
        }
        self.redo.clear();
        self.doc = doc;
        self.edited();
        self.top = top;
        self.reveal = false;
    }
    fn edited(&mut self) {
        self.field.clear_composing();
        (self.rows, self.lines, self.widest) = rows(&self.field.value, self.columns);
        self.conflicts = conflicts::of(&self.field.value, &self.lines);
        self.reveal = true;
        self.preferred = None;
        self.reindex(false)
    }
    pub fn replace(&mut self, input: &str) -> Result<(), &'static str> {
        let at = self.field.cursor;
        let (start, end) = self.field.selection().unwrap_or((at, at));
        self.change(start..end, input)
    }
    /// Puts `input` in the place of a part of the text. An Undo brings back
    /// the cursor and the selection as they are now.
    fn change(&mut self, part: Range<usize>, input: &str) -> Result<(), &'static str> {
        if !self.doc.editable {
            return Err("This file is read-only. You can select and copy its text.");
        }
        if input.len() > 2 * MAX {
            return Err("Paste a smaller selection. Files can be up to 512 KB.");
        }
        let normalized = input.replace("\r\n", "\n").replace('\r', "\n");
        if normalized
            .chars()
            .any(|c| c.is_control() && !matches!(c, '\n' | '\t'))
        {
            return Err("Paste plain text without control characters.");
        }
        let f = &mut self.field;
        let Range { start, end } = part;
        if f.value.len() - (end - start) + normalized.len() > MAX {
            return Err("This edit would exceed 512 KB. Try a smaller selection.");
        }
        if start == end && normalized.is_empty() {
            return Ok(());
        }
        let edit = Edit {
            start,
            cursor: f.cursor,
            anchor: f.anchor,
            old: f.value[start..end].into(),
            new: normalized,
        };
        f.value.replace_range(start..end, &edit.new);
        f.set_cursor(start + edit.new.len(), false);
        self.history_size += edit.weight();
        let on = self.run.goes_on(start, &edit.old, &edit.new);
        match self.undo.last_mut() {
            Some(last) if on => last.grow(edit),
            _ => self.undo.push(edit),
        }
        while self.history_size > 4 << 20 || self.undo.len() > 512 {
            self.history_size -= self.undo.remove(0).weight()
        }
        self.redo.clear();
        self.edited();
        Ok(())
    }
    pub fn history(&mut self, redo: bool) {
        self.run.end();
        let f = &mut self.field;
        if redo && let Some(e) = self.redo.pop() {
            f.value
                .replace_range(e.start..e.start + e.old.len(), &e.new);
            f.set_cursor(e.start + e.new.len(), false);
            self.history_size += e.weight();
            self.undo.push(e);
        } else if !redo && let Some(e) = self.undo.pop() {
            f.value
                .replace_range(e.start..e.start + e.new.len(), &e.old);
            f.cursor = e.cursor;
            f.anchor = e.anchor;
            self.history_size -= e.weight();
            self.redo.push(e)
        } else {
            return;
        }
        self.edited()
    }
    pub fn vertical(&mut self, delta: isize, extend: bool) {
        let here = self.row(self.field.cursor);
        let from = self.rows[here];
        let to = self.rows[here.saturating_add_signed(delta).min(self.rows.len() - 1)];
        let mut col = 0;
        let src = &self.field.value;
        let target = self.preferred.unwrap_or_else(|| {
            vt::graphemes(&src[from.start..self.field.cursor])
                .map(cells)
                .sum()
        });
        let mut pos = to.start;
        for c in vt::graphemes(&src[to.range()]) {
            col += cells(c);
            if col > target {
                break;
            }
            pos += c.len();
        }
        let pos = self.on_row(here.saturating_add_signed(delta).min(self.rows.len() - 1), pos);
        self.move_to(pos, extend);
        self.preferred = Some(target)
    }
    /// `pos`, at most the end of row `index`, kept on that row: at the end
    /// of a row its line goes on from, before its last character, as that
    /// end is where the next row starts.
    pub fn on_row(&self, index: usize, pos: usize) -> usize {
        let Some(&row) = self.rows.get(index) else { return pos };
        if pos == row.end && self.rows.get(index + 1).is_some_and(|next| next.line == row.line && next.start == pos) {
            return vt::graphemes(&self.field.value[row.range()]).last().map_or(pos, |c| pos - c.len());
        }
        pos
    }
    pub fn sideways(
        &mut self,
        left: bool,
        by: By,
        extend: bool,
        delete: bool,
    ) -> Result<(), &'static str> {
        let f = &mut self.field;
        if delete && f.selection().is_some() {
            return self.replace("");
        }
        let idx = self.row(self.field.cursor);
        let row = self.rows[idx];
        let from = self.field.cursor;
        let edge = matches!(by, By::Edge | By::Line)
            .then(|| self.edge(row.line, left, delete || by == By::Line))
            // From the line's edge, deleting takes the break after it.
            .filter(|&to| to != from || !delete);
        let f = &mut self.field;
        let to = if let Some(to) = edge {
            to
        } else if by == By::Word {
            if left {
                f.move_left(true, true, false)
            } else {
                f.move_right(true, true, false)
            }
            let p = f.cursor;
            f.cursor = from;
            p
        } else if !extend && let Some((a, b)) = f.selection() {
            if left { a } else { b }
        } else if left {
            let start = if row.start == from {
                from.saturating_sub(1).max(self.lines[row.line])
            } else {
                row.start
            };
            if row.start == from && self.lines[row.line] != from {
                let last = self.rows[idx - 1];
                vt::graphemes(&f.value[last.range()])
                    .last()
                    .map_or(0, |c| from - c.len())
            } else if start == from {
                from.saturating_sub(1)
            } else {
                vt::graphemes(&f.value[start..from])
                    .last()
                    .map_or(0, |c| from - c.len())
            }
        } else {
            from + vt::graphemes(&f.value[from..]).next().map_or(0, str::len)
        };
        if delete {
            return self.change(to.min(from)..to.max(from), "");
        }
        self.move_to(to, extend);
        Ok(())
    }
    /// Where a line begins or ends, as it is written. Its start is `whole`
    /// before its indentation, else its first word, unless the cursor is
    /// there.
    fn edge(&self, line: usize, left: bool, whole: bool) -> usize {
        let end = self.lines.get(line + 1).map_or(self.field.value.len(), |&next| next - 1);
        if !left {
            return end;
        }
        let start = self.lines[line];
        let text = &self.field.value[start..end];
        let word = end - text.trim_start_matches([' ', '\t']).len();
        if whole || self.field.cursor == word || word == end { start } else { word }
    }

    pub fn search(&mut self) {
        let f = self.find.get_or_insert_with(Find::default);
        f.focus = true;
        if let Some(t) = self
            .field
            .selected_text()
            .filter(|s| !s.contains('\n') && s.len() <= 256 && !s.trim().is_empty())
        {
            f.query = TextField::new(t.to_owned(), true);
        }
        f.query.select_all();
        self.reindex(true)
    }
    pub fn reindex(&mut self, choose: bool) {
        let Some(f) = &mut self.find else { return };
        f.hits.clear();
        f.index = None;
        search_line(&self.field.value, &f.query.value, f.letters(), |span| {
            f.hits.push(span);
            f.hits.len() < 10000
        });
        if choose && !f.hits.is_empty() {
            let first = self.field.selection().map_or(self.field.cursor, |(a, _)| a);
            let i = f.hits.partition_point(|s| s.start < first) % f.hits.len();
            self.visit(i)
        }
    }
    fn visit(&mut self, i: usize) {
        if let Some(f) = &mut self.find
            && let Some(span) = f.hits.get(i).cloned()
        {
            f.index = Some(i);
            self.move_to(span.start, false);
            self.move_to(span.end, true);
            self.center = true;
        }
    }
    /// The match chosen, in the place of what was found, and the next one
    /// chosen; with none chosen, the next one first.
    pub fn replace_one(&mut self) -> Result<(), &'static str> {
        let Some(f) = &self.find else { return Ok(()) };
        let with = f.replace.as_ref().map_or_else(String::new, |r| r.value.clone());
        let chosen = f.index.and_then(|i| f.hits.get(i)).cloned();
        match chosen {
            Some(span) if self.field.selection() == Some((span.start, span.end)) => {
                self.replace(&with)?;
                self.reindex(true);
            }
            _ => self.next(false),
        }
        Ok(())
    }

    /// Every match, in one step that one Undo takes back: how many.
    pub fn replace_all(&mut self) -> Result<usize, &'static str> {
        let Some(f) = &self.find else { return Ok(0) };
        let with = f.replace.as_ref().map_or("", |r| r.value.as_str());
        let text = &self.field.value;
        let mut out = String::with_capacity(text.len());
        let (mut at, mut count) = (0, 0);
        search_line(text, &f.query.value, letters::same, |span| {
            if span.start >= at && let Some(before) = text.get(at..span.start) {
                out.push_str(before);
                out.push_str(with);
                at = span.end;
                count += 1;
            }
            true
        });
        if count == 0 {
            return Ok(0);
        }
        out.push_str(text.get(at..).unwrap_or_default());
        let (line, top) = (self.line(self.field.cursor), self.top);
        self.field.anchor = 0;
        self.field.cursor = self.field.value.len();
        self.replace(&out)?;
        let n = line.min(self.lines.len().saturating_sub(1));
        if let Some(&start) = self.lines.get(n) {
            self.move_to(start, false);
        }
        self.top = top;
        self.reveal = false;
        self.reindex(false);
        Ok(count)
    }

    pub fn next(&mut self, back: bool) {
        if let Some(f) = &self.find
            && !f.hits.is_empty()
        {
            let n = f.hits.len();
            let i = if back {
                (f.index.unwrap_or(0) + n - 1) % n
            } else {
                f.index.map_or(0, |i| (i + 1) % n)
            };
            self.visit(i);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample(text: &str) -> Editor {
        Editor::new(
            Document {
                path: "src/İlk.swift".into(),
                text: text.into(),
                revision: [5; 32],
                crlf: false,
                editable: true,
                created: 0,
            },
            1,
        )
    }
    #[test]
    fn logical_lines_survive_resizing_wrapping_and_unicode() {
        let mut e = sample("one\n👩🏽‍💻\tİstanbul is calling\nthree\n");
        for columns in [1, 2, 34, 12, 3, 120] {
            e.fit(columns, 3.);
            e.goto(2);
            e.select_lines(1, 2);
            assert_eq!(
                e.field.selected_text(),
                Some("👩🏽‍💻\tİstanbul is calling\nthree")
            );
            assert_eq!(e.reference(), "src/İlk.swift:2-3");
            assert_eq!(
                e.quote().unwrap(),
                "Source · src/İlk.swift:2-3\n> 👩🏽‍💻\tİstanbul is calling\n> three\n\n"
            );
            assert_eq!(
                e.rows
                    .iter()
                    .filter(|r| r.line == 1)
                    .map(|r| &e.field.value[r.range()])
                    .collect::<String>(),
                "👩🏽‍💻\tİstanbul is calling"
            );
            e.select_lines(2, 1);
            e.fit(columns + 12, 1.);
            assert_eq!(e.line_span(), (1, 2));
            assert!(
                e.rows
                    .iter()
                    .all(|r| e.field.value.is_char_boundary(r.start)
                        && e.field.value.is_char_boundary(r.end))
            )
        }
        e.goto(usize::MAX);
        assert_eq!(e.field.cursor, e.field.value.len());
        assert!(e.quote().is_err())
    }
    #[test]
    fn replace_writes_over_the_letters_that_were_typed_and_find_shows_what_goes() {
        let looked = |e: &mut Editor, typed: &str| {
            e.find.get_or_insert_default().query = TextField::new(typed.to_owned(), false);
            e.reindex(false);
            e.find.iter().flat_map(|f| f.hits.clone()).map(|r| e.field.value[r].to_owned()).collect::<Vec<_>>()
        };
        let mut e = sample("This is an iş.\nKır, kir\n");
        // Only found, a letter typed without its mark has any.
        assert_eq!(looked(&mut e, "is"), ["is", "is", "iş"]);
        assert_eq!(looked(&mut e, "kir"), ["Kır", "kir"]);
        // To be replaced, it is that letter.
        e.find.get_or_insert_default().replace = Some(TextField::new("görev".into(), false));
        assert_eq!(looked(&mut e, "kir"), ["kir"]);
        assert_eq!(looked(&mut e, "iş"), ["iş"]);
        assert_eq!(e.replace_all(), Ok(1));
        assert_eq!(e.field.value, "This is an görev.\nKır, kir\n");
        assert_eq!(looked(&mut e, "KIR"), ["Kır", "kir"]);
        assert_eq!(looked(&mut e, "kır"), ["Kır"]);
        assert_eq!(e.replace_all(), Ok(1));
        assert_eq!(e.field.value, "This is an görev.\ngörev, kir\n");
    }

    #[test]
    fn selection_replacement_undo_and_redo_preserve_bytes_and_anchor() {
        let mut e = sample("At\nβ\nγ");
        e.select_lines(2, 1);
        let orig = e.field.clone();
        e.replace("one\r\ntwo").unwrap();
        assert_eq!(e.field.value, "At\none\ntwo");
        assert!(e.quote().unwrap().starts_with("Unsaved draft ·"));
        e.history(false);
        assert_eq!(e.field, orig);
        assert!(!e.dirty());
        e.history(true);
        assert_eq!(e.field.value, "At\none\ntwo");
        e.history(false);
        assert!(e.replace("abc\0").is_err());
        assert_eq!(e.field, orig);
        assert!(e.replace(&"a".repeat(MAX + 1)).is_err());
        assert_eq!(e.field, orig);
        e.replace("ok").unwrap();
        assert!(!e.redoable());
        assert_eq!(e.field.value, "At\nok")
    }
    #[test]
    fn deleting_at_visual_line_boundaries_preserves_graphemes() {
        let mut e = sample("👩🏽‍💻d\u{308}ür\n😃");
        e.fit(1, 2.);
        e.move_to(e.field.value.len(), false);
        for expected in [
            "👩🏽‍💻d\u{308}ür\n",
            "👩🏽‍💻d\u{308}ür",
            "👩🏽‍💻d\u{308}ü",
            "👩🏽‍💻d\u{308}",
            "👩🏽‍💻",
            "",
            "",
        ] {
            e.sideways(true, By::Character, false, true).unwrap();
            assert_eq!(e.field.value, expected)
        }
        while e.undoable() {
            e.history(false)
        }
        assert_eq!(e.field.value, e.doc.text);
        e.goto(1);
        e.sideways(false, By::Character, false, true).unwrap();
        assert_eq!(e.field.value, "d\u{308}ür\n😃")
    }
    #[test]
    fn search_selects_the_original_bytes_and_maps_to_the_real_line() {
        let mut e = sample("one\ntwo i\u{307}çerik\nİÇERİK");
        e.fit(4, 3.);
        e.search();
        e.find.as_mut().unwrap().query.insert("icerik", false);
        e.reindex(true);
        assert_eq!(e.field.selected_text(), Some("i\u{307}çerik"));
        assert_eq!(e.line_span(), (1, 1));
        e.next(false);
        assert_eq!(e.field.selected_text(), Some("İÇERİK"));
        e.next(false);
        assert_eq!(e.line_span(), (1, 1));
        e.next(true);
        assert_eq!(e.line_span(), (2, 2));
        e.replace("Read").unwrap();
        assert_eq!(e.find.as_ref().unwrap().hits.len(), 1);
        assert_eq!(e.field.value, "one\ntwo i\u{307}çerik\nRead");
    }
    #[test]
    fn selection_is_never_silently_truncated() {
        let mut e = sample(&"x".repeat(MAX));
        assert!(e.quote().is_err());
        e.field.select_all();
        assert!(e.quote().is_err());
        e.replace("a").unwrap();
        e.history(false);
        assert_eq!(e.field.value.len(), MAX);
        assert!(!e.dirty())
    }
    #[test]
    fn keyboard_vertical_moves_and_fractional_scroll_keep_their_column() {
        let mut e = sample("123456\n12\n123456\n\tX\n\n");
        e.fit(30, 2.5);
        e.move_to(4, false);
        e.vertical(1, false);
        assert_eq!(e.field.cursor, 9);
        e.vertical(1, false);
        assert_eq!(e.field.cursor, 14);
        e.vertical(1, false);
        assert_eq!(e.field.cursor, 18);
        e.top = 0.;
        e.reveal = false;
        e.scroll(0.375, 2.5);
        e.fit(30, 2.5);
        assert_eq!(e.top, 0.375);
        e.scroll(1e9, 2.5);
        assert_eq!(e.top, 3.5);
        e.scroll(-1e9, 2.5);
        assert_eq!(e.top, 0.);
    }
}
