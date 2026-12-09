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

/// Something a program did that is not drawn: it happens once, when the
/// program's bytes are fed, and is never part of a snapshot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// Bytes for the program: the answers to its queries, in order.
    Reply(Vec<u8>),
    Bell,
}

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
                top: 0,
                bottom: rows as usize - 1,
                modes: Modes::default(),
                saved: None,
                tabs: (0..cols as usize).map(|col| col % 8 == 0).collect(),
                last: None,
                events: Vec::new(),
            },
        }
    }

    /// Applies bytes written by the program.
    pub fn feed(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.parser.advance(byte, &mut self.grid);
        }
    }

    /// Gives the screen a new size, as when its window is resized. Rows are
    /// cut or extended; rows leave for history from the top when the screen
    /// gets shorter, after blank rows below the cursor, and come back from
    /// history when it gets taller. The scroll region becomes the whole
    /// screen again, as in xterm.
    pub fn resize(&mut self, cols: u16, rows: u16) {
        let g = &mut self.grid;
        let (cols, rows) = (usize::from(cols.max(1)), usize::from(rows.max(1)));
        let old_cols = g.cols();
        if (cols, rows) == (old_cols, g.cells.len()) {
            return;
        }
        if cols != old_cols {
            for row in g.cells.iter_mut().chain(g.history.iter_mut()) {
                row.resize(cols, Cell::BLANK);
            }
            g.tabs = (0..cols).map(|col| g.tabs.get(col).copied().unwrap_or(col % 8 == 0)).collect();
            if g.col >= cols {
                g.col = cols - 1;
            }
        }
        // A resize comes between the character and any REP after it.
        g.last = None;
        while g.cells.len() > rows && g.row + 1 < g.cells.len() && g.cells.last().is_some_and(|r| r.iter().all(|c| *c == Cell::BLANK)) {
            g.cells.pop();
        }
        while g.cells.len() > rows {
            let gone = g.cells.remove(0);
            if g.history.len() == HISTORY_ROWS {
                g.history.pop_front();
            }
            g.history.push_back(gone);
            g.row = g.row.saturating_sub(1);
        }
        while g.cells.len() < rows {
            match g.history.pop_back() {
                Some(row) => {
                    g.cells.insert(0, row);
                    g.row += 1;
                }
                None => g.cells.push(vec![Cell::BLANK; cols]),
            }
        }
        (g.top, g.bottom) = (0, rows - 1);
        if let Some(saved) = &mut g.saved {
            saved.row = saved.row.min(rows - 1);
            saved.col = saved.col.min(cols);
        }
    }

    /// The text of each visible row, without trailing blanks.
    pub fn rows(&self) -> Vec<String> {
        self.grid.cells.iter().map(|r| text(r)).collect()
    }

    /// What happened since the last call, oldest first. Replies must reach
    /// the program; a screen rebuilt from old bytes drops what it gets here.
    pub fn take_events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.grid.events)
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
        let default_tabs = g.tabs.iter().enumerate().all(|(col, &stop)| stop == (col % 8 == 0));
        if !default_tabs {
            out.extend_from_slice(b"\x1b[3g");
            for col in (0..g.cols()).filter(|&col| g.tabs[col]) {
                out.extend_from_slice(format!("\x1b[1;{}H\x1bH", col + 1).as_bytes());
            }
        }
        // Set after the rows, which were written with the whole screen
        // scrolling; it moves the cursor, which is placed next.
        if (g.top, g.bottom) != (0, g.cells.len() - 1) {
            out.extend_from_slice(format!("\x1b[{};{}r", g.top + 1, g.bottom + 1).as_bytes());
        }
        let mut origin = false;
        if let Some(saved) = g.saved {
            g.write_place(&mut out, &mut style, &mut origin, saved.origin, saved.row, saved.col);
            if style != saved.pen {
                write_sgr(&mut out, &saved.pen);
                style = saved.pen;
            }
            out.extend_from_slice(b"\x1b7");
        }
        g.write_place(&mut out, &mut style, &mut origin, g.modes.origin, g.row, g.col);
        if style != g.pen {
            write_sgr(&mut out, &g.pen);
        }
        // Last, so that none of them changed how the rows were written.
        let modes = [(g.modes.insert, "\x1b[4h"), (g.modes.newline, "\x1b[20h"), (!g.modes.autowrap, "\x1b[?7l")];
        for (set, sequence) in modes {
            if set {
                out.extend_from_slice(sequence.as_bytes());
            }
        }
        // REP repeats the character just printed: print it again, last, in
        // place. In insert mode a deletion first makes room for it.
        if let Some((c, col)) = g.last {
            let first = if g.modes.origin { g.top } else { 0 };
            out.extend_from_slice(format!("\x1b[{};{}H", g.row - first + 1, col + 1).as_bytes());
            if g.modes.insert {
                out.extend_from_slice(b"\x1b[P");
            }
            let mut utf8 = [0; 4];
            out.extend_from_slice(c.encode_utf8(&mut utf8).as_bytes());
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
    /// The scroll region: the first and last rows that scrolling moves.
    top: usize,
    bottom: usize,
    modes: Modes,
    /// What DECSC saved for DECRC.
    saved: Option<Saved>,
    /// The tab stops, one flag per column.
    tabs: Vec<bool>,
    /// The character just printed and its column, which REP repeats;
    /// anything else in between forgets it.
    last: Option<(char, usize)>,
    /// What happened since the events were last taken.
    events: Vec<Event>,
}

