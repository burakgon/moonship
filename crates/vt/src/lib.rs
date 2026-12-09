//! Moonship's terminal engine: bytes from a program go in, a screen comes out.
#![forbid(unsafe_code)]

mod cell;
mod parser;

pub use cell::{Attrs, Cell, Color, Style, Underline};
use parser::{Actions, Csi, Parser};
use std::collections::VecDeque;

/// The most rows a Screen keeps above its top. Bounded, so that memory and
/// every snapshot stay bounded however long a program runs.
pub const HISTORY_ROWS: usize = 10_000;

/// The grid a program draws on by writing bytes to its terminal.
#[derive(Debug)]
pub struct Screen {
    parser: Parser,
    grid: Grid,
}

impl Screen {
    pub fn new(cols: u16, rows: u16) -> Self {
        Self {
            parser: Parser::default(),
            grid: Grid {
                cells: vec![vec![Cell::BLANK; cols as usize]; rows as usize],
                history: VecDeque::new(),
                row: 0,
                col: 0,
                pen: Style::DEFAULT,
            },
        }
    }

    /// Applies bytes written by the program.
    pub fn feed(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.parser.advance(byte, &mut self.grid);
        }
    }

    /// The text of each visible row, without trailing blanks.
    pub fn rows(&self) -> Vec<String> {
        self.grid.cells.iter().map(|r| text(r)).collect()
    }

    /// Where the next character will appear: the row, and the column the
    /// cursor is drawn in.
    pub fn cursor(&self) -> Cursor {
        let g = &self.grid;
        Cursor { row: g.row, col: g.col.min(g.cols() - 1) }
    }

    /// Columns and rows.
    pub fn size(&self) -> (u16, u16) {
        (self.grid.cols() as u16, self.grid.cells.len() as u16)
    }

    /// How many rows have scrolled off the top and are kept.
    pub fn history_len(&self) -> usize {
        self.grid.history.len()
    }

    /// The cells of a row that has scrolled off the top, oldest first.
    pub fn history_line(&self, i: usize) -> Vec<Cell> {
        self.grid.history[i].clone()
    }

    /// The cells of a visible row, counted from 0 at the top.
    pub fn line(&self, row: usize) -> &[Cell] {
        &self.grid.cells[row]
    }

    /// The text of each row that has scrolled off the top, oldest first.
    pub fn history(&self) -> Vec<String> {
        self.grid.history.iter().map(|r| text(r)).collect()
    }

    /// Bytes that bring a new screen of the same size to this one's state.
    /// They are ordinary terminal output, so every later version of the
    /// engine can read them.
    pub fn snapshot(&self) -> Vec<u8> {
        let g = &self.grid;
        let mut out = Vec::new();
        let mut style = Style::DEFAULT;
        for (i, row) in g.history.iter().chain(g.cells.iter()).enumerate() {
            if i > 0 {
                // A row scrolled in takes the pen's background: the rebuilt
                // screen must scroll in plain rows, as the original did.
                if style.bg != Color::Default {
                    style = Style::DEFAULT;
                    out.extend_from_slice(b"\x1b[0m");
                }
                out.extend_from_slice(b"\r\n");
            }
            let end = row.iter().rposition(|cell| *cell != Cell::BLANK).map_or(0, |last| last + 1);
            for cell in &row[..end] {
                write_char(&mut out, cell, &mut style);
            }
        }
        if g.col < g.cols() {
            out.extend_from_slice(format!("\x1b[{};{}H", g.row + 1, g.col + 1).as_bytes());
        } else {
            // A pending wrap is re-armed by printing the last cell again.
            out.extend_from_slice(format!("\x1b[{};{}H", g.row + 1, g.cols()).as_bytes());
            write_char(&mut out, &g.cells[g.row][g.cols() - 1], &mut style);
        }
        if style != g.pen {
            write_sgr(&mut out, &g.pen);
        }
        out.extend(self.parser.pending());
        out
    }
}

/// Prints one cell, first changing the pen if the cell needs another style.
fn write_char(out: &mut Vec<u8>, cell: &Cell, style: &mut Style) {
    if cell.style != *style {
        write_sgr(out, &cell.style);
        *style = cell.style;
    }
    let mut utf8 = [0; 4];
    out.extend_from_slice(cell.ch.encode_utf8(&mut utf8).as_bytes());
}

