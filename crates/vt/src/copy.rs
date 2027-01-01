//! Copy mode. A position is a row as history_total numbers it, then a
//! column. Only the row being read needs decoding, even for a long count.

use crate::output::Row;
use crate::{Cell, Grid, Screen};

/// A row number and a column.
type Point = (u64, usize);

/// A step the Core can take from copy mode's cursor in a Terminal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Motion {
    /// Keep the cursor on a cell that still exists.
    Stay,
    /// One character left on this row, across a wide character in one step.
    Left,
    /// One character right on this row.
    Right,
    /// The preceding row, keeping the column.
    Up,
    /// The next row, keeping the column.
    Down,
    /// The next word's start. Punctuation is a word of its own.
    WordForward,
    /// This word's start, or the preceding word's if already there.
    WordBackward,
    /// The next end of a word.
    WordEnd,
    /// The next word's start, with only blanks separating words.
    BigWordForward,
    /// As WordBackward, with only blanks separating words.
    BigWordBackward,
    /// As WordEnd, with only blanks separating words.
    BigWordEnd,
    /// The first column of this row.
    LineStart,
    /// The first text of this row, or column zero if blank.
    FirstNonBlank,
    /// The last text of this row, or column zero if blank.
    LineEnd,
    /// The first row still kept.
    HistoryTop,
    /// The last row of the screen.
    HistoryBottom,
    /// The preceding blank row, keeping the column.
    ParagraphBackward,
    /// The next blank row, keeping the column.
    ParagraphForward,
    /// The character looked for along this line, one short if `till`.
    Char { forward: bool, till: bool },
}

/// Which cells two ends select, for drawing and for copying.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    /// Every cell from one end through the other.
    Cells,
    /// Whole rows, from the first selected row through the last.
    Rows,
    /// The rectangle with the two ends at opposite corners.
    Block,
}

impl Shape {
    /// The first and last columns selected on a row between the two ends.
    /// Drawing and copying agree even when the ends crossed.
    pub fn columns(self, a: Point, b: Point, row: u64, cols: usize) -> (usize, usize) {
        let (start, end) = (a.min(b), a.max(b));
        let last = cols - 1;
        match self {
            Self::Cells => (if row == start.0 { start.1 } else { 0 }, if row == end.0 { end.1 } else { last }),
            Self::Rows => (0, last),
            Self::Block => (a.1.min(b.1), a.1.max(b.1)),
        }
    }
}

impl Screen {
    /// The rows available to copy mode, end excluded. A program on the
    /// alternate screen has only the rows it shows.
    pub fn copy_rows(&self) -> (u64, u64) {
        let g = &self.grid;
        let start = if g.underneath.is_some() { g.history_total } else { self.history_start() };
        (start, g.history_total + g.cells.len() as u64)
    }

    /// Where a motion repeated `count` times goes. Only f, F, t and T use
    /// `text`, the character to look for.
    pub fn copy_motion(&self, from: Point, motion: Motion, count: u32, text: &str) -> Point {
        use Motion::*;
        let mut read = Reader::new(self);
        let (row, col) = read.clamp(from);
        let count = count.max(1);
        match motion {
            Stay => (row, col),
            Left | Right => {
                let (cells, _) = read.row(row);
                let mut at = col;
                for _ in 0..count {
                    if motion == Left {
                        if at == 0 { break }
                        at = head(cells, at - 1);
                    } else {
                        let next = at + cells[at].width().max(1);
                        if next >= cells.len() { break }
                        at = next;
                    }
                }
                (row, at)
            }
            Up => read.clamp((row.saturating_sub(u64::from(count)), col)),
            Down => read.clamp((row.saturating_add(u64::from(count)), col)),
            HistoryTop => read.clamp((read.first, col)),
            HistoryBottom => read.clamp((read.end - 1, col)),
            LineStart => (row, 0),
            FirstNonBlank | LineEnd => {
                let (cells, grid) = read.row(row);
                let has_text = |cell: &Cell| !grid.said(cell).trim().is_empty();
                let col = if motion == LineEnd { cells.iter().rposition(has_text) } else { cells.iter().position(has_text) };
                (row, col.unwrap_or(0))
            }
            ParagraphBackward | ParagraphForward => read.paragraph((row, col), motion == ParagraphForward, count),
            Char { forward, till } => read.jump((row, col), forward, till, count, text),
            WordForward | WordBackward | WordEnd | BigWordForward | BigWordBackward | BigWordEnd => read.word((row, col), motion, count),
        }
    }