/// The cursor as DECSC saves it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Saved {
    row: usize,
    /// One past the last column keeps a pending wrap.
    col: usize,
    pen: Style,
    origin: bool,
}

/// The modes programs set with SM, RM, DECSET and DECRST.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Modes {
    /// DECOM: positions count from the scroll region, which holds the cursor.
    origin: bool,
    /// DECAWM: text reaching the right edge continues on the next row.
    autowrap: bool,
    /// IRM: text pushes the rest of its row right instead of replacing it.
    insert: bool,
    /// LNM: a line feed also returns the carriage.
    newline: bool,
}

impl Default for Modes {
    fn default() -> Self {
        Self { origin: false, autowrap: true, insert: false, newline: false }
    }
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

    /// Writes what puts the cursor at `row`, `col` (one past the last column
    /// for a pending wrap) with origin mode as `origin`, given the origin
    /// mode of the screen being written to.
    fn write_place(&self, out: &mut Vec<u8>, style: &mut Style, now: &mut bool, origin: bool, row: usize, col: usize) {
        if origin != *now {
            out.extend_from_slice(if origin { b"\x1b[?6h" } else { b"\x1b[?6l" });
            *now = origin;
        }
        let first = if origin { self.top } else { 0 };
        let cols = self.cols();
        out.extend_from_slice(format!("\x1b[{};{}H", row.saturating_sub(first) + 1, col.min(cols - 1) + 1).as_bytes());
        if col == cols {
            // A pending wrap is re-armed by printing the last cell again.
            write_char(out, &self.cells[row][cols - 1], style);
        }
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

    /// Moves the cursor to a position a program named: counted from the
    /// scroll region, and held inside it, in origin mode.
    fn place(&mut self, row: usize, col: usize) {
        match self.modes.origin {
            true => self.go_to((self.top + row).min(self.bottom), col),
            false => self.go_to(row, col),
        }
    }

    /// The row `n` above the cursor: a cursor inside the region or below it
    /// stops at its top margin.
    fn up(&self, n: usize) -> usize {
        let limit = if self.row >= self.top { self.top } else { 0 };
        self.row.saturating_sub(n).max(limit)
    }

    /// The row `n` below the cursor: a cursor inside the region or above it
    /// stops at its bottom margin.
    fn down(&self, n: usize) -> usize {
        let limit = if self.row <= self.bottom { self.bottom } else { self.cells.len() - 1 };
        (self.row + n).min(limit)
    }

    fn set_private_mode(&mut self, mode: u16, on: bool) {
        match mode {
            6 => {
                self.modes.origin = on;
                self.place(0, 0);
            }
            7 => self.modes.autowrap = on,
            _ => {}
        }
    }

    /// Queues bytes for the program, joined to a reply queued just before.
    fn reply(&mut self, bytes: &[u8]) {
        match self.events.last_mut() {
            Some(Event::Reply(queued)) => queued.extend_from_slice(bytes),
            _ => self.events.push(Event::Reply(bytes.to_vec())),
        }
    }

    /// Forward `n` tab stops; without one ahead, to the last column.
    fn tab_forward(&mut self, n: usize) {
        let cols = self.cols();
        for _ in 0..n {
            if self.col + 1 >= cols {
                break;
            }
            self.col = (self.col + 1..cols).find(|&col| self.tabs[col]).unwrap_or(cols - 1);
        }
    }

    /// Back `n` tab stops; without one behind, to the first column.
    fn tab_back(&mut self, n: usize) {
        self.col = self.col.min(self.cols() - 1);
        for _ in 0..n {
            self.col = (0..self.col).rev().find(|&col| self.tabs[col]).unwrap_or(0);
        }
    }

    fn save_cursor(&mut self) {
        let (row, col, pen, origin) = (self.row, self.col, self.pen, self.modes.origin);
        self.saved = Some(Saved { row, col, pen, origin });
    }

    /// Restores what DECSC saved, or goes home with the default pen.
    fn restore_cursor(&mut self) {
        let saved = self.saved.unwrap_or(Saved { row: 0, col: 0, pen: Style::DEFAULT, origin: false });
        self.row = saved.row.min(self.cells.len() - 1);
        self.col = saved.col.min(self.cols());
        self.pen = saved.pen;
        self.modes.origin = saved.origin;
    }

    fn go_to_row(&mut self, row: usize) {
        self.go_to(row, self.col.min(self.cols() - 1));
    }

    fn go_to_col(&mut self, col: usize) {
        self.go_to(self.row, col);
    }

    /// Down one row, scrolling the region when at its bottom; any pending
    /// wrap is dropped.
    fn line_feed(&mut self) {
        self.col = self.col.min(self.cols() - 1);
        if self.row == self.bottom {
            self.scroll_up(1);
        } else if self.row + 1 < self.cells.len() {
            self.row += 1;
        }
    }

    /// Up one row, scrolling the region down when at its top.
    fn reverse_index(&mut self) {
        self.col = self.col.min(self.cols() - 1);
        if self.row == self.top {
            self.scroll_down(1);
        } else {
            self.row = self.row.saturating_sub(1);
        }
    }

    /// Moves the region's rows up by `n`, bringing in blank rows at its
    /// bottom. Rows leaving a region that starts at the top of the screen
    /// go to history.
    fn scroll_up(&mut self, n: usize) {
        let (top, bottom) = (self.top, self.bottom);
        let blank = vec![self.blank(); self.cols()];
        for _ in 0..n.min(bottom - top + 1) {
            let gone = self.cells.remove(top);
            if top == 0 {
                if self.history.len() == HISTORY_ROWS {
                    self.history.pop_front();
                }
                self.history.push_back(gone);
            }
            self.cells.insert(bottom, blank.clone());
        }
    }

    /// Moves rows `from..=bottom` of the region down by `n`, bringing in
    /// blank rows at `from`; rows pushed past the bottom are lost.
    fn scroll_down_from(&mut self, from: usize, n: usize) {
        let blank = vec![self.blank(); self.cols()];
        for _ in 0..n.min(self.bottom - from + 1) {
            self.cells.remove(self.bottom);
            self.cells.insert(from, blank.clone());
        }
    }

    fn scroll_down(&mut self, n: usize) {
        self.scroll_down_from(self.top, n);
    }

    /// Removes `n` rows at `from`, pulling the rest of the region up.
    fn delete_rows(&mut self, from: usize, n: usize) {
        let blank = vec![self.blank(); self.cols()];
        for _ in 0..n.min(self.bottom - from + 1) {
            self.cells.remove(from);
            self.cells.insert(self.bottom, blank.clone());
        }
    }

    fn in_region(&self) -> bool {
        (self.top..=self.bottom).contains(&self.row)
    }
}

impl Actions for Grid {
    fn esc(&mut self, intermediate: Option<u8>, action: u8) {
        self.last = None;
        match (intermediate, action) {
            (None, b'H') => {
                let col = self.col.min(self.cols() - 1);
                self.tabs[col] = true;
            }
            (None, b'D') => self.line_feed(),
            (None, b'E') => {
                self.line_feed();
                self.col = 0;
            }
            (None, b'M') => self.reverse_index(),
            (None, b'7') => self.save_cursor(),
            (None, b'8') => self.restore_cursor(),
            _ => {}
        }
    }

