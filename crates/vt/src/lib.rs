//! Moonship's terminal engine: bytes from a program go in, a screen comes out.
#![forbid(unsafe_code)]

mod parser;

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
                cells: vec![vec![' '; cols as usize]; rows as usize],
                history: VecDeque::new(),
                row: 0,
                col: 0,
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
        for (i, row) in g.history.iter().chain(g.cells.iter()).enumerate() {
            if i > 0 {
                out.extend_from_slice(b"\r\n");
            }
            out.extend_from_slice(text(row).as_bytes());
        }
        if g.col < g.cols() {
            out.extend_from_slice(format!("\x1b[{};{}H", g.row + 1, g.col + 1).as_bytes());
        } else {
            // A pending wrap is re-armed by printing the last cell again.
            out.extend_from_slice(format!("\x1b[{};{}H", g.row + 1, g.cols()).as_bytes());
            let mut last = [0; 4];
            out.extend_from_slice(g.cells[g.row][g.cols() - 1].encode_utf8(&mut last).as_bytes());
        }
        out.extend(self.parser.pending());
        out
    }
}

/// The cursor's place on the visible rows, counted from 0.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cursor {
    pub row: usize,
    pub col: usize,
}

#[derive(Debug)]
struct Grid {
    cells: Vec<Vec<char>>,
    history: VecDeque<Vec<char>>,
    row: usize,
    /// One past the last column means a wrap is pending: the grid wraps
    /// only when more text follows.
    col: usize,
}

impl Grid {
    fn cols(&self) -> usize {
        self.cells[0].len()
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
            self.cells.push(vec![' '; cols]);
        }
    }
}

impl Actions for Grid {
    fn print(&mut self, c: char) {
        if self.col == self.cols() {
            self.col = 0;
            self.line_feed();
        }
        self.cells[self.row][self.col] = c;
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
        match (seq.private, action) {
            (None, b'H' | b'f') => {
                self.row = usize::from(seq.param(0, 1) - 1).min(self.cells.len() - 1);
                self.col = usize::from(seq.param(1, 1) - 1).min(self.cols() - 1);
            }
            _ => {}
        }
    }
}

fn text(row: &[char]) -> String {
    row.iter().collect::<String>().trim_end().to_owned()
}