    /// Text selected in either direction, including both ends. A rectangle
    /// has a line per row. Other selections join the rows autowrap made of
    /// a line, keeping its spaces but leaving out a wide character's spacer.
    /// Rows no longer kept are left out: where none of it is, there is none.
    pub fn copy_text(&self, a: Point, b: Point, shape: Shape) -> String {
        self.text_read(Reader::new(self), a, b, shape)
    }

    /// The same of the history and the main screen, also while a program
    /// shows the alternate one, over which a window can show the history.
    pub fn history_text(&self, a: Point, b: Point, shape: Shape) -> String {
        self.text_read(Reader::of_main(self), a, b, shape)
    }

    fn text_read(&self, mut read: Reader, a: Point, b: Point, shape: Shape) -> String {
        let cols = self.grid.cols();
        let (a, b) = ((a.0, a.1.min(cols - 1)), (b.0, b.1.min(cols - 1)));
        let last_row = a.0.max(b.0).min(read.end - 1);
        let mut text = String::new();
        let mut spacer = false;
        for row in a.0.min(b.0).max(read.first)..=last_row {
            let (first, last) = shape.columns(a, b, row, cols);
            let join = shape != Shape::Block && row < last_row && read.wrapped(row);
            let (cells, grid) = read.row(row);
            if spacer && cells[0].width() == 2 {
                text.pop();
            }
            for cell in &cells[head(cells, first)..=last] {
                text.push_str(grid.said(cell));
            }
            spacer = join && cells[cols - 1].unwrapped() == Cell::BLANK;
            if !join {
                text.truncate(text.trim_end_matches(|c: char| c != '\n' && c.is_whitespace()).len());
                if row < last_row {
                    text.push('\n');
                }
            }
        }
        text
    }
}

/// The first column of a character, even if given its second.
fn head(cells: &[Cell], col: usize) -> usize {
    if col > 0 && cells[col].width() == 0 { col - 1 } else { col }
}

/// Whether the first text in a history row rules out a blank row. Only
/// skip spaces and the changes of pen `write_sgr` makes. For a link or
/// anything in doubt, let the row decoder tell.
fn starts_with_text(a: &[u8], b: &[u8]) -> bool {
    let mut bytes = a.iter().chain(b).copied();
    while let Some(byte) = bytes.next() {
        match byte {
            b' ' => {}
            0x1b if bytes.next() == Some(b'[') => {
                if bytes.by_ref().find(|&b| !matches!(b, b'0'..=b'9' | b';' | b':')) != Some(b'm') {
                    return false;
                }
            }
            0x00..=0x7f => return byte.is_ascii_graphic(),
            _ => {
                // Decode the first character before deciding. A wide
                // space, for instance, still needs the rest of the row.
                let mut buf = [byte; 4];
                let Some(word) = buf.get_mut(..byte.leading_ones() as usize) else { return false };
                for next in &mut word[1..] {
                    let Some(b) = bytes.next() else { return false };
                    *next = b;
                }
                let Ok(text) = str::from_utf8(word) else { return false };
                return text.chars().next().is_some_and(|c| !c.is_whitespace() && crate::unicode::width(c) != 0);
            }
        }
    }
    false
}

/// The rows available to a single motion or copy.
struct Reader<'a> {
    /// The Terminal whose rows are being read.
    screen: &'a Screen,
    /// The rows that follow its history: of the screen shown, or of the main
    /// one underneath it.
    cells: &'a [Row],
    /// The oldest row available on this screen.
    first: u64,
    /// The row just past the last.
    end: u64,
    /// One row to read the bytes of the history back into cells.
    decoder: Option<Box<Screen>>,
    /// The number of the row already in the decoder.
    decoded: Option<u64>,
}

impl<'a> Reader<'a> {
    fn new(screen: &'a Screen) -> Self {
        let (first, end) = screen.copy_rows();
        Self { screen, cells: &screen.grid.cells, first, end, decoder: None, decoded: None }
    }

    /// The history and the main screen's rows, whichever screen is shown.
    fn of_main(screen: &'a Screen) -> Self {
        let g = &screen.grid;
        let cells = g.underneath.as_deref().map_or(&g.cells, |main| &main.cells);
        Self { screen, cells, first: screen.history_start(), end: g.history_total + cells.len() as u64, decoder: None, decoded: None }
    }

    fn row(&mut self, row: u64) -> (&[Cell], &Grid) {
        let g = &self.screen.grid;
        if let Some(n) = row.checked_sub(g.history_total) {
            return (&self.cells[n as usize], g);
        }
        let decoder = self.decoder.get_or_insert_with(|| Box::new(Screen::decoder(g.cols())));
        if self.decoded != Some(row) {
            let (a, b) = g.history.row((row - self.first) as usize);
            decoder.decode(a, b);
            self.decoded = Some(row);
        }
        (&decoder.grid.cells[0], &decoder.grid)
    }

