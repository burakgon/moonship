//! A CSV or TSV file as a table: its first row a head that stays in sight,
//! each row with the line it is on, columns as wide as what they hold,
//! numbers at their right. A press on a column's head sorts by it, rising,
//! then falling, then as in the file: the file itself is not changed. Rows
//! are drawn only as they come into view. It is read from the text as it
//! is, unsaved edits and all; two presses on a row go to its line.
use super::{
    Files,
    layout::{Bounds, Canvas, bottom, rect, right},
};
use crate::app::{card::tint, glyphs::Style, renderer::Align, renderer::Mark, sidebar::Rect};
use std::fmt::Write;
use std::hash::{Hash, Hasher};

/// The most rows and columns a table holds; what is past them is said.
const ROWS: usize = 200_000;
const COLUMNS: usize = 500;
/// The widest a column is, and the narrowest, in points.
const WIDEST: f64 = 360.;
const NARROWEST: f64 = 48.;

/// Whether the file at `path` is a table.
pub(super) fn is_table(path: &str) -> bool {
    path.rsplit_once('.').is_some_and(|(_, ext)| matches!(ext.to_ascii_lowercase().as_str(), "csv" | "tsv" | "tab"))
}

/// The cells of `text`, row by row, and the line (from 0) each row starts
/// on: separated by `sep`, a cell in quotes holding separators, line
/// breaks and doubled quotes.
pub(super) fn parse(text: &str, sep: char) -> (Vec<Vec<String>>, Vec<usize>, bool) {
    let (mut rows, mut lines) = (Vec::new(), Vec::new());
    let (mut row, mut cell) = (Vec::new(), String::new());
    let (mut quoted, mut line, mut start, mut cut) = (false, 0, 0, false);
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                chars.next();
                cell.push('"');
            }
            '"' if quoted => quoted = false,
            '"' if cell.is_empty() => quoted = true,
            '\r' if !quoted => {}
            '\n' if !quoted => {
                line += 1;
                if row.len() < COLUMNS {
                    row.push(std::mem::take(&mut cell));
                }
                cell.clear();
                rows.push(std::mem::take(&mut row));
                lines.push(start);
                start = line;
                if rows.len() >= ROWS {
                    cut = chars.peek().is_some();
                    break;
                }
            }
            c if c == sep && !quoted => {
                if row.len() < COLUMNS {
                    row.push(std::mem::take(&mut cell));
                } else {
                    cell.clear();
                }
            }
            c => {
                if c == '\n' {
                    line += 1;
                }
                cell.push(c);
            }
        }
    }
    if !cell.is_empty() || !row.is_empty() {
        row.push(cell);
        rows.push(row);
        lines.push(start);
    }
    (rows, lines, cut)
}

/// The separator of a file: a tab for TSV; for CSV a semicolon where its
/// first line has more of them than commas, as some countries write it.
fn separator(path: &str, text: &str) -> char {
    if !path.to_ascii_lowercase().ends_with(".csv") {
        return '\t';
    }
    let first = text.lines().next().unwrap_or_default();
    if first.matches(';').count() > first.matches(',').count() { ';' } else { ',' }
}

fn number(cell: &str) -> Option<f64> {
    let cell = cell.trim();
    if cell.is_empty() {
        return None;
    }
    cell.trim_end_matches('%').replace('_', "").parse::<f64>().ok().filter(|n| n.is_finite())
}

#[derive(Default)]
pub(super) struct Table {
    rows: Vec<Vec<String>>,
    lines: Vec<usize>,
    cut: bool,
    /// In points, and whether a column holds numbers.
    widths: Vec<f64>,
    numeric: Vec<bool>,
    /// The rows under the head, in the order shown.
    order: Vec<usize>,
    /// The column sorted by, and whether falling.
    pub sort: Option<(usize, bool)>,
    /// The first row in sight, and how far it is moved sideways, in points.
    top: f64,
    left: f64,
    /// The row chosen, by its place in `rows`.
    pub chosen: Option<usize>,
    of: u64,
}

/// Where the parts of a table go.
struct Place {
    head: Rect,
    numbers: i32,
    cells: Rect,
    row: i32,
}

impl Table {
    fn place(&self, b: Bounds) -> Place {
        let p = |n: f64| (n * b.scale).round() as i32;
        let digits = self.lines.last().map_or(1, |l| (l + 1).to_string().len()) as f64;
        let numbers = p(digits * 8. + 24.);
        let head = rect(b.body.x, b.body.y, b.body.width, p(34.));
        let cells = rect(b.body.x + numbers, bottom(head), b.body.width - numbers, b.body.height - head.height);
        Place { head, numbers, cells, row: p(28.).max(1) }
    }