    fn print(&mut self, c: char) {
        let cols = self.cols();
        if self.col == cols {
            match self.modes.autowrap {
                true => {
                    self.line_feed();
                    self.col = 0;
                }
                false => self.col = cols - 1,
            }
        }
        let row = &mut self.cells[self.row];
        if self.modes.insert {
            row[self.col..].rotate_right(1);
        }
        row[self.col] = Cell { ch: c, style: self.pen };
        self.last = Some((c, self.col));
        if self.col + 1 < cols || self.modes.autowrap {
            self.col += 1;
        }
    }

    fn execute(&mut self, control: u8) {
        self.last = None;
        match control {
            0x07 => self.events.push(Event::Bell),
            0x08 => self.col = self.col.min(self.cols() - 1).saturating_sub(1),
            b'\t' => self.tab_forward(1),
            b'\r' => self.col = 0,
            b'\n' | 0x0b | 0x0c => {
                self.line_feed();
                if self.modes.newline {
                    self.col = 0;
                }
            }
            _ => {}
        }
    }

    fn csi(&mut self, seq: &Csi, action: u8) {
        // The count or position most sequences take: 1 when left out.
        let n = usize::from(seq.param(0, 1));
        let last = self.last.take();
        match (seq.private, action) {
            (None, b'b') => {
                if let Some((c, _)) = last {
                    for _ in 0..n.min(usize::from(u16::MAX)) {
                        self.print(c);
                    }
                }
            }
            (None, b'c') if seq.get(0) == 0 => self.reply(b"\x1b[?62;22c"),
            (Some(b'>'), b'c') if seq.get(0) == 0 => self.reply(b"\x1b[>1;1;0c"),
            (None, b'n') => match seq.get(0) {
                5 => self.reply(b"\x1b[0n"),
                6 => {
                    let first = if self.modes.origin { self.top } else { 0 };
                    let position = format!("\x1b[{};{}R", self.row - first + 1, self.col.min(self.cols() - 1) + 1);
                    self.reply(position.as_bytes());
                }
                _ => {}
            },
            (Some(b'>'), b'q') if seq.get(0) == 0 => {
                self.reply(concat!("\x1bP>|Moonship ", env!("CARGO_PKG_VERSION"), "\x1b\\").as_bytes());
            }
            (None, b'I') => self.tab_forward(n),
            (None, b'Z') => self.tab_back(n),
            (None, b'g') => match seq.get(0) {
                0 => {
                    let col = self.col.min(self.cols() - 1);
                    self.tabs[col] = false;
                }
                3 => self.tabs.fill(false),
                _ => {}
            },
            (None, b'@') => {
                let (col, blank) = (self.col.min(self.cols() - 1), self.blank());
                let row = &mut self.cells[self.row][col..];
                let n = n.min(row.len());
                row.rotate_right(n);
                row[..n].fill(blank);
                self.col = col;
            }
            (None, b'P') => {
                let (col, blank) = (self.col.min(self.cols() - 1), self.blank());
                let row = &mut self.cells[self.row][col..];
                let n = n.min(row.len());
                row.rotate_left(n);
                let len = row.len();
                row[len - n..].fill(blank);
                self.col = col;
            }
            (None, b'H' | b'f') => self.place(usize::from(seq.param(0, 1)) - 1, usize::from(seq.param(1, 1)) - 1),
            (None, b'A') => self.go_to_row(self.up(n)),
            (None, b'B' | b'e') => self.go_to_row(self.down(n)),
            (None, b'C' | b'a') => self.go_to_col(self.col.min(self.cols() - 1) + n),
            (None, b'D') => self.go_to_col(self.col.min(self.cols() - 1).saturating_sub(n)),
            (None, b'E') => self.go_to(self.down(n), 0),
            (None, b'F') => self.go_to(self.up(n), 0),
            (None, b'G' | b'`') => self.go_to_col(n - 1),
            (None, b'd') => self.place(n - 1, self.col.min(self.cols() - 1)),
            (None, b'h' | b'l') => {
                for i in 0..seq.len() {
                    match seq.get(i) {
                        4 => self.modes.insert = action == b'h',
                        20 => self.modes.newline = action == b'h',
                        _ => {}
                    }
                }
            }
            (None, b's') => self.save_cursor(),
            (None, b'u') => self.restore_cursor(),
            (Some(b'?'), b'h' | b'l') => {
                for i in 0..seq.len() {
                    self.set_private_mode(seq.get(i), action == b'h');
                }
            }
            (None, b'J') => self.erase_display(seq.get(0)),
            (None, b'K') => self.erase_line(seq.get(0)),
            (None, b'X') => {
                let col = self.col.min(self.cols() - 1);
                self.erase(self.row, col, col + n);
            }
            (None, b'm') => self.sgr(seq),
            (None, b'r') => {
                let rows = self.cells.len();
                let top = usize::from(seq.param(0, 1)) - 1;
                let bottom = usize::from(seq.param(1, rows as u16)).min(rows) - 1;
                if top < bottom {
                    (self.top, self.bottom) = (top, bottom);
                    self.place(0, 0);
                }
            }
            (None, b'S') => self.scroll_up(n),
            (None, b'T') => self.scroll_down(n),
            (None, b'L') if self.in_region() => {
                self.scroll_down_from(self.row, n);
                self.col = 0;
            }
            (None, b'M') if self.in_region() => {
                self.delete_rows(self.row, n);
                self.col = 0;
            }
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