    fn wrapped(&self, row: u64) -> bool {
        let g = &self.screen.grid;
        match row.checked_sub(g.history_total) {
            Some(n) => self.cells[n as usize].last().is_some_and(Cell::wrapped),
            None => g.history.wrapped((row - self.first) as usize),
        }
    }

    fn clamp(&mut self, (row, col): Point) -> Point {
        let row = row.min(self.end - 1).max(self.first);
        let col = col.min(self.screen.grid.cols() - 1);
        (row, if col == 0 { 0 } else { head(self.row(row).0, col) })
    }

    fn neighbor(&self, row: u64, forward: bool) -> Option<u64> {
        if forward { (row + 1 < self.end).then_some(row + 1) } else { (row > self.first).then(|| row - 1) }
    }

    fn paragraph(&mut self, from: Point, forward: bool, mut count: u32) -> Point {
        let (mut row, mut at) = (from.0, from);
        while let Some(next) = self.neighbor(row, forward) {
            row = next;
            if row < self.screen.history_total() {
                let (a, b) = self.screen.grid.history.row((row - self.first) as usize);
                if starts_with_text(a, b) {
                    continue;
                }
            }
            let (cells, grid) = self.row(row);
            if cells.iter().all(|cell| grid.said(cell).trim().is_empty()) {
                at = (row, from.1);
                count -= 1;
                if count == 0 { break }
            }
        }
        at
    }

    /// Walk each character once. A hard line end separates words and
    /// stops a character jump. A wrap does neither.
    fn walk(&mut self, from: Point, forward: bool, one_line: bool, mut visit: impl FnMut(Point, &str) -> bool) {
        let mut row = from.0;
        loop {
            let wrapped = self.wrapped(row);
            let (cells, _) = self.row(row);
            let last = cells.len() - 1;
            let possible_spacer = wrapped && cells[last].unwrapped() == Cell::BLANK;
            let spacer = possible_spacer && row + 1 < self.end && self.row(row + 1).0[0].width() == 2;
            let (cells, grid) = self.row(row);
            let mut end = cells.len() - usize::from(spacer);
            // Padding cannot match a space, but T from the padding may
            // stop just after the last character.
            let written = if one_line && !wrapped {
                cells.iter().rposition(|c| !grid.said(c).trim().is_empty()).map_or(0, |i| i + cells[i].width())
            } else {
                end
            };
            let start = if forward && row == from.0 { from.1 } else { 0 };
            if !forward && row == from.0 {
                end = end.min(from.1 + 1);
            }
            for i in start..end {
                let col = if forward { i } else { end - 1 - i };
                let text = if col < written { grid.said(&cells[col]) } else { "" };
                if cells[col].width() != 0 && visit((row, col), text) {
                    return;
                }
            }
            let Some(next) = self.neighbor(row, forward) else { break };
            if !self.wrapped(row.min(next)) && (one_line || visit((row, 0), "")) {
                break;
            }
            row = next;
        }
    }

    fn word(&mut self, from: Point, motion: Motion, mut count: u32) -> Point {
        use Motion::*;
        let big = matches!(motion, BigWordForward | BigWordBackward | BigWordEnd);
        let forward = !matches!(motion, WordBackward | BigWordBackward);
        let start = matches!(motion, WordForward | BigWordForward);
        let mut at = from;
        let mut previous = None;
        // Going back to a word's start and going on to its end are the
        // same walk in opposite directions. Both skip the cursor's cell.
        self.walk(from, forward, false, |pos, text| {
            if !start && pos == from && !text.is_empty() {
                return false;
            }
            let class = text.chars().next().filter(|c| !c.is_whitespace()).map(|c| !big && c.is_ascii_punctuation() && c != '_');
            if class != previous {
                if start && class.is_some() && pos != from {
                    at = pos;
                    count -= 1;
                } else if !start && previous.is_some() {
                    count -= 1;
                }
                previous = class;
            }
            if !start && class.is_some() && count != 0 {
                at = pos;
            }
            count == 0
        });
        at
    }

    fn jump(&mut self, from: Point, forward: bool, till: bool, mut count: u32, needle: &str) -> Point {
        let (mut at, mut previous) = (from, from);
        self.walk(from, forward, true, |pos, text| {
            // A stop short must advance, even on a repeat of t or T.
            if pos != from && (!till || previous != at) && !text.is_empty() && text == needle {
                at = if till { previous } else { pos };
                count -= 1;
            }
            previous = pos;
            count == 0
        });
        at
    }
}