    fn room(&self, b: Bounds) -> f64 {
        let place = self.place(b);
        (f64::from(place.cells.height) / f64::from(place.row)).max(1.)
    }

    /// Lays out `text` again when it changed.
    pub fn fit(&mut self, path: &str, text: &str, b: Bounds) {
        let mut hasher = std::hash::DefaultHasher::new();
        text.hash(&mut hasher);
        let of = hasher.finish();
        if of != self.of {
            self.of = of;
            (self.rows, self.lines, self.cut) = parse(text, separator(path, text));
            let columns = self.rows.iter().map(Vec::len).max().unwrap_or(0);
            self.widths = vec![NARROWEST; columns];
            self.numeric = vec![true; columns];
            let mut seen = vec![false; columns];
            for (r, row) in self.rows.iter().enumerate().take(2000) {
                for (c, cell) in row.iter().enumerate() {
                    let style = if r == 0 { Style::Title } else { Style::Message };
                    let first = cell.lines().next().unwrap_or_default();
                    // A head keeps room for the arrow of its order.
                    let arrow = if r == 0 { style.wide(" ↓") } else { 0. };
                    self.widths[c] = self.widths[c].max((style.wide(first) + arrow + 24.).min(WIDEST));
                    if r > 0 && !cell.trim().is_empty() {
                        seen[c] = true;
                        self.numeric[c] &= number(cell).is_some();
                    }
                }
            }
            for (numeric, seen) in self.numeric.iter_mut().zip(seen) {
                *numeric &= seen;
            }
            self.order = (1..self.rows.len()).collect();
            if self.sort.is_some_and(|(c, _)| c >= columns) {
                self.sort = None;
            }
            self.sorted();
            if self.chosen.is_some_and(|r| r >= self.rows.len()) {
                self.chosen = None;
            }
        }
        self.scroll(0., 0., b);
    }

    fn sorted(&mut self) {
        self.order = (1..self.rows.len()).collect();
        let Some((c, falling)) = self.sort else { return };
        let cell = |r: usize| self.rows[r].get(c).map_or("", String::as_str);
        if self.numeric.get(c).copied().unwrap_or(false) {
            self.order.sort_by(|&x, &y| {
                let (a, b) = (number(cell(x)), number(cell(y)));
                a.partial_cmp(&b).unwrap_or(std::cmp::Ordering::Equal)
            });
        } else {
            self.order.sort_by_cached_key(|&r| crate::app::search::fold(cell(r)));
        }
        if falling {
            self.order.reverse();
        }
    }

    /// The column whose head is pressed: rising, then falling, then as in
    /// the file.
    fn sort_by(&mut self, column: usize) {
        self.sort = match self.sort {
            Some((c, false)) if c == column => Some((c, true)),
            Some((c, true)) if c == column => None,
            _ => Some((column, false)),
        };
        self.sorted();
    }

    pub fn scroll(&mut self, rows: f64, points: f64, b: Bounds) {
        let room = self.room(b);
        self.top = crate::between(self.top + rows, 0., (self.order.len() as f64 - room.floor()).max(0.));
        let place = self.place(b);
        let wide: f64 = self.widths.iter().sum();
        self.left = crate::between(self.left + points, 0., (wide - f64::from(place.cells.width) / b.scale).max(0.));
    }

    /// The left of each column, in pixels, as it is moved sideways.
    fn columns(&self, b: Bounds) -> Vec<(i32, i32)> {
        let place = self.place(b);
        let mut x = f64::from(place.cells.x) - self.left * b.scale;
        self.widths
            .iter()
            .map(|w| {
                let at = (x.round() as i32, (w * b.scale).round() as i32);
                x += w * b.scale;
                at
            })
            .collect()
    }

    /// What is under a point: the head of a column, or a row.
    fn at(&self, x: f64, y: f64, b: Bounds) -> Option<Result<usize, usize>> {
        let place = self.place(b);
        if place.head.contains(x, y) && x >= f64::from(place.cells.x) {
            let columns = self.columns(b);
            return columns.iter().position(|&(left, width)| x >= f64::from(left) && x < f64::from(left + width)).map(Ok);
        }
        if !b.body.contains(x, y) || y < f64::from(place.cells.y) {
            return None;
        }
        let i = (self.top.floor() + (y - f64::from(place.cells.y)) / f64::from(place.row)).floor() as usize;
        self.order.get(i).map(|&r| Err(r))
    }