/// The SGR sequence that sets the pen to `style` from any pen.
fn write_sgr(out: &mut Vec<u8>, style: &Style) {
    out.extend_from_slice(b"\x1b[0");
    let attrs = [
        (Attrs::BOLD, "1"),
        (Attrs::DIM, "2"),
        (Attrs::ITALIC, "3"),
        (Attrs::BLINK, "5"),
        (Attrs::INVERSE, "7"),
        (Attrs::HIDDEN, "8"),
        (Attrs::STRIKE, "9"),
        (Attrs::OVERLINE, "53"),
    ];
    for (attr, code) in attrs {
        if style.attrs.contains(attr) {
            out.push(b';');
            out.extend_from_slice(code.as_bytes());
        }
    }
    let underline = match style.underline {
        Underline::None => "",
        Underline::Single => ";4",
        Underline::Double => ";4:2",
        Underline::Curly => ";4:3",
        Underline::Dotted => ";4:4",
        Underline::Dashed => ";4:5",
    };
    out.extend_from_slice(underline.as_bytes());
    let color = match style.fg {
        Color::Default => String::new(),
        Color::Indexed(n @ 0..8) => format!(";{}", 30 + n),
        Color::Indexed(n @ 8..16) => format!(";{}", 90 + n - 8),
        Color::Indexed(n) => format!(";38;5;{n}"),
        Color::Rgb(r, g, b) => format!(";38;2;{r};{g};{b}"),
    };
    out.extend_from_slice(color.as_bytes());
    let color = match style.bg {
        Color::Default => String::new(),
        Color::Indexed(n @ 0..8) => format!(";{}", 40 + n),
        Color::Indexed(n @ 8..16) => format!(";{}", 100 + n - 8),
        Color::Indexed(n) => format!(";48;5;{n}"),
        Color::Rgb(r, g, b) => format!(";48;2;{r};{g};{b}"),
    };
    out.extend_from_slice(color.as_bytes());
    let color = match style.underline_color {
        Color::Default => String::new(),
        Color::Indexed(n) => format!(";58:5:{n}"),
        Color::Rgb(r, g, b) => format!(";58:2::{r}:{g}:{b}"),
    };
    out.extend_from_slice(color.as_bytes());
    out.push(b'm');
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cursor {
    pub row: usize,
    pub col: usize,
}

#[derive(Debug)]
struct Grid {
    cells: Vec<Vec<Cell>>,
    history: VecDeque<Vec<Cell>>,
    row: usize,
    /// One past the last column means a wrap is pending: the grid wraps
    /// only when more text follows.
    col: usize,
    /// The style of the text printed next.
    pen: Style,
}

impl Grid {
    fn cols(&self) -> usize {
        self.cells[0].len()
    }

    /// Moves the cursor, which always stays on the screen; any pending wrap
    /// is dropped.
    fn go_to(&mut self, row: usize, col: usize) {
        self.row = row.min(self.cells.len() - 1);
        self.col = col.min(self.cols() - 1);
    }

    /// What erasing leaves: a blank in the pen's background color, and no
    /// other part of its style.
    fn blank(&self) -> Cell {
        Cell { ch: ' ', style: Style { bg: self.pen.bg, ..Style::DEFAULT } }
    }

    /// Blanks columns `from..to` of a row, and drops any pending wrap.
    fn erase(&mut self, row: usize, from: usize, to: usize) {
        let blank = self.blank();
        let cols = self.cols();
        self.cells[row][from.min(cols)..to.min(cols)].fill(blank);
        self.col = self.col.min(cols - 1);
    }

    fn erase_line(&mut self, how: u16) {
        let (row, col, cols) = (self.row, self.col.min(self.cols() - 1), self.cols());
        match how {
            0 => self.erase(row, col, cols),
            1 => self.erase(row, 0, col + 1),
            2 => self.erase(row, 0, cols),
            _ => {}
        }
    }

    fn erase_display(&mut self, how: u16) {
        let (rows, cols) = (self.cells.len(), self.cols());
        match how {
            0 | 1 | 2 => {
                let lines = match how {
                    0 => self.row + 1..rows,
                    1 => 0..self.row,
                    _ => 0..rows,
                };
                for row in lines {
                    self.erase(row, 0, cols);
                }
                if how != 2 {
                    self.erase_line(how);
                }
            }
            3 => self.history.clear(),
            _ => {}
        }
    }

    fn go_to_row(&mut self, row: usize) {
        self.go_to(row, self.col.min(self.cols() - 1));
    }

    fn go_to_col(&mut self, col: usize) {
        self.go_to(self.row, col);
    }

    fn line_feed(&mut self) {
        if self.row + 1 < self.cells.len() {
            self.row += 1;
        } else {
            let cols = self.cols();
            let top = self.cells.remove(0);
            if self.history.len() == HISTORY_ROWS {
                self.history.pop_front();
            }
            self.history.push_back(top);
            let blank = self.blank();
            self.cells.push(vec![blank; cols]);
        }
    }
}

impl Actions for Grid {
    fn print(&mut self, c: char) {
        if self.col == self.cols() {
            self.col = 0;
            self.line_feed();
        }
        self.cells[self.row][self.col] = Cell { ch: c, style: self.pen };
        self.col += 1;
    }

    fn execute(&mut self, control: u8) {
        match control {
            b'\r' => self.col = 0,
            b'\n' => self.line_feed(),
            _ => {}
        }
    }

    fn csi(&mut self, seq: &Csi, action: u8) {
        // The count or position most sequences take: 1 when left out.
        let n = usize::from(seq.param(0, 1));
        match (seq.private, action) {
            (None, b'H' | b'f') => self.go_to(usize::from(seq.param(0, 1)) - 1, usize::from(seq.param(1, 1)) - 1),
            (None, b'A') => self.go_to_row(self.row.saturating_sub(n)),
            (None, b'B' | b'e') => self.go_to_row(self.row + n),
            (None, b'C' | b'a') => self.go_to_col(self.col.min(self.cols() - 1) + n),
            (None, b'D') => self.go_to_col(self.col.min(self.cols() - 1).saturating_sub(n)),
            (None, b'E') => self.go_to(self.row + n, 0),
            (None, b'F') => self.go_to(self.row.saturating_sub(n), 0),
            (None, b'G' | b'`') => self.go_to_col(n - 1),
            (None, b'd') => self.go_to_row(n - 1),
            (None, b'J') => self.erase_display(seq.get(0)),
            (None, b'K') => self.erase_line(seq.get(0)),
            (None, b'X') => {
                let col = self.col.min(self.cols() - 1);
                self.erase(self.row, col, col + n);
            }
            (None, b'm') => self.sgr(seq),
            _ => {}
        }
    }
}

impl Grid {
    /// Select Graphic Rendition: sets the pen.
    fn sgr(&mut self, seq: &Csi) {
        let n = seq.len();
        if n == 0 {
            self.pen = Style::DEFAULT;
        }
        let pen = &mut self.pen;
        let mut i = 0;
        while i < n {
            // A parameter and the sub-parameters after it are one group.
            let mut next = i + 1;
            while next < n && seq.is_sub(next) {
                next += 1;
            }
            let subs = next - i - 1;
            match seq.get(i) {
                0 => *pen = Style::DEFAULT,
                1 => pen.attrs.set(Attrs::BOLD, true),
                2 => pen.attrs.set(Attrs::DIM, true),
                3 => pen.attrs.set(Attrs::ITALIC, true),
                4 if subs == 0 => pen.underline = Underline::Single,
                4 => {
                    pen.underline = match seq.get(i + 1) {
                        0 => Underline::None,
                        1 => Underline::Single,
                        2 => Underline::Double,
                        3 => Underline::Curly,
                        4 => Underline::Dotted,
                        5 => Underline::Dashed,
                        _ => pen.underline,
                    }
                }
                5 | 6 => pen.attrs.set(Attrs::BLINK, true),
                7 => pen.attrs.set(Attrs::INVERSE, true),
                8 => pen.attrs.set(Attrs::HIDDEN, true),
                9 => pen.attrs.set(Attrs::STRIKE, true),
                21 => pen.underline = Underline::Double,
                22 => pen.attrs.set(Attrs::BOLD | Attrs::DIM, false),
                23 => pen.attrs.set(Attrs::ITALIC, false),
                24 => pen.underline = Underline::None,
                25 => pen.attrs.set(Attrs::BLINK, false),
                27 => pen.attrs.set(Attrs::INVERSE, false),
                28 => pen.attrs.set(Attrs::HIDDEN, false),
                29 => pen.attrs.set(Attrs::STRIKE, false),
                p @ 30..=37 => pen.fg = Color::Indexed((p - 30) as u8),
                39 => pen.fg = Color::Default,
                p @ 40..=47 => pen.bg = Color::Indexed((p - 40) as u8),
                49 => pen.bg = Color::Default,
                53 => pen.attrs.set(Attrs::OVERLINE, true),
                55 => pen.attrs.set(Attrs::OVERLINE, false),
                59 => pen.underline_color = Color::Default,
                p @ 90..=97 => pen.fg = Color::Indexed((p - 90 + 8) as u8),
                p @ 100..=107 => pen.bg = Color::Indexed((p - 100 + 8) as u8),
                which @ (38 | 48 | 58) => {
                    let color = if subs > 0 {
                        extended_color(seq, i + 1, next, true)
                    } else {
                        // The semicolon form: the color takes the parameters after it.
                        let (color, used) = extended_color_semicolons(seq, i + 1);
                        next = i + 1 + used;
                        color
                    };
                    if let Some(color) = color {
                        match which {
                            38 => pen.fg = color,
                            48 => pen.bg = color,
                            _ => pen.underline_color = color,
                        }
                    }
                }
                _ => {}
            }
            i = next;
        }
    }
}

/// The color named by parameters `from..to`: `5:index` or `2:r:g:b`, where
/// the colon form may put a color space before the components (ITU T.416).
fn extended_color(seq: &Csi, from: usize, to: usize, colons: bool) -> Option<Color> {
    let value = |i: usize| u8::try_from(seq.get(i)).ok();
    match (seq.get(from), to - from) {
        (5, 2..) => value(from + 1).map(Color::Indexed),
        (2, count @ 4..) => {
            let first = if colons && count >= 5 { from + 2 } else { from + 1 };
            Some(Color::Rgb(value(first)?, value(first + 1)?, value(first + 2)?))
        }
        _ => None,
    }
}

/// The semicolon form of an extended color, and how many parameters it used.
fn extended_color_semicolons(seq: &Csi, from: usize) -> (Option<Color>, usize) {
    let used = match seq.get(from) {
        5 => 2,
        2 => 4,
        _ => 1,
    };
    let to = (from + used).min(seq.len());
    (extended_color(seq, from, to, false), to - from)
}

fn text(row: &[Cell]) -> String {
    row.iter().map(|cell| cell.ch).collect::<String>().trim_end().to_owned()
}