#[test]
fn looking_for_a_blank_skips_whole_rows_of_colored_text_in_history() {
    let mut screen = Screen::new(80, 1);
    screen.feed("\x1b[31ma\x1b[32mb\r\n\x1b[33m日本\r\n".repeat(100).as_bytes());
    screen.feed(b"\x1b[34mend");
    let mut read = Reader::new(&screen);
    assert_eq!(read.paragraph((0, 3), true, 1), (0, 3));
    assert_eq!(read.paragraph((200, 3), false, 1), (200, 3));
    assert!(read.decoder.is_none());
}

#[test]
fn only_text_after_a_change_of_pen_can_rule_out_a_blank_row() {
    // The history's ring can split a row anywhere, even within the pen.
    for (row, text) in [
        ("word", true), ("\x1b[31ma", true), ("  \x1b[0;4:3m \x1b[32mx", true),
        ("\x1b[41m  \x1b[0m", false), ("\x1b[31", false), ("\x1b[2Jx", false),
        ("\x1b]8;;https://example.org\x1b\\  ", false), ("\x1b\\", false), (" \u{3000}", false),
        ("日", true), ("\x1b[38;5;1m日", true), ("\u{a0}", false), ("\u{200b}", false),
    ] {
        for split in 0..=row.len() {
            let (a, b) = row.as_bytes().split_at(split);
            assert_eq!(starts_with_text(a, b), text, "{row:?} split at {split}");
        }
    }
    for bytes in [&[0x80][..], &[0xff], &[0xe6, 0x97], &[0xe6, 0x20, 0x20]] {
        assert!(!starts_with_text(bytes, &[]));
    }
}

#[test]
fn paragraphs_go_to_the_same_rows_as_decoding_every_cell() {
    let mut seed = 0x6d6f_6f6e_7368_6970u64;
    let mut below = |limit: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed as usize % limit
    };
    // Let the history write the pen back out, including a pen with
    // enough settings to need more than one sequence.
    let pens = [
        "0", "41", "1;2;3;5;7;8;9;53", "4", "4:2", "4:3", "4:4", "4:5",
        "32;45", "94;101", "38;5;125;48;5;194", "38;2;1;2;3;48;2;240;250;255",
        "58:5:170", "58:2::23:45:67", "1;2;3;4:3;5;7;8;9;53m\x1b[38;2;1;2;3;48;5;172;58:2::10:20:30",
    ];
    let pieces = [" ", "     ", "\u{a0}", "\u{3000}", ".", "word", "日", "e\u{301}", "\u{301}", "👩‍💻"];
    for batch in 0..64 {
        let mut screen = Screen::new(64, 1);
        for row in 0..64 {
            let choices = if below(3) == 0 { 4 } else { pieces.len() };
            for _ in 0..1 + below(8) {
                let pen = pens[below(pens.len())];
                screen.feed(format!("\x1b[0m\x1b[{pen}m").as_bytes());
                let linked = below(5) == 0;
                if linked {
                    screen.feed(b"\x1b]8;;https://example.org/word\x1b\\");
                }
                screen.feed(pieces[below(choices)].as_bytes());
                if linked {
                    screen.feed(b"\x1b]8;;\x1b\\");
                }
            }
            screen.feed(b"\x1b[0m\r\n");
            assert_eq!(screen.history_total(), row + 1);
        }

        // The original test for a blank, made on the cells alone. The
        // scanner can leave any row to it but must never skip a blank.
        let mut read = Reader::new(&screen);
        let mut blanks = Vec::new();
        for row in 0..65 {
            let (cells, grid) = read.row(row);
            let blank = cells.iter().all(|cell| grid.said(cell).trim().is_empty());
            if blank {
                blanks.push(row);
            }
            if row < 64 {
                let (a, b) = screen.grid.history.row(row as usize);
                assert!(!starts_with_text(a, b) || !blank, "batch {batch}, row {row}, {a:?} {b:?}");
            }
        }
        for row in 0..65 {
            // A motion starts on the first cell of a wide character.
            let from = read.clamp((row, below(64)));
            for count in [1, 2 + below(7) as u32, u32::MAX] {
                for motion in [Motion::ParagraphForward, Motion::ParagraphBackward] {
                    let n = count as usize;
                    let target = if motion == Motion::ParagraphForward {
                        blanks.iter().copied().filter(|&r| r > row).take(n).last()
                    } else {
                        blanks.iter().rev().copied().filter(|&r| r < row).take(n).last()
                    };
                    let want = (target.unwrap_or(row), from.1);
                    assert_eq!(screen.copy_motion(from, motion, count, ""), want, "batch {batch}, {from:?}, {motion:?}, {count}");
                }
            }
        }
    }
}