    /// A press: on a head it sorts; on a row it chooses it, and two go to
    /// its line.
    pub fn press(&mut self, x: f64, y: f64, clicks: usize, b: Bounds) -> Option<usize> {
        match self.at(x, y, b)? {
            Ok(column) => {
                self.sort_by(column);
                None
            }
            Err(row) => {
                self.chosen = Some(row);
                (clicks >= 2).then(|| self.lines.get(row).copied()).flatten()
            }
        }
    }

    /// The keys that move through it: rows up and down, sideways, a page.
    pub fn key(&mut self, code: u16, b: Bounds) -> bool {
        let page = self.room(b).floor().max(1.);
        let step = 40.;
        match code {
            0x7e => self.step(-1, b),
            0x7d => self.step(1, b),
            0x74 => self.scroll(-page, 0., b),
            0x79 | 0x31 => self.scroll(page, 0., b),
            0x73 => self.scroll(f64::NEG_INFINITY, f64::NEG_INFINITY, b),
            0x77 => self.scroll(f64::INFINITY, 0., b),
            0x7b => self.scroll(0., -step, b),
            0x7c => self.scroll(0., step, b),
            _ => return false,
        }
        true
    }

    /// The row chosen moves by `by`, and stays in sight.
    fn step(&mut self, by: isize, b: Bounds) {
        let at = self.chosen.and_then(|r| self.order.iter().position(|&o| o == r)).map_or(0, |i| i.saturating_add_signed(by));
        let Some(&row) = self.order.get(at.min(self.order.len().saturating_sub(1))) else { return };
        self.chosen = Some(row);
        let i = at.min(self.order.len().saturating_sub(1)) as f64;
        let room = self.room(b).floor();
        if i < self.top {
            self.top = i;
        } else if i >= self.top + room {
            self.top = i - room + 1.;
        }
        self.scroll(0., 0., b);
    }

    /// The text of the row chosen, as it is in the file.
    pub fn chosen_line<'a>(&self, text: &'a str) -> Option<&'a str> {
        let line = *self.lines.get(self.chosen?)?;
        let end = self.chosen.and_then(|r| self.lines.get(r + 1)).copied().unwrap_or(usize::MAX);
        let lines: Vec<&str> = text.lines().skip(line).take(end.saturating_sub(line).max(1)).collect();
        let first = lines.first()?;
        let start = first.as_ptr() as usize - text.as_ptr() as usize;
        let last = lines.last()?;
        let stop = last.as_ptr() as usize - text.as_ptr() as usize + last.len();
        text.get(start..stop)
    }

    pub fn draw(&self, c: &mut Canvas, b: Bounds) {
        let ch = &c.theme.chrome;
        let place = self.place(b);
        let p = |n: f64| (n * b.scale).round() as i32;
        let columns = self.columns(b);
        let rule = tint(ch.label, 0x14);
        c.p.marks.push(Mark::Clip(Some(b.body)));
        let first = self.top.floor() as usize;
        let count = (f64::from(place.cells.height) / f64::from(place.row)).ceil() as usize + 1;
        for (k, &row) in self.order.iter().enumerate().skip(first).take(count) {
            let y = place.cells.y + (k - first) as i32 * place.row;
            let line = rect(b.body.x, y, b.body.width, place.row);
            if self.chosen == Some(row) {
                c.p.fill(line, 0., tint(c.theme.accent(), 0x30));
            } else if (k - first) % 2 == 1 {
                c.p.fill(line, 0., tint(ch.label, 0x06));
            }
            c.p.marks.push(Mark::Clip(Some(rect(place.cells.x, place.cells.y, place.cells.width, place.cells.height))));
            for (col, &(x, width)) in columns.iter().enumerate() {
                if x + width < place.cells.x || x > right(place.cells) {
                    continue;
                }
                let Some(cell) = self.rows[row].get(col) else { continue };
                let shown = cell.lines().next().unwrap_or_default();
                let numeric = self.numeric.get(col).copied().unwrap_or(false);
                let r = rect(x + p(12.), y, width - p(24.), place.row);
                c.p.text(r, shown, Style::Message, if numeric { Align::End } else { Align::Start }, ch.label);
            }
            c.p.marks.push(Mark::Clip(Some(b.body)));
            let number = rect(b.body.x, y, place.numbers - p(10.), place.row);
            c.p.text(number, &(self.lines.get(row).map_or(0, |l| l + 1)).to_string(), Style::Diff, Align::End, ch.tertiary);
        }
        // The head, over what scrolls under it.
        c.p.fill(place.head, 0., tint(c.theme.background, 255));
        c.p.fill(place.head, 0., tint(ch.label, 0x0c));
        c.p.fill(rect(b.body.x, bottom(place.head) - p(1.).max(1), b.body.width, p(1.).max(1)), 0., rule);
        c.p.marks.push(Mark::Clip(Some(rect(place.cells.x, place.head.y, place.cells.width, place.head.height))));
        for (col, &(x, width)) in columns.iter().enumerate() {
            if x + width < place.cells.x || x > right(place.cells) {
                continue;
            }
            let name = self.rows.first().and_then(|r| r.get(col)).map_or("", String::as_str);
            let arrow = match self.sort {
                Some((c, false)) if c == col => " ↑",
                Some((c, true)) if c == col => " ↓",
                _ => "",
            };
            let numeric = self.numeric.get(col).copied().unwrap_or(false);
            let r = rect(x + p(12.), place.head.y, width - p(24.), place.head.height);
            c.p.text(r, &format!("{name}{arrow}"), Style::Title, if numeric { Align::End } else { Align::Start }, ch.label);
            c.p.fill(rect(x + width - p(1.).max(1), place.head.y + p(8.), p(1.).max(1), place.head.height - p(16.)), 0., rule);
        }
        c.p.marks.push(Mark::Clip(Some(b.body)));
        // The scroll bar, when there is more.
        let room = self.room(b);
        if self.order.len() as f64 > room {
            let track = place.cells;
            let height = ((f64::from(track.height) * room / self.order.len() as f64) as i32).max(p(22.));
            let most = (self.order.len() as f64 - room.floor()).max(1.);
            let y = track.y + ((f64::from(track.height - height)) * (self.top / most)) as i32;
            c.p.fill(rect(right(track) - p(6.), y, p(3.).max(1), height), 1.5, tint(ch.secondary, 105));
        }
        c.p.marks.push(Mark::Clip(None));
    }

    /// What its order is, when it is not the file's.
    pub fn sort_words(&self) -> Option<String> {
        let (c, falling) = self.sort?;
        let name = self.rows.first().and_then(|r| r.get(c)).map_or("", String::as_str);
        Some(format!("Sorted by {name}, {}. The file stays as it is.", if falling { "falling" } else { "rising" }))
    }

    /// What it shows, for the window's description.
    pub fn describe(&self, b: Bounds, out: &mut String) {
        let place = self.place(b);
        let columns = self.columns(b);
        let _ = writeln!(out, "table {} rows {} columns{}", self.rows.len().saturating_sub(1), self.widths.len(), if self.cut { " cut" } else { "" });
        if let Some((c, falling)) = self.sort {
            let _ = writeln!(out, "table-sort {c} {}", if falling { "falling" } else { "rising" });
        }
        for (col, &(x, width)) in columns.iter().enumerate() {
            let r = rect(x.max(place.cells.x), place.head.y, (x + width).min(right(place.cells)) - x.max(place.cells.x), place.head.height);
            if r.width > 0 {
                let name = self.rows.first().and_then(|r| r.get(col)).map_or("", String::as_str);
                let _ = writeln!(out, "table-head {r} {col} {name}");
            }
        }
        let first = self.top.floor() as usize;
        let count = (f64::from(place.cells.height) / f64::from(place.row)).ceil() as usize;
        for (k, &row) in self.order.iter().enumerate().skip(first).take(count) {
            let r = rect(b.body.x, place.cells.y + (k - first) as i32 * place.row, b.body.width, place.row);
            let first_cell = self.rows[row].first().map_or("", String::as_str);
            let _ = writeln!(out, "table-row {r} {} {first_cell}", self.lines.get(row).map_or(0, |l| l + 1));
        }
    }
}

impl Files {
    pub(super) fn tabular(&self) -> bool {
        self.outside.is_none() && self.path().is_some_and(is_table)
    }

    /// Shows the file as its table.
    pub(super) fn show_table(&mut self) {
        if self.tabular() && self.editor.is_some() {
            self.preview = None;
            self.going = None;
            if let Some(e) = &mut self.editor {
                e.find = None;
            }
            self.table = Some(Box::default());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_csv_is_read_cell_by_cell_with_its_quotes() {
        let (rows, lines, cut) = parse("name,note\n\"Venus, the second\",\"says \"\"hot\"\"\"\nEarth,\"two\nlines\"\nMars\n", ',');
        assert_eq!(rows, [vec!["name", "note"], vec!["Venus, the second", "says \"hot\""], vec!["Earth", "two\nlines"], vec!["Mars"]]);
        assert_eq!(lines, [0, 1, 2, 4]);
        assert!(!cut);
        assert_eq!(separator("a.csv", "a;b;c\n"), ';');
        assert_eq!(separator("a.tsv", "a,b\n"), '\t');
        // A quote never closed holds the rest, and nothing is lost or panics.
        let (rows, ..) = parse("a,\"b\nc", ',');
        assert_eq!(rows, [vec!["a", "b\nc"]]);
    }
}
