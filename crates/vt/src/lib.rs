//! Moonship's terminal engine: bytes from a program go in, a screen comes out.
#![forbid(unsafe_code)]

mod cell;
mod copy;
mod find;
mod graphics;
mod held;
mod inflate;
mod reflow;
mod input;
mod output;
mod paint;
mod parser;
mod prompts;
mod status;
mod unicode;
mod unicode_data;

pub use cell::{Attrs, Cell, Color, ColorKind, Link, Style, Underline};
pub use copy::{Motion, Shape};
pub use find::Finder;
pub use graphics::{IMAGE_BYTES, IMAGES_MAX, Image, ImageFormat, PLACES_MAX, Placed};
pub use held::{Held, PLACEHOLDER, is_placeholder};
pub use inflate::inflate;
pub use input::{Key, KeyAction, KeyEvent, Keypad, Modifiers, Mouse, MouseButton, MouseEvent, Wheel};
pub use paint::Painter;
pub use parser::STRING_MAX;
pub use status::{Kind, RECORDS_MAX, Record, Status};
pub use unicode::{cluster_width, graphemes, is_symbol};
pub use unicode_data::VERSION as UNICODE_VERSION;
use output::Row;
use parser::{Actions, Csi, Parser};
use std::collections::{HashMap, VecDeque};
use std::sync::OnceLock;

/// The number of the Moonship that this engine is in.
static VERSION: OnceLock<&str> = OnceLock::new();

/// Says the number of the Moonship that this engine is in, once, before the
/// first screen: a program that asks a terminal for its name is told it. The
/// engine has none of its own, or every version would compile it anew.
pub fn set_version(number: &'static str) {
    let _ = VERSION.set(number);
}

/// The bytes that are printable ASCII: text that takes one column each.
const PRINTABLE: std::ops::RangeInclusive<u8> = 0x20..=0x7e;

/// Every printable ASCII character, in order: a cell's text, taken by its
/// byte.
const PRINTABLE_TEXT: &str = " !\"#$%&'()*+,-./0123456789:;<=>?@ABCDEFGHIJKLMNOPQRSTUVWXYZ[\\]^_`abcdefghijklmnopqrstuvwxyz{|}~";

/// How many bytes at the start of `bytes` are printable ASCII: eight at a
/// time, finding the first byte outside `0x20..=0x7e` in the word that
/// stops it rather than scanning the rest byte by byte.
fn printable_run(bytes: &[u8]) -> usize {
    const LOW: u64 = 0x2020_2020_2020_2020;
    const ONE: u64 = 0x0101_0101_0101_0101;
    const HIGH: u64 = 0x8080_8080_8080_8080;
    let mut run = 0;
    for &chunk in bytes.as_chunks::<8>().0 {
        let word = u64::from_le_bytes(chunk);
        // A byte below 0x20, or 0xff, sets its bit 7 once 0x20 is taken
        // from it; one from 0x7f to 0xfe once 1 is added to it. Printable
        // bytes neither borrow nor carry, so the lowest bit set is in the
        // first byte that is not.
        let outside = (word.wrapping_sub(LOW) | word.wrapping_add(ONE)) & HIGH;
        if outside != 0 {
            return run + (outside.trailing_zeros() >> 3) as usize;
        }
        run += 8;
    }
    run + bytes[run..].iter().position(|byte| !PRINTABLE.contains(byte)).unwrap_or(bytes.len() - run)
}

/// The default number of complete lines kept above the screen. A line
/// can occupy many rows, each of which counts toward the byte limit.
pub const HISTORY_LINES: usize = 10_000;

/// The default byte limit for history, counting the bytes that draw
/// each row and [`HISTORY_ROW_BYTES`] for the row itself. Narrowing the
/// screen can cost more rows and push the oldest ones past this limit.
pub const HISTORY_BYTES: usize = 8 << 20;

/// What keeping a row of the history takes besides the bytes that draw it:
/// where they end, the columns it takes and whether it goes on in the
/// next. Counted in the history's bound, so that rows of a few bytes each,
/// as a narrow screen makes of long lines, cannot take its memory past it.
pub const HISTORY_ROW_BYTES: usize = std::mem::size_of::<Kept>();

/// The longest title a program can give its terminal, in bytes of UTF-8:
/// far more than a sidebar row shows.
pub const TITLE_MAX: usize = 1024;

/// The most code points a grapheme cluster keeps: more than the longest
/// emoji sequence, so that a cell's text stays bounded however many
/// combining marks a program piles on it.
pub const CLUSTER_MAX: usize = 32;

/// How many clusters a screen names before it renumbers them, forgetting
/// those no cell shows; it does again each time their number doubles.
const CLUSTERS_MIN: usize = 4096;

/// The most titles kept saved, as xterm keeps.
const TITLES_MAX: usize = 10;

/// What opens the APC a snapshot tells a window's colors in, as
/// `ESC _ moonship:colors=<foreground>,<background>,<cursor> ESC \`, each
/// six hexadecimal digits.
const COLORS: &str = "moonship:colors=";

/// The colors a window draws a screen with, which programs may ask: red,
/// green and blue each.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Colors {
    pub foreground: [u8; 3],
    pub background: [u8; 3],
    pub cursor: [u8; 3],
}

/// What opens the APC a snapshot tells the size of cells in, as
/// `ESC _ moonship:cell=<width>x<height> ESC \`: private to this engine,
/// which other terminals ignore as they ignore any APC they do not know.
const CELL_PIXELS: &str = "moonship:cell=";

/// How many links a screen numbers before it numbers anew those its cells
/// and pens still hold.
const LINKS_MIN: usize = 256;

/// The longest link kept, in bytes: far longer than any URL a browser
/// takes (some 2,000 bytes), short enough that a runaway program cannot
/// make a screen's memory grow by them.
pub const LINK_MAX: usize = 8192;

/// The largest screen: more than the widest and tallest display shows at
/// its smallest font, so that memory and snapshots stay bounded.
pub const MAX_COLS: u16 = 1024;
pub const MAX_ROWS: u16 = 512;

/// Something a program did that is not drawn: it happens once, when the
/// program's bytes are fed, and is never part of a snapshot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// Bytes for the program: the answers to its queries, in order.
    Reply(Vec<u8>),
    Bell,
    /// The program asked for a desktop notification, in iTerm2's way (OSC
    /// 9), rxvt's (OSC 777) or kitty's (OSC 99): its text, which the
    /// program chose, checked as an OSC 7501 message is.
    Notification(String),
    /// How to resume the program after the terminal restarts (OSC 7577):
    /// the report's body as sent, which only its terminal can check.
    Resume(Vec<u8>),
    /// The program set the clipboard (OSC 52) to this text. Asked for the
    /// clipboard, a screen answers nothing: a program may not read what was
    /// copied elsewhere.
    Clipboard(String),
    /// The program set the title (OSC 0 or 2) to this, the last of them the
    /// screen's.
    Title(String),
}

/// The longest body of a report of how to resume a program: eight times
/// the 2048 bytes the Program Resume Protocol has every terminal take.
pub const RESUME_MAX: usize = 8 * 2048;

/// Text found in a screen's history or main screen: the cells its first
/// and last characters take, as (row, column), rows numbered as
/// [`Screen::history_total`] numbers them. A wide character ends in its
/// second cell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Found {
    pub first: (u64, usize),
    pub last: (u64, usize),
}

/// What a counted find returns: the place nearest where it looked, its
/// number from the newest (starting at 1, or 0 when nothing matched), and
/// how many places match in all.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FindCount {
    pub found: Option<Found>,
    pub index: u32,
    pub total: u32,
}

/// A web address or a name written in a screen's text, with its first and
/// last cells, as (row, column).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Url {
    pub text: String,
    pub first: (usize, usize),
    pub last: (usize, usize),
}

/// The grid a program draws on by writing bytes to its terminal.
#[derive(Debug)]
pub struct Screen {
    parser: Parser,
    grid: Grid,
}

impl Screen {
    pub fn new(cols: u16, rows: u16) -> Self {
        let (cols, rows) = (cols.clamp(1, MAX_COLS), rows.clamp(1, MAX_ROWS));
        Self {
            parser: Parser::default(),
            grid: Grid {
                cells: vec![Row::from(vec![Cell::BLANK; cols as usize]); rows as usize],
                history: History::default(),
                prompts: prompts::Prompts::default(),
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
                notifying: None,
                keyboard: Vec::new(),
                underneath: None,
                charsets: Charsets::default(),
                colors: None,
                title: String::new(),
                title_version: 0,
                titles: Vec::new(),
                records: Vec::new(),
                records_version: 0,
                cleared: 0,
                worked: 0,
                history_lines: HISTORY_LINES,
                history_bytes: HISTORY_BYTES,
                encoded: Vec::new(),
                scrolled: 0,
                history_total: 0,
                history_epoch: 0,
                wiped: false,
                anew: 0,
                clusters: Clusters::default(),
                links: Links::default(),
                cell_pixels: None,
                images: graphics::Images::default(),
            },
        }
    }

    /// Applies bytes written by the program.
    pub fn feed(&mut self, bytes: &[u8]) {
        let mut rest = bytes;
        let mut try_lines = true;
        while let Some((&byte, after)) = rest.split_first() {
            if self.parser.in_ground() {
                // Look ahead once per line. A series of SGR resets may
                // leave the cursor at the start of the same blank row.
                if byte == b'\n' {
                    try_lines = true;
                } else if try_lines && rest.len() >= 3 && (PRINTABLE.contains(&byte) || byte >= 0xc2 || rest.starts_with(b"\x1b[")) {
                    // A successful run has already tried the next line.
                    try_lines = false;
                    if let Some(taken) = self.grid.flood(rest) {
                        rest = &rest[taken..];
                        continue;
                    }
                }
                if PRINTABLE.contains(&byte) {
                    let run = printable_run(rest);
                    self.grid.print_ascii(&rest[..run]);
                    rest = &rest[run..];
                    continue;
                }
                // Other text, found once and read through once: as far as
                // it is valid UTF-8 a code point at a time, the rest by the
                // parser, a byte at a time.
                if byte >= 0x80 {
                    if (0xe0..=0xef).contains(&byte) {
                        let taken = self.grid.print_triples(rest);
                        if taken > 0 {
                            rest = &rest[taken..];
                            continue;
                        }
                    }
                    let end = rest.iter().position(|&b| b < 0x80).unwrap_or(rest.len());
                    let (mut run, after) = rest.split_at(end);
                    while let Some((&first, left)) = run.split_first() {
                        if self.parser.in_ground() {
                            let valid = std::str::from_utf8(run).or_else(|e| std::str::from_utf8(&run[..e.valid_up_to()])).unwrap_or_default();
                            if !valid.is_empty() {
                                valid.chars().for_each(|c| self.grid.print(c));
                                run = &run[valid.len()..];
                                continue;
                            }
                        }
                        self.parser.advance(first, &mut self.grid);
                        run = left;
                    }
                    rest = after;
                    continue;
                }
            }
            // The text of a string, as an image's data is, a run at a time.
            let taken = self.parser.collect_run(rest);
            if taken > 0 {
                rest = &rest[taken..];
                continue;
            }
            self.parser.advance(byte, &mut self.grid);
            rest = after;
        }
    }

    /// Gives the screen a new size, as when its window is resized. Rows are
    /// cut or extended; rows leave for history from the top when the screen
    /// gets shorter, after blank rows below the cursor, and come back from
    /// history when it gets taller. The scroll region becomes the whole
    /// screen again, as in xterm.
    pub fn resize(&mut self, cols: u16, rows: u16) {
        let g = &mut self.grid;
        let (cols, rows) = (usize::from(cols.clamp(1, MAX_COLS)), usize::from(rows.clamp(1, MAX_ROWS)));
        let old_cols = g.cols();
        if (cols, rows) == (old_cols, g.cells.len()) {
            return;
        }
        if cols != old_cols {
            // After reflow a row number may refer to another command.
            g.prompts.forget_from(0);
            // The main screen's lines are laid out anew, its history's too;
            // the alternate screen's rows are cut, or get blanks after them:
            // its program draws it anew.
            match g.underneath.is_some() {
                true => {
                    g.reflow(Rows::Main, cols);
                    for row in g.cells.iter_mut() {
                        row.resize(cols, Cell::BLANK);
                        mend(row, cols, Cell::BLANK);
                    }
                    g.col = g.col.min(cols - 1);
                }
                false => g.reflow(Rows::Shown, cols),
            }
            g.tabs = (0..cols).map(|col| g.tabs.get(col).copied().unwrap_or(col % 8 == 0)).collect();
        }
        // A resize comes between the character and any REP after it.
        g.last = None;
        let shown = g.underneath.is_none();
        g.row = g.fit(Rows::Shown, shown, g.row, cols, rows);
        if let Some(main) = g.underneath.as_deref() {
            // The main screen keeps the rows around the cursor it saved.
            let row = main.saved.map_or(main.cells.len() - 1, |saved| saved.row);
            let row = g.fit(Rows::Main, true, row, cols, rows);
            if let Some(saved) = g.underneath.as_deref_mut().and_then(|main| main.saved.as_mut()) {
                saved.row = row;
                saved.col = saved.col.min(cols);
            }
        }
        (g.top, g.bottom) = (0, rows - 1);
        if let Some(saved) = &mut g.saved {
            saved.row = saved.row.min(rows - 1);
            saved.col = saved.col.min(cols);
        }
        g.history_epoch += 1;
    }

    /// The text of each visible row, without trailing blanks.
    pub fn rows(&self) -> Vec<String> {
        self.grid.cells.iter().map(|r| self.row_text(r)).collect()
    }

    /// What a cell of this screen shows; empty for the second half of a
    /// wide cluster.
    pub fn text<'a>(&'a self, cell: &'a Cell) -> &'a str {
        self.grid.text(cell)
    }

    /// How many times the screen has renumbered its clusters. While it
    /// stays the same, two of its cells are equal exactly when they show
    /// the same.
    pub fn compactions(&self) -> u64 {
        self.grid.clusters.renumbered + self.grid.links.renumbered
    }

    /// Tells the size of a cell in pixels, width and height, as the window
    /// that shows the screen draws it; none if no window does.
    pub fn set_cell_pixels(&mut self, cell: Option<(u16, u16)>) {
        self.grid.cell_pixels = cell;
    }

    /// The size of a cell in pixels, if a window has told it.
    pub fn cell_pixels(&self) -> Option<(u16, u16)> {
        self.grid.cell_pixels
    }

    /// The images programs sent the screen shown, in the order they came.
    pub fn images(&self) -> Vec<&Image> {
        self.grid.images.images()
    }

    /// About how many bytes of a snapshot are images.
    pub fn images_written(&self) -> usize {
        self.grid.images.written() + self.grid.underneath.as_deref().map_or(0, |main| main.images.written())
    }

    /// Where images are put on the screen shown, in the order they are
    /// drawn; a place's row may be above the top.
    pub fn placements(&self) -> Vec<Placed<'_>> {
        self.placements_from(0)
    }

    /// Where images are put on as many rows as the screen has from its row
    /// `first`, which is in the history if negative, as the history is
    /// shown scrolled back: their rows count from `first`.
    pub fn placements_from(&self, first: i64) -> Vec<Placed<'_>> {
        self.grid.images.placements(first, self.grid.cells.len())
    }

    /// The parts of images shown on the cells of `shown`, this screen or one
    /// rows of its history were read back into, where a program printed
    /// placeholders for them.
    pub fn held(&self, shown: &Screen) -> Vec<Held<'_>> {
        if !self.grid.images.boxed() {
            return Vec::new();
        }
        let g = &shown.grid;
        let pieces = held::pieces(g.cells.iter().map(|row| &row[..]), |cell| g.text(cell));
        self.grid.images.held(&pieces, self.grid.cell_pixels)
    }

    /// Whether an image is coming in chunks.
    pub fn image_loading(&self) -> bool {
        self.grid.images.loading()
    }

    /// The hyperlink a cell of this screen leads to, if any.
    pub fn link(&self, cell: &Cell) -> Option<&str> {
        self.grid.links.uri(cell.style.link)
    }

    pub(crate) fn links(&self) -> &Links {
        &self.grid.links
    }

    fn row_text(&self, row: &[Cell]) -> String {
        row.iter().map(|cell| self.grid.said(cell)).collect::<String>().trim_end().to_owned()
    }

    /// What the program calls its terminal; empty until it says.
    pub fn title(&self) -> &str {
        &self.grid.title
    }

    /// A number that changes whenever the title does.
    pub fn title_version(&self) -> u64 {
        self.grid.title_version
    }

    /// Tells the screen the colors a window draws it with, which programs
    /// may ask; or that none are known.
    pub fn set_colors(&mut self, colors: Option<Colors>) {
        self.grid.colors = colors;
    }

    pub fn colors(&self) -> Option<Colors> {
        self.grid.colors
    }

    /// What the program reported about its work (OSC 7501), the least
    /// recently updated first.
    pub fn records(&self) -> &[Record] {
        &self.grid.records
    }

    /// A number that changes whenever the records do.
    pub fn records_version(&self) -> u64 {
        self.grid.records_version
    }

    /// How often the program took back everything it had reported of its
    /// work: a report that comes after, in the same bytes even, is of
    /// something else.
    pub fn records_cleared(&self) -> u64 {
        self.grid.cleared
    }

    /// Whether the program ever reported that it works at something, and not
    /// only that it starts: also where that was over before anybody looked.
    pub fn has_worked(&self) -> bool {
        self.grid.worked > 0
    }

    /// How often the program came to report that: where it is more than at the
    /// last look, it began to work since, whatever it says now.
    pub fn times_worked(&self) -> u32 {
        self.grid.worked
    }

    /// Tells the screen its program has exited: records of work under way
    /// are dropped, as the protocol requires; done and error stay.
    pub fn program_exited(&mut self) {
        self.grid.drop_unfinished_records();
    }

    /// Drops every record, finished ones too.
    pub fn forget_records(&mut self) {
        if !self.grid.records.is_empty() {
            self.grid.records.clear();
            self.grid.records_version += 1;
        }
    }

    /// The screen a program leaves to be looked at until another goes on in
    /// its place: what stood on the alternate screen stands in the same rows
    /// of the main one, and what that had is in the history, so that all of
    /// it can be scrolled to and nothing is cut as the screen gets narrower.
    /// The modes, the pen, the margins, the tab stops and what was saved are
    /// as at first, so that keys come plain; what was written of a sequence
    /// is dropped. The cursor waits, hidden, in the row under the last text,
    /// or in the last row where there is none.
    pub fn lay_down(&mut self) {
        self.parser = Parser::default();
        let g = &mut self.grid;
        let used = |cells: &[Row]| cells.iter().rposition(|row| row.iter().any(|cell| *cell != Cell::BLANK)).map_or(0, |last| last + 1);
        let last = g.cells.len() - 1;
        (g.top, g.bottom) = (0, last);
        (g.pen, g.charsets, g.last, g.notifying) = (Style::DEFAULT, Charsets::default(), None, None);
        if g.underneath.is_some() {
            let shown = std::mem::take(&mut g.cells);
            g.leave_alternate(false);
            let main = used(&g.cells);
            // Its last line went on in none of what follows it now.
            g.unwrap_row(main.wrapping_sub(1));
            g.scroll_up(main);
            g.cells = shown;
        }
        (g.modes, g.saved) = (Modes { cursor_visible: false, ..Modes::default() }, None);
        g.keyboard.clear();
        g.titles.clear();
        g.tabs = (0..g.cols()).map(|col| col % 8 == 0).collect();
        (g.row, g.col) = (used(&g.cells).min(last), 0);
    }

    /// Feeds output into the screen, dropping any records held before if
    /// these bytes carry a status report (OSC 7501). Returns whether any
    /// prior records were dropped.
    pub fn feed_replacing_records(&mut self, bytes: &[u8]) -> bool {
        let saved = std::mem::take(&mut self.grid.records);
        let before = self.grid.records_version;
        self.feed(bytes);
        if self.grid.records_version == before {
            self.grid.records = saved;
            false
        } else {
            !saved.is_empty()
        }
    }

    /// The modes the program has set.
    pub fn modes(&self) -> Modes {
        let mut modes = self.grid.modes;
        modes.keyboard = self.grid.keyboard.last().copied().unwrap_or(0);
        modes.alt_screen = self.grid.underneath.is_some();
        modes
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

    /// What each cell shows of a row that has scrolled off the top, the
    /// oldest first: its text, its style but for its link, its width and
    /// its link.
    pub fn history_line(&self, i: usize) -> Vec<(String, Style, usize, Option<String>)> {
        let mut decoder = Screen::decoder(self.grid.cols());
        let (a, b) = self.grid.history.row(i);
        let cells = decoder.decode(a, b).to_vec();
        let shown = |cell: &Cell| (decoder.text(cell).to_owned(), cell.style.unlinked(), cell.width(), decoder.link(cell).map(str::to_owned));
        cells.iter().map(shown).collect()
    }

    /// Whether row `i` of the history, the oldest first, goes on in the
    /// next, as autowrap took its text there.
    pub fn history_wrapped(&self, i: usize) -> bool {
        self.grid.history.wrapped(i)
    }

    /// A screen of one row that rows of a history are read back into.
    fn decoder(cols: usize) -> Self {
        let mut decoder = Screen::new(cols as u16, 1);
        decoder.set_history_lines(0);
        decoder
    }

    /// The cells the bytes of a row of a history draw on a blank row: each
    /// leaves the pen as it found it, at the default.
    fn decode(&mut self, a: &[u8], b: &[u8]) -> &[Cell] {
        let g = &mut self.grid;
        g.cells[0].fill(Cell::BLANK);
        (g.col, g.last) = (0, None);
        self.feed(a);
        self.feed(b);
        &self.grid.cells[0]
    }

    /// The cells of a visible row, counted from 0 at the top.
    pub fn line(&self, row: usize) -> &[Cell] {
        &self.grid.cells[row]
    }

    /// Keeps at most `lines` lines of history from now on (at first,
    /// [`HISTORY_LINES`]), each the rows autowrap made of it, forgetting the
    /// oldest beyond them.
    pub fn set_history_lines(&mut self, lines: usize) {
        let g = &mut self.grid;
        g.history_lines = lines;
        g.history.keep(lines, g.history_bytes);
    }

    /// Keeps the history's rows in at most `bytes` bytes from now on (at
    /// first, [`HISTORY_BYTES`]; never more than 4 GiB), each row's bytes and
    /// [`HISTORY_ROW_BYTES`], forgetting the oldest rows beyond them.
    pub fn set_history_bytes(&mut self, bytes: usize) {
        let g = &mut self.grid;
        g.history_bytes = bytes.min(u32::MAX as usize);
        g.history.keep(g.history_lines, bytes);
    }

    /// How many rows have scrolled off the top of the screen shown, the
    /// alternate one's too, since the screen began: what moves with its
    /// text, as a selection, moves up as many.
    pub fn scrolled(&self) -> u64 {
        self.grid.scrolled
    }

    /// How many rows have entered the history since the screen began, kept
    /// or not, less those a taller screen took back: the number the next
    /// row to enter it will have. The history's rows are numbered from 0 in
    /// the order they entered it, and the main screen's rows go on from
    /// this number.
    pub fn history_total(&self) -> u64 {
        self.grid.history_total
    }

    /// The number of the oldest row the history keeps.
    pub fn history_start(&self) -> u64 {
        self.grid.history_total - self.grid.history.len() as u64
    }

    /// Changes as rows of the history are forgotten all at once, as a
    /// program asks for with `clear`, or are numbered anew.
    pub fn history_epoch(&self) -> u64 {
        self.grid.history_epoch
    }

    /// Numbers the history's rows from `start` on, as the screen a snapshot
    /// was taken from numbered them (see [`Screen::history_start`]): for a
    /// new screen just fed that snapshot. A snapshot is terminal output,
    /// which has no way to say how many rows a history dropped.
    pub fn number_history_from(&mut self, start: u64) {
        // By the rows that entered the history, as the snapshot had them,
        // though it may keep fewer.
        self.grid.prompts.offset(start);
        self.grid.history_total += start;
        self.grid.history_epoch += 1;
    }

    /// Bytes that draw on a fresh screen of this one's size the rows
    /// numbered from `top` on (see [`Screen::history_total`]): history rows,
    /// then the main screen's; rows the history no longer keeps, or past
    /// the screen's last, are left blank. Without the cursor.
    pub fn viewport(&self, top: u64) -> Vec<u8> {
        let g = &self.grid;
        let main = g.underneath.as_deref().map_or(&g.cells, |main| &main.cells);
        let start = self.history_start();
        let mut out = b"\x1b[?25l".to_vec();
        let mut style = Style::DEFAULT;
        // Whether the row written last goes on in the next.
        let mut goes_on = false;
        for (place, n) in (top..).take(g.cells.len()).enumerate() {
            let Some(i) = n.checked_sub(start).map(|i| i as usize) else { continue };
            let on_screen = i.checked_sub(g.history.len());
            if on_screen.is_some_and(|row| row >= main.len()) {
                break;
            }
            // A row the one before goes on in is reached by wrapping, as in
            // a snapshot, its first cluster joining nothing before it: the
            // line is one again where it is shown.
            match goes_on {
                true => out.extend_from_slice(b"\x1b\\"),
                false => out.extend_from_slice(format!("\x1b[{};1H", place + 1).as_bytes()),
            }
            goes_on = match on_screen {
                Some(row) => {
                    g.write_row(&mut out, &main[row], &mut style);
                    main[row].last().is_some_and(Cell::wrapped)
                }
                None => {
                    g.history.write(&mut out, i);
                    g.history.wrapped(i)
                }
            };
        }
        write_pen(&mut out, &g.links, &mut style, Style::DEFAULT);
        out
    }

    /// The rows of the screen shown, as bytes that draw them on a fresh one
    /// of its size: what they say and how it looks, without the links, the
    /// images and all else that a snapshot has.
    pub fn drawn(&self) -> Vec<u8> {
        let g = &self.grid;
        let mut out = b"\x1b[?25l".to_vec();
        let mut style = Style::DEFAULT;
        let mut plain: Vec<Cell> = Vec::with_capacity(g.cols());
        for (at, row) in g.cells.iter().enumerate() {
            if row.iter().all(|cell| *cell == Cell::BLANK) {
                continue;
            }
            plain.clear();
            plain.extend(row.iter().map(|&cell| {
                let mut cell = cell;
                cell.style = cell.style.unlinked();
                cell
            }));
            out.extend_from_slice(format!("\x1b[{};1H", at + 1).as_bytes());
            g.write_row(&mut out, &plain, &mut style);
        }
        write_pen(&mut out, &g.links, &mut style, Style::DEFAULT);
        out
    }

    /// How many frames the program drew with the whole screen erased first,
    /// as one does that was told another size: counted as each ends (mode
    /// 2026).
    pub fn anew(&self) -> u64 {
        self.grid.anew
    }

    /// Whether the visible cells from `from` to `to`, both included, as
    /// (row, column), have no text.
    pub fn blank_between(&self, from: (usize, usize), to: (usize, usize)) -> bool {
        let g = &self.grid;
        (from.0..=to.0.min(g.cells.len() - 1)).all(|row| {
            let first = if row == from.0 { from.1 } else { 0 };
            let last = if row == to.0 { to.1 + 1 } else { g.cols() };
            g.cells[row].iter().take(last).skip(first).all(|cell| g.said(cell).trim().is_empty())
        })
    }

    /// The text of the visible cells from `from` to `to`, both included, as
    /// (row, column): each line ends without its trailing blanks, and a wide
    /// character is given by its first cell alone. A row that goes on in the
    /// next is one line with it: its blanks are text, but for the one a wide
    /// cluster left as it went whole to the next row.
    pub fn text_between(&self, from: (usize, usize), to: (usize, usize)) -> String {
        let g = &self.grid;
        let last_row = to.0.min(g.cells.len() - 1);
        let mut text = String::new();
        for row in from.0..=last_row {
            let cells = &g.cells[row];
            let goes_on = row < last_row && cells.last().is_some_and(Cell::wrapped);
            let spacer = goes_on && cells.last().is_some_and(|end| end.spacer_before(g.cells[row + 1].first()));
            let first = if row == from.0 { from.1 } else { 0 };
            let last = if row == to.0 { to.1 + 1 } else { g.cols() - usize::from(spacer) };
            let part: String = cells.iter().take(last).skip(first).map(|cell| g.said(cell)).collect();
            match goes_on {
                true => text.push_str(&part),
                false => {
                    text.push_str(part.trim_end());
                    if row < last_row {
                        text.push('\n');
                    }
                }
            }
        }
        text
    }

    /// The first and last columns of the character at a visible cell: a wide
    /// one's two, whichever of them it is.
    pub fn character_at(&self, row: usize, col: usize) -> (usize, usize) {
        let line = &self.grid.cells[row.min(self.grid.cells.len() - 1)];
        let col = col.min(line.len() - 1);
        let first = if col > 0 && line[col].width() == 0 { col - 1 } else { col };
        (first, first + usize::from(line[first].width() == 2 && first + 1 < line.len()))
    }

    /// The first and last columns of the word at a visible cell: a run of
    /// text between blanks, brackets, quotes and separators. Anything else
    /// is a word of its own.
    pub fn word_at(&self, row: usize, col: usize) -> (usize, usize) {
        const BREAKS: &str = "'\"`|\u{2502}:;,()[]{}<>";
        let g = &self.grid;
        let line = &g.cells[row.min(g.cells.len() - 1)];
        // A wide character's second half goes with its first.
        let head = |col: usize| if line[col].width() == 0 && col > 0 { col - 1 } else { col };
        let in_word = |col: usize| {
            let text = g.said(&line[head(col)]);
            !text.trim().is_empty() && !text.chars().any(|c| BREAKS.contains(c))
        };
        let col = head(col.min(line.len() - 1));
        if !in_word(col) {
            return (col, col + usize::from(line[col].width() == 2));
        }
        let (mut first, mut last) = (col, col);
        while first > 0 && in_word(first - 1) {
            first -= 1;
        }
        while last + 1 < line.len() && in_word(last + 1) {
            last += 1;
        }
        (head(first), last)
    }

    /// The web address written at a visible cell, as text no program marked
    /// a link: an http or https URL with a host, at a word's start, on the
    /// cell's line and the rows autowrap continued it on; without what
    /// ends a sentence after it, or a bracket around it.
    pub fn url_at(&self, row: usize, col: usize) -> Option<Url> {
        let g = &self.grid;
        let (first, last) = self.rows_of_line(row);
        // The line's text, a byte a cell: ASCII, else none, which no URL
        // holds, as a wide character's second half; with where each came
        // from.
        let (mut text, mut at) = (Vec::new(), Vec::new());
        for (r, line) in g.cells.iter().enumerate().take(last + 1).skip(first) {
            for (c, cell) in line.iter().enumerate() {
                text.push(cell.unwrapped().as_ascii().unwrap_or(0));
                at.push((r, c));
            }
        }
        let here = at.iter().position(|&place| place == (row, col))?;
        let url = |b: &u8| (0x21..0x7f).contains(b) && !b"\"<>`".contains(b);
        let mut start = 0;
        while start < text.len() {
            let scheme = [&b"https://"[..], b"http://"].into_iter().find(|scheme| text[start..].starts_with(scheme));
            let (Some(scheme), true) = (scheme, start == 0 || !text[start - 1].is_ascii_alphanumeric()) else {
                start += 1;
                continue;
            };
            let mut end = start + text[start..].iter().position(|b| !url(b)).unwrap_or(text.len() - start);
            // What ends a sentence, and a closing bracket the URL did not
            // open, are not its.
            loop {
                let span = &text[start..end];
                let unopened = |open: u8, close: u8| span.iter().filter(|&&b| b == close).count() > span.iter().filter(|&&b| b == open).count();
                match span.last() {
                    Some(b'.' | b',' | b';' | b':' | b'!' | b'?' | b'\'') => end -= 1,
                    Some(b')') if unopened(b'(', b')') => end -= 1,
                    Some(b']') if unopened(b'[', b']') => end -= 1,
                    Some(b'}') if unopened(b'{', b'}') => end -= 1,
                    _ => break,
                }
            }
            let host = text.get(start + scheme.len()).is_some_and(u8::is_ascii_alphanumeric);
            if host && (start..end).contains(&here) {
                return Some(Url { text: String::from_utf8(text[start..end].to_vec()).ok()?, first: at[start], last: at[end - 1] });
            }
            start = end.max(start + 1);
        }
        None
    }

    /// The first and last rows of the line a visible cell is on, as autowrap
    /// continued it from one to the next.
    fn rows_of_line(&self, row: usize) -> (usize, usize) {
        let g = &self.grid;
        let goes_on = |row: usize| g.cells[row].last().is_some_and(Cell::wrapped);
        let (mut first, mut last) = (row, row);
        while first > 0 && goes_on(first - 1) {
            first -= 1;
        }
        while last + 1 < g.cells.len() && goes_on(last) {
            last += 1;
        }
        (first, last)
    }

    /// What may name a file at a visible cell, in the order to look for it:
    /// what stands around the cell in quotes or in brackets; the run between
    /// two blanks, as it is, without the brackets and the full stop around
    /// it, and only as far as the number of a line in it; that between
    /// brackets and separators alone; and from where a whole path begins as
    /// far as the text goes on, since a name can have blanks. What a
    /// backslash stands before is of the name, and the backslash is not.
    /// Only what has a slash or an ending is one. Whether there is such a
    /// file, the screen does not know.
    pub fn names_at(&self, row: usize, col: usize) -> Vec<Url> {
        const QUOTES: [(&str, &str); 5] = [("\"", "\""), ("'", "'"), ("`", "`"), ("\u{201c}", "\u{201d}"), ("\u{2018}", "\u{2019}")];
        const BRACKETS: [(&str, &str); 4] = [("(", ")"), ("[", "]"), ("{", "}"), ("<", ">")];
        const BREAKS: &str = "'\"`\u{201c}\u{201d}\u{2018}\u{2019}|\u{2502}:;,=()[]{}<>";
        /// The most cells a name is looked for over.
        const MOST: usize = 2048;
        let g = &self.grid;
        let (first, last) = self.rows_of_line(row);
        let mut cells: Vec<(&str, (usize, usize), usize)> = Vec::new();
        for (r, line) in g.cells.iter().enumerate().take(last + 1).skip(first) {
            cells.extend(line.iter().enumerate().filter(|(_, cell)| cell.width() > 0).map(|(c, cell)| (g.said(cell), (r, c), cell.width())));
        }
        let Some(here) = cells.iter().rposition(|&(_, at, _)| at <= (row, col)).filter(|_| cells.len() <= MOST) else { return Vec::new() };
        let text = |i: usize| cells[i].0;
        let escaped = |i: usize| i > 0 && text(i - 1) == "\\" && !(i > 1 && text(i - 2) == "\\");
        let is = |i: usize, what: &str| text(i) == what && !escaped(i);
        let blank = |i: usize| text(i).trim().is_empty() && !escaped(i);
        let breaks = |i: usize| blank(i) || BREAKS.contains(text(i)) && !escaped(i);
        // Without what stands around a name: brackets and quotes that open
        // before it, what ends a sentence, and what closes and was not opened.
        let bare = |(mut from, mut to): (usize, usize)| {
            while from < to && !escaped(from) && (QUOTES.iter().any(|(open, _)| text(from) == *open) || BRACKETS.iter().any(|(open, _)| text(from) == *open)) {
                from += 1;
            }
            while to > from && !escaped(to - 1) {
                let end = text(to - 1);
                let many = |what: &str| (from..to).filter(|&i| is(i, what)).count();
                let closes = BRACKETS.iter().any(|&(open, close)| end == close && many(close) > many(open));
                if !closes && !blank(to - 1) && !".,;:!?\u{2026}".contains(end) && !QUOTES.iter().any(|(_, close)| end == *close) {
                    break;
                }
                to -= 1;
            }
            (from, to)
        };
        let mut found: Vec<(usize, usize)> = Vec::new();
        for (open, close) in QUOTES {
            let from = (0..here).rev().find(|&i| is(i, open));
            let to = (here + 1..cells.len()).find(|&i| is(i, close));
            if let (Some(from), Some(to)) = (from, to) {
                found.push((from + 1, to));
            }
        }
        // The nearest `what` along the way that is no other `pair`'s.
        let nearest = |way: &mut dyn Iterator<Item = usize>, what: &str, pair: &str| {
            let mut inner = 0;
            for i in way {
                match (is(i, what), is(i, pair)) {
                    (true, _) if inner == 0 => return Some(i),
                    (true, _) => inner -= 1,
                    (_, true) => inner += 1,
                    _ => {}
                }
            }
            None
        };
        for (open, close) in BRACKETS {
            // From the innermost two around the cell outwards.
            let (mut from, mut to) = (here, here + 1);
            for _ in 0..3 {
                let Some(opens) = nearest(&mut (0..from).rev(), open, close) else { break };
                let Some(closes) = nearest(&mut (to..cells.len()), close, open) else { break };
                found.push((opens + 1, closes));
                (from, to) = (opens, closes + 1);
            }
        }
        if !blank(here) {
            let from = (0..here).rev().find(|&i| blank(i)).map_or(0, |i| i + 1);
            let to = (here..cells.len()).find(|&i| blank(i)).unwrap_or(cells.len());
            let run = bare((from, to));
            found.extend([(from, to), run]);
            let digit = |i: usize| i < run.1 && text(i).bytes().all(|b| b.is_ascii_digit());
            if let Some(colon) = (run.0..run.1).find(|&i| is(i, ":") && digit(i + 1)) {
                found.push((run.0, (colon + 1..=run.1).find(|&i| !digit(i)).unwrap_or(run.1)));
            }
            if !breaks(here) {
                let from = (0..here).rev().find(|&i| breaks(i)).map_or(0, |i| i + 1);
                let to = (here..cells.len()).find(|&i| breaks(i)).unwrap_or(cells.len());
                found.push(bare((from, to)));
            }
        }
        // Two blanks, or a border, part it from what stands beside it.
        let whole = |i: usize| i + 1 < cells.len() && (text(i) == "/" && !breaks(i + 1) && text(i + 1) != "/" || text(i) == "~" && text(i + 1) == "/");
        if let Some(from) = (0..=here).rev().find(|&i| whole(i) && (i == 0 || breaks(i - 1))) {
            let apart = |i: usize| text(i) == "\u{2502}" || blank(i) && i + 1 < cells.len() && blank(i + 1);
            found.push(bare((from, (from..cells.len()).find(|&i| apart(i)).unwrap_or(cells.len()))));
        }
        let mut names: Vec<Url> = Vec::new();
        for (from, to) in found {
            if !(from..to).contains(&here) {
                continue;
            }
            let said: String = (from..to).filter(|&i| !(text(i) == "\\" && !escaped(i) && i + 1 < to)).map(text).collect();
            let name = said.rsplit('/').next().unwrap_or_default().split(':').next().unwrap_or_default();
            let ends = name.rsplit_once('.').is_some_and(|(_, kind)| (1..=8).contains(&kind.len()) && kind.starts_with(|c: char| c.is_ascii_alphabetic()) && kind.bytes().all(|b| b.is_ascii_alphanumeric()));
            let (at, (end, width)) = (cells[from].1, (cells[to - 1].1, cells[to - 1].2));
            let one = Url { text: said, first: at, last: (end.0, end.1 + width - 1) };
            if (one.text.contains('/') || ends) && !one.text.contains("://") && !one.text.starts_with("//") && one.text.contains(char::is_alphanumeric) && !names.contains(&one) {
                names.push(one);
            }
        }
        names
    }

    /// Where `text` is written in the history and the rows shown, the
    /// alternate screen's while that is shown, nearest `from`: a row and
    /// column numbered as [`Screen::history_total`] numbers them.
    /// Backwards, the last place that starts before it; else the first that
    /// starts at or after it. Text is found within a line, the rows
    /// autowrap made of it one; its letters in either case if it has no
    /// capital, else as written: I as i or ı, and İ as i, for Turkish.
    /// Nothing is found for blanks alone.
    pub fn find(&self, text: &str, from: (u64, usize), backwards: bool) -> Option<Found> {
        self.start_find(text, from, backwards, false).step(self, std::time::Duration::MAX).and_then(|found| found.found)
    }

    /// Finds `text` nearest `from`, as [`Screen::find`] does, and counts every
    /// matching place in the history and the rows shown, numbering from 1 at
    /// the newest.
    pub fn find_count(&self, text: &str, from: (u64, usize), backwards: bool) -> FindCount {
        self.start_find(text, from, backwards, true).step(self, std::time::Duration::MAX).unwrap_or(FindCount { found: None, index: 0, total: 0 })
    }

    /// Starts finding `text` nearest `from`, counting every matching place if
    /// `count` is set, to be advanced a slice at a time with [`Finder::step`].
    pub fn start_find(&self, text: &str, from: (u64, usize), backwards: bool, count: bool) -> Finder {
        Finder::new(self, text, from, backwards, count)
    }

    /// Forgets the history, as ⌘K asks; and `above` the cursor, blanks the
    /// rows above it and forgets the images shown, the cursor and its row
    /// staying where they are, so that a program at work goes on drawing
    /// where it was, as Ghostty clears. Nothing while the alternate screen
    /// is shown: its program keeps the screen as it drew it.
    pub fn clear_history(&mut self, above: bool) {
        let g = &mut self.grid;
        if g.underneath.is_some() {
            return;
        }
        if above {
            let (cols, rows) = (g.cols(), g.cells.len());
            for row in 0..g.row {
                g.erase(row, 0, cols);
            }
            g.images.clear_shown(rows);
        }
        g.erase_display(3);
    }

    /// The text of the history and the main screen, the one underneath the
    /// alternate screen if that is shown, as a selection of all of it
    /// copies: a line a line, the rows autowrap made of one joined, without
    /// the blanks at its end; without blank lines at the end.
    pub fn all_text(&self) -> String {
        let g = &self.grid;
        let main = g.underneath.as_deref().map_or(&g.cells, |main| &main.cells);
        let mut decoder = Screen::decoder(g.cols());
        let (mut text, mut line, mut spacer) = (String::new(), String::new(), false);
        for i in 0..g.history.len() + main.len() {
            let (cells, grid, wrapped): (&[Cell], &Grid, bool) = match i.checked_sub(g.history.len()) {
                Some(row) => (&main[row], g, main[row].last().is_some_and(Cell::wrapped)),
                None => {
                    let (a, b) = g.history.row(i);
                    decoder.decode(a, b);
                    (&decoder.grid.cells[0], &decoder.grid, g.history.wrapped(i))
                }
            };
            // The blank a wide cluster left as it went whole to this row is
            // no text.
            if spacer && cells.first().is_some_and(|cell| cell.width() == 2) {
                line.pop();
            }
            cells.iter().filter(|cell| cell.width() > 0).for_each(|cell| line.push_str(grid.said(cell)));
            spacer = wrapped && cells.last().is_some_and(|cell| cell.unwrapped() == Cell::BLANK);
            if !wrapped {
                text.push_str(line.trim_end());
                text.push('\n');
                line.clear();
            }
        }
        text.push_str(line.trim_end());
        text.truncate(text.trim_end_matches('\n').len());
        text
    }

    /// The text of each row that has scrolled off the top, oldest first.
    pub fn history(&self) -> Vec<String> {
        (0..self.grid.history.len()).map(|i| held::said(self.grid.history.text(i))).collect()
    }

    /// Bytes that bring a new screen of the same size to this one's state.
    /// They are ordinary terminal output, so every later version of the
    /// engine can read them.
    pub fn snapshot(&self) -> Vec<u8> {
        self.write_snapshot(true, usize::MAX)
    }

    /// A snapshot but for the images and their places, which a screen
    /// keeps up to tens of megabytes of: what a Keeper is sent, often, to
    /// rebuild the screen from should the Core die. The screen it brings
    /// counts on from this one's count, so that a serial names one image
    /// for as long as the terminal lasts; it lets go the rest of an image
    /// coming in chunks.
    pub fn snapshot_without_images(&self) -> Vec<u8> {
        self.write_snapshot(true, 0)
    }

    /// The same, written after `out`, as a Keeper's checkpoint is: with no
    /// copy of it to make; and with the last images put somewhere, as many as
    /// have no more than `room` bytes of data together, the small ones an
    /// agent shows among its lines.
    pub fn append_snapshot_with_images_of(&self, out: &mut Vec<u8>, room: usize) {
        self.write_snapshot_into(out, true, room);
    }

    /// The same as a snapshot but for the history: what shows the screen
    /// now, far smaller when the history is long. The screen they bring
    /// continues exactly as this one does but for a resize, which brings
    /// rows back from the history it lacks.
    pub fn snapshot_without_history(&self) -> Vec<u8> {
        self.write_snapshot(false, usize::MAX)
    }

    fn write_snapshot(&self, with_history: bool, image_room: usize) -> Vec<u8> {
        let mut out = Vec::new();
        self.write_snapshot_into(&mut out, with_history, image_room);
        out
    }

    fn write_snapshot_into(&self, out: &mut Vec<u8>, with_history: bool, image_room: usize) {
        let g = &self.grid;
        let mut style = Style::DEFAULT;
        // The size of cells, which no terminal output carries, first: what
        // follows, and is fed after, may depend on it.
        if let Some((width, height)) = g.cell_pixels {
            out.extend_from_slice(format!("\x1b_{CELL_PIXELS}{width}x{height}\x1b\\").as_bytes());
        }
        // And the colors a window told, which no terminal output sets.
        if let Some(Colors { foreground: f, background: b, cursor: c }) = g.colors {
            let hex = |[r, g, b]: [u8; 3]| format!("{r:02x}{g:02x}{b:02x}");
            out.extend_from_slice(format!("\x1b_{COLORS}{},{},{}\x1b\\", hex(f), hex(b), hex(c)).as_bytes());
        }
        // The titles saved, each set and saved in turn; then the title.
        let write_title = |out: &mut Vec<u8>, title: &str| {
            out.extend_from_slice(b"\x1b]2;");
            out.extend_from_slice(title.as_bytes());
            out.extend_from_slice(b"\x1b\\");
        };
        for title in &g.titles {
            write_title(out, title);
            out.extend_from_slice(b"\x1b[22;2t");
        }
        if !g.title.is_empty() || !g.titles.is_empty() {
            write_title(out, &g.title);
        }
        for record in &g.records {
            status::write(out, record);
        }
        // The main screen first, whichever is shown.
        let main = g.underneath.as_deref().map_or(&g.cells, |main| &main.cells);
        let history = if with_history { g.history.len() } else { 0 };
        let wrapped = |i: usize| match i.checked_sub(history) {
            Some(row) => main[row].last().is_some_and(Cell::wrapped),
            None => g.history.wrapped(i),
        };
        for i in 0..history + main.len() {
            let goes_on = i > 0 && wrapped(i - 1);
            if i > 0 {
                // A row scrolled in takes the pen's background: the rebuilt
                // screen must scroll in plain rows, as the original did.
                if style.bg != Color::DEFAULT {
                    write_pen(out, &g.links, &mut style, Style::DEFAULT);
                }
                // A row the one before goes on in is reached by wrapping, its
                // first cluster joining nothing before it.
                out.extend_from_slice(if goes_on { b"\x1b\\" } else { b"\r\n" });
            }
            let at = out.len();
            let written = match i.checked_sub(history) {
                Some(row) => g.write_row(out, &main[row], &mut style),
                None => g.history.write(out, i),
            };
            if goes_on {
                let blank = out.len() == at;
                write_pen(out, &g.links, &mut style, Style::DEFAULT);
                // A blank row still wraps there; and a row scrolled in by
                // wrapping took the pen of the cluster that wrapped, which
                // the rest of it never had.
                if blank {
                    out.push(b' ');
                }
                if written < g.cols() {
                    out.extend_from_slice(b"\x1b[K");
                }
            }
        }
        // The main screen's images, once its rows are in place: nothing
        // that follows scrolls them.
        g.underneath.as_deref().map_or(&g.images, |main| &main.images).write(out, image_room);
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
        // Rows are written, and pending wraps re-armed, in ASCII; a cursor
        // saved takes its sets with it, and they are ASCII again after.
        let (mut charsets, ascii) = (Charsets::default(), Charsets::default());
        if let Some(main) = g.underneath.as_deref() {
            // What the main screen keeps of its own, then the switch, then
            // the alternate screen's rows, each placed: nothing may scroll.
            if let Some(saved) = main.saved {
                g.write_place(out, &mut style, &mut origin, saved.origin, &main.cells, saved.row, saved.col);
                write_pen(out, &g.links, &mut style, saved.pen);
                saved.charsets.write(out, &mut charsets);
                out.extend_from_slice(b"\x1b7");
                ascii.write(out, &mut charsets);
            }
            for flags in &main.keyboard {
                out.extend_from_slice(format!("\x1b[>{flags}u").as_bytes());
            }
            if origin {
                out.extend_from_slice(b"\x1b[?6l");
                origin = false;
            }
            out.extend_from_slice(b"\x1b[?1047h");
            for (i, row) in g.cells.iter().enumerate() {
                if row.iter().any(|cell| *cell != Cell::BLANK) {
                    out.extend_from_slice(format!("\x1b[{};1H", i + 1).as_bytes());
                    g.write_row(out, row, &mut style);
                }
            }
            g.images.write(out, image_room);
        }
        if let Some(saved) = g.saved {
            g.write_place(out, &mut style, &mut origin, saved.origin, &g.cells, saved.row, saved.col);
            write_pen(out, &g.links, &mut style, saved.pen);
            saved.charsets.write(out, &mut charsets);
            out.extend_from_slice(b"\x1b7");
            ascii.write(out, &mut charsets);
        }
        g.write_place(out, &mut style, &mut origin, g.modes.origin, &g.cells, g.row, g.col);
        write_pen(out, &g.links, &mut style, g.pen);
        // Last, so that none of them changed how the rows were written.
        g.write_modes(out);
        // The sets printing draws from now: the cluster REP repeats, printed
        // again below, was printed from them, which drew it as it is.
        g.charsets.write(out, &mut charsets);
        // REP repeats the cluster just printed, and the next code point may
        // join it: print it again, last, in place. In insert mode a
        // deletion first makes room for it.
        if let Some(col) = g.last {
            let first = if g.modes.origin { g.top } else { 0 };
            let cell = &g.cells[g.row][col];
            out.extend_from_slice(format!("\x1b[{};{}H", g.row - first + 1, col + 1).as_bytes());
            if g.modes.insert {
                out.extend_from_slice(format!("\x1b[{}P", cell.width()).as_bytes());
            }
            out.extend_from_slice(g.text(cell).as_bytes());
        } else if g.col == g.cols() {
            // Re-arming the pending wrap printed a character REP must not
            // repeat: an escape sequence that does nothing forgets it.
            out.extend_from_slice(b"\x1b\\");
        }
        out.extend(self.parser.pending());
    }
}

/// The rows that have scrolled off the top, the oldest first, each kept as
/// the bytes that draw it from the default pen back to it: a small part of
/// what its cells take, and what a snapshot writes as it is. One ring of
/// bytes, so that a row entering takes no new memory once it is full.
#[derive(Debug, Default)]
struct History {
    bytes: VecDeque<u8>,
    rows: VecDeque<Kept>,
    /// Where the first row kept starts, counted as each row's end is.
    start: u32,
    /// The rows kept that end a line: the lines kept, but for one going on
    /// in the screen's rows.
    ends: usize,
}

/// A row of the history.
#[derive(Debug, Clone, Copy)]
struct Kept {
    /// Where its bytes end, counted from the first byte of the history
    /// since it was last cleared, around past `u32::MAX`: the history
    /// never holds as many bytes.
    end: u32,
    /// The columns its cells take, to the last that is not blank.
    cols: u16,
    /// It goes on in the next row, as autowrap took its text there: what
    /// its bytes have no way to say.
    wrapped: bool,
}

impl History {
    fn len(&self) -> usize {
        self.rows.len()
    }

    /// The bytes of row `i`, in at most two pieces.
    pub(crate) fn row(&self, i: usize) -> (&[u8], &[u8]) {
        self.range(i, i)
    }

    /// The bytes of rows `first..=last`, in at most two pieces.
    pub(crate) fn range(&self, first: usize, last: usize) -> (&[u8], &[u8]) {
        let from = self.at(if first == 0 { self.start } else { self.rows[first - 1].end });
        let to = self.at(self.rows[last].end);
        let (a, b) = self.bytes.as_slices();
        if to <= a.len() {
            (&a[from..to], &[])
        } else if from >= a.len() {
            (&b[from - a.len()..to - a.len()], &[])
        } else {
            (&a[from..], &b[..to - a.len()])
        }
    }

    /// Whether row `i` goes on in the next.
    pub(crate) fn wrapped(&self, i: usize) -> bool {
        self.rows[i].wrapped
    }

    /// Writes row `i`, from the default pen back to it: history rows are
    /// written before any other. Returns the columns it takes.
    fn write(&self, out: &mut Vec<u8>, i: usize) -> usize {
        let (a, b) = self.row(i);
        out.extend_from_slice(a);
        out.extend_from_slice(b);
        usize::from(self.rows[i].cols)
    }

    /// The text of row `i`: its bytes but for their escape sequences,
    /// without the blanks at its end.
    fn text(&self, i: usize) -> String {
        let mut text = Vec::new();
        self.text_into(i, &mut text);
        String::from_utf8(text).unwrap_or_default().trim_end().to_owned()
    }

    /// Puts the text of row `i` at the end of `out`: its bytes but for their
    /// escape sequences, to its last cell that is not blank.
    fn text_into(&self, i: usize, out: &mut Vec<u8>) {
        let (a, b) = self.row(i);
        let mut bytes = a.iter().chain(b).copied();
        while let Some(byte) = bytes.next() {
            match byte {
                // SGR, a link, or an escape sequence that does nothing:
                // ESC \.
                0x1b => match bytes.next() {
                    Some(b'[') => drop(bytes.by_ref().find(|b| (0x40..=0x7e).contains(b))),
                    // Up to ST: a link's URI has no ESC in it.
                    Some(b']') => drop(bytes.by_ref().find(|&b| b == 0x1b).and_then(|_| bytes.next())),
                    _ => {}
                },
                _ => out.push(byte),
            }
        }
    }

    /// Puts a row of `cols` columns at the end, forgetting the oldest rows
    /// first so that at most `max_lines` lines, at least one, of at most
    /// `max_bytes` are kept: a row larger alone is not kept, and neither is
    /// any other.
    fn add(&mut self, row: &[u8], cols: u16, wrapped: bool, max_lines: usize, max_bytes: usize) {
        let (ending, cost) = (usize::from(!wrapped), row.len() + HISTORY_ROW_BYTES);
        while !self.rows.is_empty() && (self.ends + ending > max_lines || self.cost() + cost > max_bytes) {
            self.forget_oldest();
        }
        if cost <= max_bytes {
            self.push(row, &[], cols, wrapped);
        }
    }

    /// The bytes the rows kept take: what draws them, and what keeps them.
    fn cost(&self) -> usize {
        self.bytes.len() + self.rows.len() * HISTORY_ROW_BYTES
    }

    fn push(&mut self, a: &[u8], b: &[u8], cols: u16, wrapped: bool) {
        let len = a.len() + b.len();
        // An eighth more at a time, so that at most an eighth is unused.
        if self.bytes.len() + len > self.bytes.capacity() {
            self.bytes.reserve_exact(len.max(self.bytes.len() / 8));
        }
        if self.rows.len() == self.rows.capacity() {
            self.rows.reserve_exact(1.max(self.rows.len() / 8));
        }
        let end = self.end().wrapping_add(len as u32);
        if !a.is_empty() {
            self.bytes.extend(a);
        }
        if !b.is_empty() {
            self.bytes.extend(b);
        }
        self.rows.push_back(Kept { end, cols, wrapped });
        self.ends += usize::from(!wrapped);
    }

    /// Where the newest row ends.
    fn end(&self) -> u32 {
        self.rows.back().map_or(self.start, |kept| kept.end)
    }

    /// Where a count of bytes falls among the bytes kept.
    fn at(&self, count: u32) -> usize {
        count.wrapping_sub(self.start) as usize
    }

    /// Forgets the oldest rows until at most `max_lines` lines of at most
    /// `max_bytes` are kept; with no line, no row.
    fn keep(&mut self, max_lines: usize, max_bytes: usize) {
        while !self.rows.is_empty() && (self.ends > max_lines || max_lines == 0 || self.cost() > max_bytes) {
            self.forget_oldest();
        }
    }

    fn forget_oldest(&mut self) {
        if let Some(kept) = self.rows.pop_front() {
            self.bytes.drain(..self.at(kept.end));
            self.start = kept.end;
            self.ends -= usize::from(!kept.wrapped);
        }
    }

    /// Takes the newest row out, its bytes into `into`; tells whether it
    /// goes on in the next.
    fn pop(&mut self, into: &mut Vec<u8>) -> Option<bool> {
        let kept = self.rows.pop_back()?;
        self.ends -= usize::from(!kept.wrapped);
        let from = self.at(self.end());
        into.clear();
        into.extend(self.bytes.range(from..));
        self.bytes.truncate(from);
        Some(kept.wrapped)
    }

    fn clear(&mut self) {
        *self = History::default();
    }
}

/// The rows a resize gives a new height: those of the screen shown, or of
/// the main screen while the alternate one is.
#[derive(Clone, Copy)]
enum Rows {
    Shown,
    Main,
}

/// Prints one cell, first changing the pen if the cell needs another
/// style; the second half of a wide character was printed with the first.
pub(crate) fn write_cell(out: &mut Vec<u8>, links: &Links, text: &str, cell: &Cell, style: &mut Style) {
    if cell.width() == 0 {
        return;
    }
    write_pen(out, links, style, cell.style);
    out.extend_from_slice(text.as_bytes());
}

/// Changes the pen written from `from` to `to`: its link by OSC 8, the
/// rest by SGR.
pub(crate) fn write_pen(out: &mut Vec<u8>, links: &Links, from: &mut Style, to: Style) {
    if from.link != to.link {
        out.extend_from_slice(b"\x1b]8;;");
        out.extend_from_slice(links.uri(to.link).unwrap_or_default().as_bytes());
        out.extend_from_slice(b"\x1b\\");
    }
    if from.unlinked() != to.unlinked() {
        write_sgr(out, &to);
    }
    *from = to;
}

/// The bytes base64 text holds, padded or not; none if it is no base64, as
/// `?` is.
/// The characters of base64, by the six bits each stands for.
const BASE64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Writes `bytes` in base64, padded.
pub(crate) fn write_base64(out: &mut Vec<u8>, bytes: &[u8]) {
    out.reserve(bytes.len().div_ceil(3) * 4);
    let six = |n: u32, shift: u32| BASE64[(n >> shift & 63) as usize];
    // Three bytes make four characters.
    let (whole, rest) = bytes.as_chunks::<3>();
    for &[a, b, c] in whole {
        let n = u32::from(a) << 16 | u32::from(b) << 8 | u32::from(c);
        out.extend_from_slice(&[six(n, 18), six(n, 12), six(n, 6), six(n, 0)]);
    }
    let n = rest.iter().enumerate().fold(0u32, |n, (i, &b)| n | u32::from(b) << (16 - 8 * i));
    match rest.len() {
        0 => {}
        1 => out.extend_from_slice(&[six(n, 18), six(n, 12), b'=', b'=']),
        _ => out.extend_from_slice(&[six(n, 18), six(n, 12), six(n, 6), b'=']),
    }
}

pub(crate) fn base64(text: &[u8]) -> Option<Vec<u8>> {
    // Each character's six bits; past 63, no character of base64.
    const SIXES: [u8; 256] = {
        let (mut table, mut i) = ([0xff; 256], 0);
        while i < 64 {
            table[BASE64[i] as usize] = i as u8;
            i += 1;
        }
        table
    };
    let text = text.strip_suffix(b"==").or_else(|| text.strip_suffix(b"=")).unwrap_or(text);
    let mut out = Vec::with_capacity(text.len() / 4 * 3 + 2);
    // Four characters make three bytes.
    let (whole, rest) = text.as_chunks::<4>();
    for quad in whole {
        let [a, b, c, d] = quad.map(|x| SIXES[usize::from(x)]);
        if (a | b | c | d) > 63 {
            return None;
        }
        let n = u32::from(a) << 18 | u32::from(b) << 12 | u32::from(c) << 6 | u32::from(d);
        out.extend_from_slice(&[(n >> 16) as u8, (n >> 8) as u8, n as u8]);
    }
    let mut n = 0u32;
    for &x in rest {
        let six = SIXES[usize::from(x)];
        if six > 63 {
            return None;
        }
        n = n << 6 | u32::from(six);
    }
    // A last character alone holds no byte; two hold one, three two.
    match rest.len() {
        0 => {}
        1 => return None,
        2 => out.push((n >> 4) as u8),
        _ => out.extend_from_slice(&[(n >> 10) as u8, (n >> 2) as u8]),
    }
    Some(out)
}

/// Leaves a row going on in the next as it did before its cells changed:
/// whether it does is the row's, which writing in it, inserting or deleting
/// keep; erasing its last column ends it.
fn keep_wrap(line: &mut [Cell], wrapped: bool) {
    if let (true, Some(last)) = (wrapped, line.last_mut()) {
        *last = last.ending_wrapped();
    }
}

/// Blanks the half of a wide character that something written next to
/// `at` left alone: a second half at `at` without its first, or a first
/// half before `at` without its second. Every change to a row mends the
/// edges of what it changed.
fn mend(row: &mut [Cell], at: usize, blank: Cell) {
    if row.get(at).is_some_and(|cell| cell.width() == 0) && (at == 0 || row[at - 1].width() != 2) {
        row[at] = blank;
    }
    if at > 0 && row.get(at - 1).is_some_and(|cell| cell.width() == 2) && row.get(at).is_none_or(|cell| cell.width() != 0) {
        row[at - 1] = blank;
    }
}

/// The SGR sequence that sets the pen to `style` from any pen.
pub(crate) fn write_sgr(out: &mut Vec<u8>, style: &Style) {
    // Each group is one setting; a sequence carries at most 16 parameters,
    // which every terminal reads, so a long pen takes more than one.
    // Write the digits straight into the row. Even a short colored log
    // line can change the pen many times.
    if *style == Style::DEFAULT {
        out.extend_from_slice(b"\x1b[0m");
        return;
    }
    out.extend_from_slice(b"\x1b[0");
    let mut params = 1;
    let mut group = |values: &[u8], separator| {
        if params + values.len() > 16 {
            out.extend_from_slice(b"m\x1b[");
            params = 0;
        }
        for (i, &n) in values.iter().enumerate() {
            if i > 0 {
                out.push(separator);
            } else if params > 0 {
                out.push(b';');
            }
            // The color space in 58:2::r:g:b is left empty.
            if i == 2 && values.starts_with(&[58, 2]) {
                continue;
            }
            if n >= 100 {
                out.push(b'0' + n / 100);
            }
            if n >= 10 {
                out.push(b'0' + n / 10 % 10);
            }
            out.push(b'0' + n % 10);
        }
        params += values.len();
    };
    let attrs = [
        (Attrs::BOLD, 1),
        (Attrs::DIM, 2),
        (Attrs::ITALIC, 3),
        (Attrs::BLINK, 5),
        (Attrs::INVERSE, 7),
        (Attrs::HIDDEN, 8),
        (Attrs::STRIKE, 9),
        (Attrs::OVERLINE, 53),
    ];
    for (attr, code) in attrs {
        if style.attrs.contains(attr) {
            group(&[code], b';');
        }
    }
    match style.underline {
        Underline::None => {}
        Underline::Single => group(&[4], b':'),
        Underline::Double => group(&[4, 2], b':'),
        Underline::Curly => group(&[4, 3], b':'),
        Underline::Dotted => group(&[4, 4], b':'),
        Underline::Dashed => group(&[4, 5], b':'),
    }
    for (color, base) in [(style.fg, 30), (style.bg, 40)] {
        match color.kind() {
            ColorKind::Default => {}
            ColorKind::Indexed(n @ 0..8) => group(&[base + n], b';'),
            ColorKind::Indexed(n @ 8..16) => group(&[base + 60 + n - 8], b';'),
            ColorKind::Indexed(n) => group(&[base + 8, 5, n], b';'),
            ColorKind::Rgb(r, g, b) => group(&[base + 8, 2, r, g, b], b';'),
        }
    }
    match style.underline_color.kind() {
        ColorKind::Default => {}
        ColorKind::Indexed(n) => group(&[58, 5, n], b':'),
        ColorKind::Rgb(r, g, b) => group(&[58, 2, 0, r, g, b], b':'),
    }
    out.push(b'm');
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cursor {
    pub row: usize,
    pub col: usize,
}

#[derive(Debug)]
struct Grid {
    cells: Vec<Row>,
    history: History,
    prompts: prompts::Prompts,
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
    /// The column of the cluster just printed, on the cursor's row: REP
    /// repeats it, and the next code point may join it. Anything else in
    /// between forgets it.
    last: Option<usize>,
    /// What happened since the events were last taken.
    events: Vec<Event>,
    /// A kitty notification whose chunks are still coming.
    notifying: Option<Notifying>,
    /// The kitty keyboard protocol's stack of flags, newest last.
    keyboard: Vec<u8>,
    /// The main screen, while the alternate screen is shown.
    underneath: Option<Box<Underneath>>,
    /// The character sets printing draws from.
    charsets: Charsets,
    /// The colors a window draws with, as it told them, for programs that
    /// ask.
    colors: Option<Colors>,
    /// What the program calls its terminal, without control characters.
    title: String,
    /// The titles programs saved to put back as they leave, oldest first.
    titles: Vec<String>,
    /// Counts the changes to `title`.
    title_version: u64,
    /// The program's status reports, the least recently updated first.
    records: Vec<Record>,
    /// Counts the changes to `records`.
    records_version: u64,
    /// Counts the times the program took all of them back.
    cleared: u64,
    /// How often the root record came to say that it works.
    worked: u32,
    /// The text of clusters too long for their cells.
    clusters: Clusters,
    /// The hyperlinks cells and pens hold.
    links: Links,
    /// The images programs sent the screen shown, by the kitty graphics
    /// protocol.
    images: graphics::Images,
    /// The size of a cell in pixels, as the window that shows the screen
    /// draws it, once it has told it.
    cell_pixels: Option<(u16, u16)>,
    /// The most lines the history keeps, each the rows autowrap made of it.
    history_lines: usize,
    /// The most bytes it keeps them in.
    history_bytes: usize,
    /// A row as it enters the history, or leaves it: kept, so that no row
    /// takes new memory.
    encoded: Vec<u8>,
    /// Rows scrolled off the top of whichever screen was shown.
    scrolled: u64,
    /// Rows that have entered the history, kept or not, less those a
    /// taller screen took back.
    history_total: u64,
    /// Bumped whenever existing history rows are renumbered or cleared, so
    /// an incremental find knows to start over.
    history_epoch: u64,
    /// Whether the frame the program is drawing (mode 2026) erased the whole
    /// screen first, and how many whole ones did.
    wiped: bool,
    anew: u64,
}

/// Grapheme clusters too long to fit in a cell, which cells name by
/// index. A cluster's text never changes; one printed again is found.
#[derive(Debug, Default)]
struct Clusters {
    texts: Vec<Box<str>>,
    index: HashMap<Box<str>, u32>,
    /// How many clusters were kept when they were last renumbered.
    kept: usize,
    /// How many times they were renumbered.
    renumbered: u64,
}

/// The hyperlinks of a screen's cells and pens, numbered as clusters are.
#[derive(Debug, Default)]
pub(crate) struct Links {
    uris: Vec<Box<str>>,
    index: HashMap<Box<str>, usize>,
    /// How many links were kept when they were last renumbered.
    kept: usize,
    /// How many times they were renumbered.
    renumbered: u64,
}

impl Links {
    pub(crate) fn uri(&self, link: Link) -> Option<&str> {
        link.index().and_then(|i| self.uris.get(i)).map(|uri| &**uri)
    }
}

/// What the main screen keeps of its own while the alternate one is shown;
/// the cursor, pen, modes, tab stops and scroll region are shared.
#[derive(Debug)]
struct Underneath {
    cells: Vec<Row>,
    saved: Option<Saved>,
    keyboard: Vec<u8>,
    images: graphics::Images,
}

/// The cursor as DECSC saves it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Saved {
    row: usize,
    /// One past the last column keeps a pending wrap.
    col: usize,
    pen: Style,
    origin: bool,
    charsets: Charsets,
}

/// The character sets a program designated as G0 and G1, and which of them
/// printing uses: DEC's special graphics, which draws lines where ASCII
/// letters are sent, or ASCII.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Charsets {
    /// Whether G0 and G1 are DEC's special graphics.
    graphics: [bool; 2],
    /// G1 shifted in, by SO; G0 by SI.
    shifted: bool,
}

impl Charsets {
    /// Whether what is printed now is drawn from DEC's special graphics.
    fn graphics(&self) -> bool {
        self.graphics[usize::from(self.shifted)]
    }

    /// Writes what brings a screen whose sets are `now` to these.
    fn write(&self, out: &mut Vec<u8>, now: &mut Charsets) {
        for (set, designate) in b"()".iter().copied().enumerate() {
            if self.graphics[set] != now.graphics[set] {
                out.extend_from_slice(&[0x1b, designate, if self.graphics[set] { b'0' } else { b'B' }]);
            }
        }
        if self.shifted != now.shifted {
            out.push(if self.shifted { 0x0e } else { 0x0f });
        }
        *now = *self;
    }
}

/// What DEC's special graphics draws for `c`: lines, corners and symbols
/// for 0x5f to 0x7e, as the VT100's table has them; anything else as it is.
fn dec_graphic(c: char) -> char {
    const DRAWN: [char; 32] = [
        '\u{a0}', '\u{25c6}', '\u{2592}', '\u{2409}', '\u{240c}', '\u{240d}', '\u{240a}', '\u{b0}', '\u{b1}', '\u{2424}', '\u{240b}', '\u{2518}', '\u{2510}', '\u{250c}', '\u{2514}', '\u{253c}',
        '\u{23ba}', '\u{23bb}', '\u{2500}', '\u{23bc}', '\u{23bd}', '\u{251c}', '\u{2524}', '\u{2534}', '\u{252c}', '\u{2502}', '\u{2264}', '\u{2265}', '\u{3c0}', '\u{2260}', '\u{a3}', '\u{b7}',
    ];
    match c {
        '\u{5f}'..='\u{7e}' => DRAWN[c as usize - 0x5f],
        _ => c,
    }
}

/// The modes a program sets, which matter to whoever draws its screen or
/// sends it input.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Modes {
    /// DECOM: positions count from the scroll region, which holds the cursor.
    pub origin: bool,
    /// DECAWM: text reaching the right edge continues on the next row.
    pub autowrap: bool,
    /// IRM: text pushes the rest of its row right instead of replacing it.
    pub insert: bool,
    /// LNM: a line feed also returns the carriage.
    pub newline: bool,
    /// DECTCEM.
    pub cursor_visible: bool,
    /// DECSCUSR's shape; `None` leaves it to the user.
    pub cursor_shape: Option<CursorShape>,
    /// Whether the cursor blinks; `None` leaves it to the user.
    pub cursor_blink: Option<bool>,
    /// DECCKM: arrow keys send application sequences.
    pub app_cursor_keys: bool,
    /// DECKPAM: the keypad sends application sequences.
    pub app_keypad: bool,
    pub bracketed_paste: bool,
    pub focus_events: bool,
    pub mouse: MouseTracking,
    pub mouse_format: MouseFormat,
    /// The wheel sends arrow keys on the alternate screen.
    pub alternate_scroll: bool,
    /// Mode 2026: the program is drawing a frame; show the screen as it was.
    pub synchronized: bool,
    /// DECSCNM: the whole screen in reverse video.
    pub reverse_video: bool,
    /// The kitty keyboard protocol's flags in effect.
    pub keyboard: u8,
    /// xterm's modifyOtherKeys, 0 to 2, as vim sets it: at 2, a key with
    /// modifiers is written `CSI 27 ; modifiers ; key ~`.
    pub modify_other_keys: u8,
    /// The alternate screen is shown: no history, and the main screen waits
    /// underneath.
    pub alt_screen: bool,
}

impl Default for Modes {
    fn default() -> Self {
        Self {
            origin: false,
            autowrap: true,
            insert: false,
            newline: false,
            cursor_visible: true,
            cursor_shape: None,
            cursor_blink: None,
            app_cursor_keys: false,
            app_keypad: false,
            bracketed_paste: false,
            focus_events: false,
            mouse: MouseTracking::None,
            mouse_format: MouseFormat::Default,
            // As modern terminals have it, unlike xterm: the wheel scrolls
            // less and man.
            alternate_scroll: true,
            synchronized: false,
            reverse_video: false,
            keyboard: 0,
            modify_other_keys: 0,
            alt_screen: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CursorShape {
    Block,
    Underline,
    Bar,
}

/// Which mouse events a program asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseTracking {
    None,
    /// Mode 9: presses only.
    Press,
    /// Mode 1000: presses and releases.
    PressRelease,
    /// Mode 1002: and motion while a button is held.
    Drag,
    /// Mode 1003: and all motion.
    Motion,
}

/// How mouse events are written to a program.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseFormat {
    /// X10's bytes.
    Default,
    /// Mode 1005.
    Utf8,
    /// Mode 1006.
    Sgr,
    /// Mode 1015.
    Urxvt,
    /// Mode 1016: SGR with pixel positions.
    SgrPixels,
}

/// How deep the kitty keyboard protocol's stack of flags goes; a push onto
/// a full stack forgets the oldest.
const KEYBOARD_STACK: usize = 8;


impl Grid {
    fn cols(&self) -> usize {
        self.cells[0].columns()
    }

    /// Moves the cursor, which always stays on the screen; any pending wrap
    /// is dropped.
    fn go_to(&mut self, row: usize, col: usize) {
        self.row = row.min(self.cells.len() - 1);
        self.col = col.min(self.cols() - 1);
    }

    /// Writes what puts the cursor at `row`, `col` (one past the last column
    /// for a pending wrap) of `cells`, the rows of the screen it is on, with
    /// origin mode as `origin`, given the origin mode of the screen being
    /// written to.
    #[allow(clippy::too_many_arguments)]
    fn write_place(&self, out: &mut Vec<u8>, style: &mut Style, now: &mut bool, origin: bool, cells: &[Row], row: usize, col: usize) {
        if origin != *now {
            out.extend_from_slice(if origin { b"\x1b[?6h" } else { b"\x1b[?6l" });
            *now = origin;
        }
        let first = if origin { self.top } else { 0 };
        let cols = self.cols();
        let line = &cells[row];
        // A pending wrap is re-armed by printing the last character again,
        // from its first half if it is wide.
        let at = match col == cols && line[cols - 1].width() == 0 {
            true => cols - 2,
            false => col.min(cols - 1),
        };
        out.extend_from_slice(format!("\x1b[{};{}H", row.saturating_sub(first) + 1, at + 1).as_bytes());
        if col == cols {
            write_cell(out, &self.links, self.text(&line[at]), &line[at], style);
        }
    }

    /// Writes what sets every mode that differs from a new screen's.
    fn write_modes(&self, out: &mut Vec<u8>) {
        let m = &self.modes;
        let flags = [
            (m.insert, "\x1b[4h"),
            (m.newline, "\x1b[20h"),
            (!m.autowrap, "\x1b[?7l"),
            (!m.cursor_visible, "\x1b[?25l"),
            (m.app_cursor_keys, "\x1b[?1h"),
            (m.app_keypad, "\x1b="),
            (m.bracketed_paste, "\x1b[?2004h"),
            (m.focus_events, "\x1b[?1004h"),
            (!m.alternate_scroll, "\x1b[?1007l"),
            (m.synchronized, "\x1b[?2026h"),
            (m.reverse_video, "\x1b[?5h"),
            (m.mouse == MouseTracking::Press, "\x1b[?9h"),
            (m.mouse == MouseTracking::PressRelease, "\x1b[?1000h"),
            (m.mouse == MouseTracking::Drag, "\x1b[?1002h"),
            (m.mouse == MouseTracking::Motion, "\x1b[?1003h"),
            (m.mouse_format == MouseFormat::Utf8, "\x1b[?1005h"),
            (m.mouse_format == MouseFormat::Sgr, "\x1b[?1006h"),
            (m.mouse_format == MouseFormat::Urxvt, "\x1b[?1015h"),
            (m.mouse_format == MouseFormat::SgrPixels, "\x1b[?1016h"),
        ];
        for (set, sequence) in flags {
            if set {
                out.extend_from_slice(sequence.as_bytes());
            }
        }
        // DECSCUSR sets both; a blinking setting of its own comes after.
        if let Some(shape) = m.cursor_shape {
            let base = match shape {
                CursorShape::Block => 1,
                CursorShape::Underline => 3,
                CursorShape::Bar => 5,
            };
            let steady = u8::from(m.cursor_blink == Some(false));
            out.extend_from_slice(format!("\x1b[{} q", base + steady).as_bytes());
        } else if let Some(blink) = m.cursor_blink {
            out.extend_from_slice(if blink { b"\x1b[?12h" } else { b"\x1b[?12l" });
        }
        for flags in &self.keyboard {
            out.extend_from_slice(format!("\x1b[>{flags}u").as_bytes());
        }
        if m.modify_other_keys != 0 {
            out.extend_from_slice(format!("\x1b[>4;{}m", m.modify_other_keys).as_bytes());
        }
    }

    /// Prints a run of printable ASCII as `print` prints each character in
    /// turn, placing it a row's worth at a time once no character of it can
    /// join the cluster before it.
    fn print_ascii(&mut self, run: &[u8]) {
        if self.charsets.graphics() {
            run.iter().for_each(|&byte| self.print(char::from(byte)));
            return;
        }
        let mut rest = run;
        // A cluster holds on to an ASCII character only while it ends in a
        // Prepend one, even full and taking no more; inserting moves what is
        // there; and with no wrapping, each character past the edge takes
        // the last column again: one at a time, then.
        while let Some((&byte, after)) = rest.split_first() {
            let alone = || self.last.is_none_or(|col| self.text(&self.cells[self.row][col]).as_bytes().last().is_some_and(u8::is_ascii));
            if self.modes.autowrap && !self.modes.insert && alone() {
                break;
            }
            self.print(char::from(byte));
            rest = after;
        }
        while !rest.is_empty() {
            let cols = self.cols();
            if self.col == cols {
                self.wrap();
                // A long run may have begun in a previous PTY read, in
                // the middle of a row. Once it wraps at the bottom the
                // remaining full rows can go straight into history.
                if rest.len() > cols && self.row == self.bottom {
                    self.last = None;
                    if let Some(taken) = self.flood(rest) {
                        rest = &rest[taken..];
                    }
                }
            }
            let (col, pen, blank) = (self.col, self.pen, self.blank());
            let n = rest.len().min(cols - col);
            let line = &mut self.cells[self.row][..];
            let wrapped = line[cols - 1].wrapped();
            for (cell, &byte) in line[col..col + n].iter_mut().zip(rest) {
                *cell = Cell::ascii(byte, pen);
            }
            mend(line, col, blank);
            mend(line, col + n, blank);
            keep_wrap(line, wrapped);
            self.last = Some(col + n - 1);
            self.col = col + n;
            rest = &rest[n..];
        }
    }

    /// A run of independent UTF-8 characters on this row. As with ASCII,
    /// only the two edges of the run can leave half a wide cell behind.
    fn print_triples(&mut self, bytes: &[u8]) -> usize {
        if !self.modes.autowrap || self.modes.insert || self.last.is_some_and(|col| self.cells[self.row][col].as_ascii().is_none()) {
            return 0;
        }
        let (start, cols, blank) = (self.col, self.cols(), self.blank());
        let line = &mut self.cells[self.row][..];
        let wrapped = line[cols - 1].wrapped();
        let (mut at, mut col) = (0, start);
        for &triple in bytes.as_chunks::<3>().0 {
            let width = unicode::triple_width(triple);
            if width == 0 || col + width > cols {
                break;
            }
            line[col] = Cell::triple(triple, self.pen, width);
            if width == 2 {
                line[col + 1] = Cell::tail(self.pen);
            }
            self.last = Some(col);
            col += width;
            at += 3;
        }
        if at > 0 {
            mend(line, start, blank);
            mend(line, col, blank);
            keep_wrap(line, wrapped);
            self.col = col;
        }
        at
    }

    /// Writes `cell`, `width` columns wide, at `col` of the cursor's row;
    /// when `inserting`, insert mode first pushes the rest of the row right.
    fn place_cluster(&mut self, col: usize, cell: Cell, width: usize, inserting: bool) {
        let (cols, blank) = (self.cols(), self.blank());
        let line = &mut self.cells[self.row][..];
        let wrapped = line[cols - 1].wrapped();
        if self.modes.insert && inserting {
            line[col..].rotate_right(width);
            mend(line, cols, blank);
        }
        line[col] = cell;
        if width == 2 {
            line[col + 1] = Cell::tail(cell.style);
        }
        mend(line, col, blank);
        mend(line, col + width, blank);
        keep_wrap(line, wrapped);
    }

    /// Where the cursor goes after a cluster `width` columns wide at `col`:
    /// past it, or to the last column without autowrap.
    fn after(&self, col: usize, width: usize) -> usize {
        match col + width < self.cols() || self.modes.autowrap {
            true => col + width,
            false => self.cols() - 1,
        }
    }

    /// The column of the cluster left of the cursor: the cell before it,
    /// or the first half of a wide cluster there.
    fn left_of_cursor(&self) -> Option<usize> {
        let col = self.col.checked_sub(1)?;
        match self.cells[self.row][col].width() {
            0 => col.checked_sub(1),
            _ => Some(col),
        }
    }

    /// Makes the cluster at `col` of the cursor's row `text`, one code
    /// point longer than it was. A cluster that becomes wide takes the next
    /// column too, or moves whole to the next row from the last; a code
    /// point it has no room for is not taken. `continuing` says whether
    /// the cluster was the one just printed, which REP repeats.
    fn join(&mut self, col: usize, text: &str, continuing: bool) {
        if text.chars().count() > CLUSTER_MAX {
            return;
        }
        let cols = self.cols();
        let old = self.cells[self.row][col];
        let width = unicode::cluster_width(text).max(old.width());
        let mut col = col;
        if width > old.width() && col + 1 == cols {
            if !self.modes.autowrap || cols < 2 {
                return;
            }
            let blank = self.blank();
            let line = &mut self.cells[self.row][..];
            line[col] = blank;
            mend(line, col, blank);
            self.line_feed();
            col = 0;
            let cell = self.store(text, old.style, width);
            self.place_cluster(col, cell, width, true);
        } else {
            let cell = self.store(text, old.style, width);
            if width > old.width() && self.modes.insert {
                // Growing in insert mode pushes the rest of the row right.
                let blank = self.blank();
                let line = &mut self.cells[self.row][..];
                line[col + 1..].rotate_right(1);
                mend(line, cols, blank);
            }
            self.place_cluster(col, cell, width, false);
        }
        if width > old.width() {
            self.col = self.after(col, width);
        }
        if continuing {
            self.last = Some(col);
        }
    }

    /// A cell showing `text`: holding it itself if it fits, else naming it
    /// among the screen's clusters.
    fn store(&mut self, text: &str, style: Style, width: usize) -> Cell {
        if let Some(cell) = Cell::inline(text, style, width) {
            return cell;
        }
        Cell::indexed(self.intern_cluster(text), style, width)
    }

    fn intern_cluster(&mut self, text: &str) -> u32 {
        if let Some(&index) = self.clusters.index.get(text) {
            return index;
        }
        if self.clusters.texts.len() >= CLUSTERS_MIN.max(2 * self.clusters.kept) {
            self.renumber();
        }
        let index = self.clusters.texts.len() as u32;
        self.clusters.texts.push(text.into());
        self.clusters.index.insert(text.into(), index);
        index
    }

    /// A command of the kitty graphics protocol: what follows the `G`.
    fn graphics(&mut self, data: &[u8]) {
        let Some(command) = graphics::parse(data) else { return };
        if self.images.swallow(&command) {
            return;
        }
        // The places the history keeps stay with it; the alternate screen
        // keeps none.
        let above = if self.underneath.is_none() { self.history_lines } else { 0 };
        self.images.prune(above);
        match command.action {
            b't' | b'T' | b'q' => {
                let (first, kept, reply) = self.images.transmit(command);
                // `a=T` puts the image once it is whole: if it cannot, that
                // is the answer, as Ghostty gives it, so that the program
                // knows its image is not shown.
                let reply = match (first.action, kept) {
                    (b'T', Ok(Some(serial))) => match self.put(serial, &first) {
                        Ok(()) => reply,
                        Err(error) => graphics::reply(&first, self.images.id_of(serial), Some(Err(error))),
                    },
                    _ => reply,
                };
                if let Some(reply) = reply {
                    self.reply(&reply);
                }
            }
            b'p' => {
                let serial = self.images.named(&command);
                let result = serial.map_or_else(|| Err(("ENOENT", "no such image".into())), |serial| self.put(serial, &command));
                let id = serial.map_or(command.id, |serial| self.images.id_of(serial));
                if let Some(reply) = graphics::reply(&command, id, Some(result)) {
                    self.reply(&reply);
                }
            }
            b'd' => {
                let cursor = (self.row, self.col.min(self.cols() - 1));
                self.images.delete(&command, cursor, self.cells.len(), above);
            }
            // Animation is not done here: answered as kitty answers it for
            // images that cannot have frames, unless quiet.
            b'f' | b'c' => {
                let what = if command.action == b'f' { "Animation" } else { "Composition" };
                if let Some(reply) = graphics::reply(&command, command.id, Some(Err(("EINVAL", format!("{what} is not supported"))))) {
                    self.reply(&reply);
                }
            }
            b'a' if !self.images.images().iter().any(|image| image.id == command.id || image.number == command.number && command.number != 0) => {
                if let Some(reply) = graphics::reply(&command, command.id, Some(Err(("ENOENT", "no such image".into())))) {
                    self.reply(&reply);
                }
            }
            _ => {}
        }
    }

    /// DECSTR, as `tput init` sends it: the modes it names as at first, the
    /// cursor shown, replacing, wrapping, in origin mode no more, the keys
    /// and keypad plain; no margins, a plain pen, ASCII; the cursor saved
    /// home. The text and the cursor stay, as in xterm.
    fn soft_reset(&mut self) {
        let m = &mut self.modes;
        (m.cursor_visible, m.insert, m.origin, m.autowrap, m.app_cursor_keys, m.app_keypad) = (true, false, false, true, false, false);
        (self.top, self.bottom) = (0, self.cells.len() - 1);
        (self.pen, self.charsets, self.saved) = (Style::DEFAULT, Charsets::default(), None);
    }

    /// RIS: the screen as new, of its size: blank, the cursor home; the
    /// pen, modes, margins, tab stops and keyboard flags as at first; the
    /// main screen shown, and no images. What scrolled into the history
    /// stays, as do the title and what the program told of its Agent: a
    /// program's reset, as `reset` sends, is no reason to lose them.
    fn full_reset(&mut self) {
        let (cols, rows) = (self.cols(), self.cells.len());
        self.underneath = None;
        self.prompts.forget_from(self.history_total);
        self.cells = vec![Row::from(vec![Cell::BLANK; cols]); rows];
        (self.row, self.col, self.pen, self.last) = (0, 0, Style::DEFAULT, None);
        (self.top, self.bottom) = (0, rows - 1);
        (self.modes, self.saved, self.charsets) = (Modes::default(), None, Charsets::default());
        self.titles.clear();
        self.tabs = (0..cols).map(|col| col % 8 == 0).collect();
        self.keyboard.clear();
        self.images = self.images.after();
    }

    /// Puts image `serial` at the cursor, and moves the cursor past it as
    /// kitty does, unless `C=1`: to the image's last row, just right of it,
    /// wrapping at the edge, scrolling at the bottom as line feeds do, at
    /// most a screen and 10,000 rows.
    fn put(&mut self, serial: u64, command: &graphics::Command) -> Result<(), (&'static str, String)> {
        let col = self.col.min(self.cols() - 1);
        let (cols, rows) = self.images.place(serial, command, (self.row, col), self.cell_pixels)?;
        if command.stay || command.virtual_place {
            return Ok(());
        }
        let (mut x, mut y) = (col.saturating_add(cols as usize), self.row.saturating_add((rows as usize).saturating_sub(1)));
        if x >= self.cols() {
            (x, y) = (0, y.saturating_add(1));
        }
        if y > self.bottom {
            for _ in 0..(y - self.bottom).min(self.cells.len() + 10_000) {
                self.scroll_up(1);
            }
            y = self.bottom;
        }
        (self.row, self.col) = (y, x);
        Ok(())
    }

    /// OSC 8: the pen leads to a link, `params;URI`, from now on; to none if
    /// the URI is empty, or no URI: printable ASCII, at most `LINK_MAX`
    /// bytes. A link is its URI: the params, an id, are not kept.
    fn set_link(&mut self, text: &[u8]) {
        let uri = text.splitn(2, |&b| b == b';').nth(1).unwrap_or_default();
        let fits = !uri.is_empty() && uri.len() <= LINK_MAX && uri.iter().all(|b| (0x21..0x7f).contains(b));
        self.pen.link = match std::str::from_utf8(uri) {
            Ok(uri) if fits => self.intern_link(uri),
            _ => Link::NONE,
        };
    }

    fn intern_link(&mut self, uri: &str) -> Link {
        if let Some(&index) = self.links.index.get(uri) {
            return Link::of(index);
        }
        if self.links.uris.len() >= LINKS_MIN.max(2 * self.links.kept) {
            self.renumber_links();
        }
        // As many as a number holds; with more, a link is none.
        let index = self.links.uris.len();
        if index >= usize::from(u16::MAX) - 1 {
            return Link::NONE;
        }
        self.links.uris.push(uri.into());
        self.links.index.insert(uri.into(), index);
        Link::of(index)
    }

    /// Forgets the links no cell or pen holds any more, numbering the rest
    /// anew: on the screen, under the alternate screen, and in every pen.
    fn renumber_links(&mut self) {
        let old = std::mem::take(&mut self.links);
        let mut new = Links { renumbered: old.renumbered + 1, ..Links::default() };
        let mut map = vec![Link::NONE; old.uris.len()];
        let mut keep = |link: &mut Link| {
            if let Some(index) = link.index() {
                if map[index] == Link::NONE {
                    map[index] = Link::of(new.uris.len());
                    new.index.insert(old.uris[index].clone(), new.uris.len());
                    new.uris.push(old.uris[index].clone());
                }
                *link = map[index];
            }
        };
        for row in self.cells.iter_mut().chain(self.underneath.iter_mut().flat_map(|main| main.cells.iter_mut())) {
            row.iter_mut().for_each(|cell| keep(&mut cell.style.link));
        }
        keep(&mut self.pen.link);
        if let Some(saved) = &mut self.saved {
            keep(&mut saved.pen.link);
        }
        if let Some(saved) = self.underneath.as_deref_mut().and_then(|main| main.saved.as_mut()) {
            keep(&mut saved.pen.link);
        }
        new.kept = new.uris.len();
        self.links = new;
    }

    /// Forgets the clusters no cell shows any more, numbering the rest
    /// anew in every row: on the screen, under the alternate screen and in
    /// history.
    fn renumber(&mut self) {
        let old = std::mem::take(&mut self.clusters);
        let mut new = Clusters { renumbered: old.renumbered + 1, ..Clusters::default() };
        let mut map = vec![u32::MAX; old.texts.len()];
        let underneath = self.underneath.iter_mut().flat_map(|main| main.cells.iter_mut());
        for row in self.cells.iter_mut().chain(underneath) {
            row.renumber(|index| {
                let index = index as usize;
                if map[index] == u32::MAX {
                    map[index] = new.texts.len() as u32;
                    new.index.insert(old.texts[index].clone(), map[index]);
                    new.texts.push(old.texts[index].clone());
                }
                map[index]
            });
        }
        new.kept = new.texts.len();
        self.clusters = new;
    }

    /// What a cell shows; empty for the second half of a wide cluster.
    fn text<'a>(&'a self, cell: &'a Cell) -> &'a str {
        match cell.index() {
            Some(index) => self.clusters.texts.get(index as usize).map_or("", |text| text),
            None => cell.inline_text(),
        }
    }

    /// What a cell says to a reader: its text, but a blank where it shows a
    /// part of an image.
    fn said<'a>(&'a self, cell: &'a Cell) -> &'a str {
        match self.text(cell) {
            text if is_placeholder(text) => " ",
            text => text,
        }
    }

    /// Writes the cells of a row from its first column, as printing them
    /// one after the other leaves them, to the last cell that is not blank:
    /// returns how many columns that takes. A cell that would join the
    /// cluster before it is set apart by an escape sequence that does
    /// nothing.
    fn write_row(&self, out: &mut Vec<u8>, row: &[Cell], style: &mut Style) -> usize {
        // Printable ASCII in the pen set already, from the row's start, as
        // most rows a program prints are whole: their bytes alone, which
        // join nothing, in one go.
        let pen = *style;
        let plain = row.iter().position(|cell| cell.ascii_in(&pen).is_none()).unwrap_or(row.len());
        // The row ends after its last cell that is not blank: a blank is a
        // space in the default pen, so in a row all plain in it, its last
        // byte that is not a space.
        let end = match plain == row.len() && pen == Style::DEFAULT {
            true => row.iter().rposition(|cell| cell.ascii_byte() != b' ').map_or(0, |last| last + 1),
            false => row.iter().rposition(|cell| *cell != Cell::BLANK).map_or(0, |last| last + 1),
        };
        let plain = plain.min(end);
        out.extend(row[..plain].iter().map(Cell::ascii_byte));
        let mut before: Option<&str> = plain.checked_sub(1).and_then(|last| row[last].as_ascii()).map(|byte| {
            let at = usize::from(byte - b' ');
            &PRINTABLE_TEXT[at..at + 1]
        });
        for cell in &row[plain..end] {
            // Printable ASCII in the pen set already, after ASCII or nothing:
            // the byte alone, which joins nothing.
            if let Some(byte) = cell.as_ascii()
                && before.is_none_or(|before| before.len() == 1)
                && cell.style == *style
            {
                out.push(byte);
                let at = usize::from(byte - b' ');
                before = Some(&PRINTABLE_TEXT[at..at + 1]);
                continue;
            }
            let text = self.text(cell);
            if text.is_empty() {
                continue;
            }
            if let (Some(first), Some(before)) = (text.chars().next(), before)
                && unicode::joins(before, first)
            {
                out.extend_from_slice(b"\x1b\\");
            }
            write_cell(out, &self.links, text, cell, style);
            before = Some(text);
        }
        end
    }

    /// The bytes that draw a row from the default pen back to it, as the
    /// history keeps them; returns the columns they take.
    fn encode(&self, row: &[Cell], out: &mut Vec<u8>) -> u16 {
        let mut style = Style::DEFAULT;
        let cols = self.write_row(out, row, &mut style);
        write_pen(out, &self.links, &mut style, Style::DEFAULT);
        cols as u16
    }

    /// Brings the newest `count` rows of the history back to the top of
    /// the screen. One long line can span many thousands of rows, so move
    /// the rows already on screen only once.
    fn take_back(&mut self, which: Rows, count: usize) {
        if count == 0 {
            return;
        }
        let mut decoder = Screen::decoder(self.cols());
        let mut bytes = std::mem::take(&mut self.encoded);
        let cells = self.rows_of(which);
        cells.resize_with(cells.len() + count, Row::default);
        cells.rotate_right(count);
        for at in (0..count).rev() {
            let wrapped = self.history.pop(&mut bytes).expect("a row counted in the history");
            let mut row = decoder.decode(&bytes, &[]).to_vec();
            // A cluster too long for its cell, and a link, take their
            // numbers here once the row is in place, where renumbering finds
            // them.
            let (mut long, mut linked) = (Vec::new(), Vec::new());
            for (col, cell) in row.iter_mut().enumerate() {
                if let Some(uri) = decoder.link(cell) {
                    linked.push((col, uri.to_owned()));
                    cell.style.link = Link::NONE;
                }
                if cell.index().is_some() {
                    long.push((col, decoder.text(cell).to_owned(), cell.style, cell.width()));
                    *cell = Cell::BLANK;
                }
            }
            self.rows_of(which)[at] = row.into();
            for (col, text, style, width) in long {
                let cell = self.store(&text, style, width);
                self.rows_of(which)[at][col] = cell;
            }
            for (col, uri) in linked {
                let link = self.intern_link(&uri);
                self.rows_of(which)[at][col].style.link = link;
            }
            // Its bytes have no way to say it goes on in the next row.
            if let (true, Some(last)) = (wrapped, self.rows_of(which)[at].last_mut()) {
                *last = last.ending_wrapped();
            }
        }
        self.history_total -= count as u64;
        self.images_of(which).scrolls -= count as i64;
        self.encoded = bytes;
    }

    /// Lays the main screen's lines out anew at `cols` columns, from where
    /// each starts, the history's too: the rows of a line the screen shows
    /// come back from the history first. The cursor, and the one saved,
    /// keep their places in their lines; `which` holds the main screen.
    fn reflow(&mut self, which: Rows, cols: usize) {
        let old = self.cols();
        let mut places: Vec<reflow::Place> = Vec::new();
        if let Rows::Shown = which {
            places.push((self.row, self.col));
        }
        let saved = self.saved_of(which).map(|saved| (saved.row, saved.col));
        places.extend(saved);
        // Images keep the cells their top left corners are in, on the screen
        // and in the history: those of rows taken back onto the screen go
        // with them.
        let len = self.rows_of(which).len();
        let (on_screen, in_history): (Vec<_>, Vec<_>) = self.images_of(which).anchors(len).into_iter().partition(|&(_, (row, _))| row >= 0);
        let first_anchor = places.len();
        let mut screen_anchors: Vec<usize> = on_screen.iter().map(|&(i, _)| i).collect();
        places.extend(on_screen.iter().map(|&(_, (row, col))| (row as usize, col)));
        // In the history, by its row: the oldest kept is 0.
        let kept = self.history.len() as i64;
        let mut history_anchors: Vec<(usize, usize, usize)> = in_history.iter().filter(|&&(_, (row, _))| row >= -kept).map(|&(i, (row, col))| (i, (kept + row) as usize, col)).collect();
        let count = self.history.rows.iter().rev().take_while(|row| row.wrapped).count();
        self.take_back(which, count);
        places.iter_mut().for_each(|place| place.0 += count);
        let first = self.history.len();
        history_anchors.retain(|&(i, row, col)| {
            if row >= first {
                screen_anchors.push(i);
                places.push((row - first, col));
            }
            row < first
        });
        let rows = reflow::reflow(self.rows_of(which), cols, &mut places);
        *self.rows_of(which) = rows;
        let mut moved: Vec<(usize, (i64, usize))> = screen_anchors.iter().zip(&places[first_anchor..]).map(|(&i, &(row, col))| (i, (row as i64, col))).collect();
        let mut places = places.into_iter();
        if let Rows::Shown = which {
            (self.row, self.col) = places.next().expect("the cursor's place");
        }
        if let (Some(place), Some(saved)) = (places.next().filter(|_| saved.is_some()), self.saved_of(which)) {
            (saved.row, saved.col) = place;
        }
        self.rewrap_history(old, cols, &mut history_anchors);
        let kept = self.history.len() as i64;
        moved.extend(history_anchors.iter().map(|&(i, row, col)| (i, (row as i64 - kept, col))));
        self.images_of(which).anchored(&moved);
    }

    /// The cursor `which` rows' screen saved.
    fn saved_of(&mut self, which: Rows) -> Option<&mut Saved> {
        match which {
            Rows::Shown => self.saved.as_mut(),
            Rows::Main => self.underneath.as_deref_mut().and_then(|main| main.saved.as_mut()),
        }
    }

    /// Wraps anew at `cols` columns the lines of the history that need it,
    /// those autowrap continued and rows wider, by printing each line's
    /// rows on a screen that wide, as a snapshot would print them; its rows
    /// are `old` columns wide. None of its rows goes on in the screen's.
    /// Lays the history's lines out anew at `cols` columns from `old`, and
    /// with them `anchors`, places in it by row and column, a row and a
    /// column each within its line; those of rows the history no longer
    /// keeps go.
    fn rewrap_history(&mut self, old: usize, cols: usize, anchors: &mut Vec<(usize, usize, usize)>) {
        if self.history.rows.iter().all(|kept| !kept.wrapped && usize::from(kept.cols) <= cols) {
            return;
        }
        let mut mapped: Vec<(usize, usize, usize)> = Vec::with_capacity(anchors.len());
        let forgotten = self.history_total - self.history.len() as u64;
        let mut reader = Screen::decoder(old);
        let mut printer = Screen::new(cols as u16, 1);
        printer.set_history_lines(usize::MAX);
        printer.set_history_bytes(usize::MAX);
        let mut rewrapped = History::default();
        let mut first = 0;
        while first < self.history.len() {
            let mut last = first;
            while self.history.rows[last].wrapped && last + 1 < self.history.len() {
                last += 1;
            }
            let kept = self.history.rows[first];
            let start = rewrapped.len();
            if first == last && usize::from(kept.cols) <= cols {
                let (a, b) = self.history.row(first);
                rewrapped.push(a, b, kept.cols, false);
                mapped.extend(anchors.iter().filter(|&&(_, row, _)| row == first).map(|&(i, _, col)| (i, start, col.min(cols - 1))));
            } else {
                for row in first..=last {
                    let (mut a, mut b) = self.history.row(row);
                    // A blank that ends a row before a wide cluster is the
                    // spacer that cluster left: no part of the text.
                    if row < last && b.last().or(a.last()) == Some(&b' ') {
                        let (c, d) = self.history.row(row + 1);
                        let next = reader.decode(c, d).first().copied();
                        if Cell::BLANK.ending_wrapped().spacer_before(next.as_ref()) {
                            match b.split_last() {
                                Some((_, rest)) => b = rest,
                                None => a = a.split_last().map_or(a, |(_, rest)| rest),
                            }
                        }
                    }
                    printer.feed(a);
                    printer.feed(b);
                    // Each next row is reached by wrapping, its first cluster
                    // joining nothing before it.
                    if row < last {
                        printer.feed(b"\x1b\\");
                    }
                }
                // A row scrolled in by wrapping took the pen of the cluster
                // that wrapped, which the rest of it never had.
                if printer.grid.col < cols {
                    printer.feed(b"\x1b[0m\x1b[K");
                }
                printer.feed(b"\r\n");
                let printed = &mut printer.grid.history;
                for row in 0..printed.len() {
                    let (a, b) = printed.row(row);
                    rewrapped.push(a, b, printed.rows[row].cols, printed.rows[row].wrapped);
                }
                // A place's cell is as many cells into the line as before,
                // the line now as wide as `cols`.
                let rows = printed.len().max(1);
                for &(i, row, col) in anchors.iter().filter(|&&(_, row, _)| (first..=last).contains(&row)) {
                    let into = (row - first) * old + col;
                    mapped.push((i, start + (into / cols).min(rows - 1), into % cols));
                }
                printed.clear();
            }
            first = last + 1;
        }
        self.history = rewrapped;
        let laid = self.history.len();
        self.history.keep(self.history_lines, self.history_bytes);
        let gone = laid - self.history.len();
        *anchors = mapped.into_iter().filter_map(|(i, row, col)| Some((i, row.checked_sub(gone)?, col))).collect();
        self.history_total = forgotten + self.history.len() as u64;
    }

    /// The images of the screen `which` rows are.
    fn images_of(&mut self, which: Rows) -> &mut graphics::Images {
        match (which, self.underneath.as_deref_mut()) {
            (Rows::Main, Some(main)) => &mut main.images,
            _ => &mut self.images,
        }
    }

    fn rows_of(&mut self, which: Rows) -> &mut Vec<Row> {
        match (which, self.underneath.as_deref_mut()) {
            (Rows::Main, Some(main)) => &mut main.cells,
            _ => &mut self.cells,
        }
    }

    /// Gives `which` rows a new height around the cursor's `row`, and
    /// returns where that row is then: blank rows below it go first, then
    /// rows above it, into the history if `history`, then rows below it,
    /// so that its own stays; from the history a taller screen takes rows
    /// back, else it adds blank rows.
    fn fit(&mut self, which: Rows, history: bool, mut row: usize, cols: usize, rows: usize) -> usize {
        let cells = self.rows_of(which);
        while cells.len() > rows && row + 1 < cells.len() && cells.last().is_some_and(|r| r.iter().all(|c| *c == Cell::BLANK)) {
            cells.pop();
        }
        let count = cells.len().saturating_sub(rows).min(row);
        if count > 0 {
            let mut above = std::mem::take(cells);
            *cells = above.split_off(count);
            if history {
                for gone in above {
                    self.enter_history(&gone);
                }
            }
            // The rows below move up, and the places on them.
            self.images_of(which).scrolls += count as i64;
            row -= count;
        }
        self.rows_of(which).truncate(rows);
        self.images_of(which).cut_below(rows);
        // The last row goes on in none.
        if let Some(last) = self.rows_of(which).last_mut().and_then(|row| row.last_mut()) {
            *last = last.unwrapped();
        }
        if history {
            let count = (rows - self.rows_of(which).len()).min(self.history.len());
            self.take_back(which, count);
            row += count;
        }
        self.rows_of(which).resize_with(rows, || vec![Cell::BLANK; cols].into());
        row
    }

    /// What erasing leaves: a blank in the pen's background color, and no
    /// other part of its style.
    fn blank(&self) -> Cell {
        Cell::new(' ', Style { bg: self.pen.bg, ..Style::DEFAULT })
    }

    /// Blanks columns `from..to` of a row, and drops any pending wrap.
    fn erase(&mut self, row: usize, from: usize, to: usize) {
        let blank = self.blank();
        let cols = self.cols();
        let (from, to) = (from.min(cols), to.min(cols));
        let line = &mut self.cells[row][..];
        line[from..to].fill(blank);
        mend(line, from, blank);
        mend(line, to, blank);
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
            0..=2 => {
                let lines = match how {
                    0 => self.row + 1..rows,
                    1 => 0..self.row,
                    _ => 0..rows,
                };
                for row in lines {
                    self.erase(row, 0, cols);
                }
                match how {
                    // Clearing the screen clears its images, so that `clear`
                    // does; the history's stay, as kitty keeps them.
                    2 => {
                        if self.underneath.is_none() {
                            self.prompts.forget_from(self.history_total);
                        }
                        self.images.clear_shown(rows);
                        self.wiped |= self.modes.synchronized;
                    }
                    _ => self.erase_line(how),
                }
            }
            // The history, and the places in it, of the main screen's
            // images, whichever is shown.
            3 => {
                self.prompts.forget_from(0);
                self.history.clear();
                self.history_epoch += 1;
                self.images_of(Rows::Main).prune(0);
            }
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
            1 => self.modes.app_cursor_keys = on,
            5 => self.modes.reverse_video = on,
            12 => self.modes.cursor_blink = Some(on),
            25 => self.modes.cursor_visible = on,
            9 | 1000 | 1002 | 1003 => {
                let tracking = match mode {
                    9 => MouseTracking::Press,
                    1000 => MouseTracking::PressRelease,
                    1002 => MouseTracking::Drag,
                    _ => MouseTracking::Motion,
                };
                if on {
                    self.modes.mouse = tracking;
                } else if self.modes.mouse == tracking {
                    self.modes.mouse = MouseTracking::None;
                }
            }
            1005 | 1006 | 1015 | 1016 => {
                let format = match mode {
                    1005 => MouseFormat::Utf8,
                    1006 => MouseFormat::Sgr,
                    1015 => MouseFormat::Urxvt,
                    _ => MouseFormat::SgrPixels,
                };
                if on {
                    self.modes.mouse_format = format;
                } else if self.modes.mouse_format == format {
                    self.modes.mouse_format = MouseFormat::Default;
                }
            }
            1004 => self.modes.focus_events = on,
            1007 => self.modes.alternate_scroll = on,
            2004 => self.modes.bracketed_paste = on,
            2026 => {
                if !on && std::mem::take(&mut self.wiped) {
                    self.anew += 1;
                }
                self.modes.synchronized = on;
            }
            47 | 1047 | 1049 => match on {
                true => self.enter_alternate(mode == 1049),
                false => self.leave_alternate(mode == 1049),
            },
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

    /// DECRQM's answer for a private mode: 1 set, 2 reset, 0 unknown.
    fn private_mode_state(&self, mode: u16) -> u8 {
        let m = &self.modes;
        let set = match mode {
            1 => m.app_cursor_keys,
            5 => m.reverse_video,
            6 => m.origin,
            7 => m.autowrap,
            9 => m.mouse == MouseTracking::Press,
            12 => m.cursor_blink == Some(true),
            25 => m.cursor_visible,
            1000 => m.mouse == MouseTracking::PressRelease,
            1002 => m.mouse == MouseTracking::Drag,
            1003 => m.mouse == MouseTracking::Motion,
            1004 => m.focus_events,
            1005 => m.mouse_format == MouseFormat::Utf8,
            1006 => m.mouse_format == MouseFormat::Sgr,
            1007 => m.alternate_scroll,
            1015 => m.mouse_format == MouseFormat::Urxvt,
            1016 => m.mouse_format == MouseFormat::SgrPixels,
            2004 => m.bracketed_paste,
            2026 => m.synchronized,
            47 | 1047 | 1049 => self.underneath.is_some(),
            // Text is always split into grapheme clusters.
            2027 => return 3,
            _ => return 0,
        };
        2 - u8::from(set)
    }

    /// Shows a blank alternate screen; 1049 first saves the cursor, on the
    /// main screen.
    fn enter_alternate(&mut self, save_cursor: bool) {
        if self.underneath.is_some() {
            return;
        }
        if save_cursor {
            self.save_cursor();
        }
        let blank = vec![Row::from(vec![Cell::BLANK; self.cols()]); self.cells.len()];
        // The alternate screen's images begin with none, as its rows do.
        let images = self.images.after();
        self.underneath = Some(Box::new(Underneath {
            cells: std::mem::replace(&mut self.cells, blank),
            saved: self.saved.take(),
            keyboard: std::mem::take(&mut self.keyboard),
            images: std::mem::replace(&mut self.images, images),
        }));
    }

    /// Shows the main screen again, the alternate one forgotten; 1049 then
    /// restores the cursor the main screen saved.
    fn leave_alternate(&mut self, restore_cursor: bool) {
        let Some(main) = self.underneath.take() else { return };
        let mut main = *main;
        main.images.count_on(&self.images);
        (self.cells, self.saved, self.keyboard, self.images) = (main.cells, main.saved, main.keyboard, main.images);
        self.col = self.col.min(self.cols());
        if restore_cursor {
            self.restore_cursor();
        }
    }

    fn save_cursor(&mut self) {
        let (row, col, pen, origin) = (self.row, self.col, self.pen, self.modes.origin);
        self.saved = Some(Saved { row, col, pen, origin, charsets: self.charsets });
    }

    /// Restores what DECSC saved, or goes home with the default pen.
    fn restore_cursor(&mut self) {
        let saved = self.saved.unwrap_or(Saved { row: 0, col: 0, pen: Style::DEFAULT, origin: false, charsets: Charsets::default() });
        self.row = saved.row.min(self.cells.len() - 1);
        self.col = saved.col.min(self.cols());
        self.pen = saved.pen;
        self.modes.origin = saved.origin;
        self.charsets = saved.charsets;
    }

    fn go_to_row(&mut self, row: usize) {
        self.go_to(row, self.col.min(self.cols() - 1));
    }

    fn go_to_col(&mut self, col: usize) {
        self.go_to(self.row, col);
    }

    /// Down one row, scrolling the region when at its bottom; any pending
    /// wrap is dropped.
    /// Autowrap: the text goes on at the start of the next row. On the main
    /// screen the row it leaves is marked as going on there, so that a
    /// resize can wrap the line anew.
    fn wrap(&mut self) {
        let moves = self.row == self.bottom || self.row + 1 < self.cells.len();
        if moves && self.underneath.is_none() {
            let last = self.cols() - 1;
            let cell = &mut self.cells[self.row][last];
            *cell = cell.ending_wrapped();
        }
        self.line_feed();
        self.col = 0;
    }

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
        let (blank, cols) = (self.blank(), self.cols());
        let n = n.min(bottom - top + 1);
        // The whole screen scrolls: every place with it, untouched, by its
        // count; a region moves the places in it, and those it moves out go.
        match top == 0 && bottom == self.cells.len() - 1 {
            true => self.images.scrolls += n as i64,
            false => self.images.moved((top, bottom), -(n as i64), top == 0 && self.underneath.is_none()),
        }
        for _ in 0..n {
            let mut row = self.cells.remove(top);
            if top == 0 {
                self.scrolled += 1;
                if self.underneath.is_none() {
                    self.enter_history(&row);
                }
            }
            // Reuse the row at the bottom, blank in the current background.
            row.reset(cols, blank);
            self.cells.insert(bottom, row);
        }
        // Above the region, a row went on in one now gone.
        self.unwrap_row(top.wrapping_sub(1));
    }

    /// Moves rows `from..=bottom` of the region down by `n`, bringing in
    /// blank rows at `from`; rows pushed past the bottom are lost.
    fn scroll_down_from(&mut self, from: usize, n: usize) {
        let blank = Row::from(vec![self.blank(); self.cols()]);
        let n = n.min(self.bottom - from + 1);
        self.images.moved((from, self.bottom), n as i64, false);
        for _ in 0..n {
            self.cells.remove(self.bottom);
            self.cells.insert(from, blank.clone());
        }
        // The row before `from` went on in a row now below, and the row at
        // the bottom in a row now gone.
        self.unwrap_row(from.wrapping_sub(1));
        self.unwrap_row(self.bottom);
    }

    /// Row `row`, if there is one, no longer goes on in the next: the row
    /// it went on in moved away.
    fn unwrap_row(&mut self, row: usize) {
        if let Some(last) = self.cells.get_mut(row).and_then(|row| row.last_mut()) {
            *last = last.unwrapped();
        }
    }

    fn scroll_down(&mut self, n: usize) {
        self.scroll_down_from(self.top, n);
    }

    /// Removes `n` rows at `from`, pulling the rest of the region up.
    fn delete_rows(&mut self, from: usize, n: usize) {
        let blank = Row::from(vec![self.blank(); self.cols()]);
        let n = n.min(self.bottom - from + 1);
        self.images.moved((from, self.bottom), -(n as i64), false);
        for _ in 0..n {
            self.cells.remove(from);
            self.cells.insert(self.bottom, blank.clone());
        }
        // The row before `from` went on in a row now gone, and the row the
        // blanks follow in the row below the region.
        self.unwrap_row(from.wrapping_sub(1));
        self.unwrap_row(self.bottom.wrapping_sub(n));
    }

    fn in_region(&self) -> bool {
        (self.top..=self.bottom).contains(&self.row)
    }
}

impl Grid {
    fn drop_unfinished_records(&mut self) {
        let before = self.records.len();
        self.records.retain(|r| matches!(r.status, Status::Done | Status::Error));
        if self.records.len() != before {
            self.records_version += 1;
        }
    }
}

/// A kitty notification arriving in chunks (OSC 99 with `d=0`).
#[derive(Debug)]
struct Notifying {
    id: Vec<u8>,
    title: Vec<u8>,
    body: Vec<u8>,
}

/// The bytes before the first `byte` and those after it.
fn split_at_first(bytes: &[u8], byte: u8) -> Option<(&[u8], &[u8])> {
    let at = bytes.iter().position(|&b| b == byte)?;
    Some((&bytes[..at], &bytes[at + 1..]))
}

/// Whether the text of an OSC 9 is one of ConEmu's commands rather than a
/// notification, as Ghostty tells them apart: sleep, emulation, comment,
/// prompt, message box, tab title, progress, wait, macro, run, variable and
/// working directory.
fn conemu(text: &[u8]) -> bool {
    matches!(
        text,
        [b'1', b'0']
            | [b'1', b'0', b';', b'0'..=b'3', ..]
            | [b'1', b'1', b';', ..]
            | [b'1', b'2', ..]
            | [b'4', b';', b'0'..=b'4', ..]
            | [b'5', ..]
            | [b'1' | b'2' | b'3' | b'6' | b'7' | b'8' | b'9', b';', ..]
    )
}

impl Grid {
    /// A notification with this title and body, either perhaps empty: its
    /// text is both, when both are there.
    fn notify_parts(&mut self, title: &[u8], body: &[u8]) {
        let text = match (title.is_empty(), body.is_empty()) {
            (false, false) => [title, b": ", body].concat(),
            (true, _) => body.to_vec(),
            (false, true) => title.to_vec(),
        };
        self.notify(&text);
    }

    fn notify(&mut self, text: &[u8]) {
        if let Some(text) = status::checked(text.to_vec()) {
            self.events.push(Event::Notification(text));
        }
    }

    /// kitty's notifications: shown once done, from the chunks of title and
    /// body sent with the same identifier; every other kind of payload is
    /// no notification, and asks for nothing Moonship does.
    fn kitty_notification(&mut self, text: &[u8]) {
        let Some((metadata, payload)) = split_at_first(text, b';') else { return };
        let (mut id, mut done, mut body, mut base64) = (&b""[..], true, false, false);
        for pair in metadata.split(|&b| b == b':') {
            match split_at_first(pair, b'=') {
                Some((b"i", value)) => id = value,
                Some((b"d", value)) => done = value != b"0",
                Some((b"e", value)) => base64 = value == b"1",
                Some((b"p", b"title")) => body = false,
                Some((b"p", b"body")) => body = true,
                Some((b"p", _)) => return,
                _ => {}
            }
        }
        let Some(payload) = (if base64 { status::decode(payload) } else { Some(payload.to_vec()) }) else { return };
        let mut notifying = match self.notifying.take() {
            Some(n) if n.id == id => n,
            _ => Notifying { id: id.to_vec(), title: Vec::new(), body: Vec::new() },
        };
        let part = if body { &mut notifying.body } else { &mut notifying.title };
        part.extend_from_slice(&payload);
        // A notification too long to show is none.
        if notifying.title.len() + notifying.body.len() > status::MSG_MAX {
            return;
        }
        if !done {
            self.notifying = Some(notifying);
        } else if !(notifying.title.is_empty() && notifying.body.is_empty()) {
            self.notify_parts(&notifying.title, &notifying.body);
        }
    }
}

impl Actions for Grid {
    fn osc(&mut self, data: &[u8], bell: bool) {
        self.last = None;
        let Some(split) = data.iter().position(|&b| b == b';') else { return };
        let (command, text) = (&data[..split], &data[split + 1..]);
        match command {
            b"7577" if text != b"?" && text.len() <= RESUME_MAX => self.events.push(Event::Resume(text.to_vec())),
            b"7501" if text == b"?" => {
                self.reply(if bell { b"\x1b]7501;?\x07" } else { b"\x1b]7501;?\x1b\\" });
            }
            // The foreground, background and cursor colors, as the window
            // told them, in xterm's form and ended as asked; none before.
            b"10" | b"11" | b"12" if text == b"?" => {
                if let Some(colors) = self.colors {
                    let [r, g, b] = match command {
                        b"10" => colors.foreground,
                        b"11" => colors.background,
                        _ => colors.cursor,
                    };
                    let end: &str = if bell { "\x07" } else { "\x1b\\" };
                    let answer = format!("\x1b]{};rgb:{r:02x}{r:02x}/{g:02x}{g:02x}/{b:02x}{b:02x}{end}", String::from_utf8_lossy(command));
                    self.reply(answer.as_bytes());
                }
            }
            b"7501" => {
                let len = 2 + data.len() + if bell { 1 } else { 2 };
                match status::parse(text, len) {
                    Some(status::Report::Set(record)) => {
                        let works = |r: &Record| r.id.is_empty() && r.status == Status::Working && !r.starts;
                        self.worked += u32::from(works(&record) && !self.records.iter().any(works));
                        self.records.retain(|r| r.id != record.id);
                        if self.records.len() == RECORDS_MAX {
                            self.records.remove(0);
                        }
                        self.records.push(record);
                        self.records_version += 1;
                    }
                    Some(status::Report::Clear(id)) => {
                        let beneath = format!("{id}/");
                        self.records.retain(|r| !id.is_empty() && r.id != id && !r.id.starts_with(&beneath));
                        self.records_version += 1;
                        self.cleared += u64::from(id.is_empty());
                    }
                    None => {}
                }
            }
            // A shell's prompt begins: the program before it is gone.
            b"133" if text.first() == Some(&b'A') && matches!(text.get(1), None | Some(b';')) => {
                if self.underneath.is_none() {
                    self.prompts
                        .record(self.history_total.saturating_add(self.row as u64));
                }
                self.drop_unfinished_records();
            }
            b"8" => self.set_link(text),
            b"52" => {
                if let Some((_, data)) = split_at_first(text, b';')
                    && let Some(text) = base64(data).and_then(|bytes| String::from_utf8(bytes).ok())
                    && !text.is_empty()
                {
                    self.events.push(Event::Clipboard(text));
                }
            }
            b"9" if !conemu(text) => self.notify(text),
            b"777" => {
                if let Some((b"notify", rest)) = split_at_first(text, b';')
                    && let Some((title, body)) = split_at_first(rest, b';')
                {
                    self.notify_parts(title, body);
                }
            }
            b"99" => self.kitty_notification(text),
            _ => {}
        }
        if let b"0" | b"2" = command {
            self.title.clear();
            for c in String::from_utf8_lossy(text).chars().filter(|c| !c.is_control()) {
                if self.title.len() + c.len_utf8() > TITLE_MAX {
                    break;
                }
                self.title.push(c);
            }
            self.title_version += 1;
            self.events.push(Event::Title(self.title.clone()));
        }
    }

    fn dcs(&mut self, _header: &Csi, _action: u8, _data: &[u8]) {
        self.last = None;
    }

    fn apc(&mut self, data: &[u8]) {
        self.last = None;
        if let Some(command) = data.strip_prefix(b"G") {
            return self.graphics(command);
        }
        // The size of cells a snapshot carries: none if it says none.
        if let Some(size) = data.strip_prefix(CELL_PIXELS.as_bytes()) {
            let number = |digits: &[u8]| std::str::from_utf8(digits).ok()?.parse::<u16>().ok().filter(|&n| n > 0);
            self.cell_pixels = size.iter().position(|&b| b == b'x').and_then(|x| Some((number(&size[..x])?, number(&size[x + 1..])?)));
            return;
        }
        // The colors a snapshot carries: none if it says none.
        if let Some(colors) = data.strip_prefix(COLORS.as_bytes()) {
            let rgb = |hex: &[u8]| -> Option<[u8; 3]> {
                let hex = std::str::from_utf8(hex).ok().filter(|hex| hex.len() == 6)?;
                let byte = |i: usize| u8::from_str_radix(hex.get(i..i + 2)?, 16).ok();
                Some([byte(0)?, byte(2)?, byte(4)?])
            };
            let mut parts = colors.split(|&b| b == b',').map(rgb);
            self.colors = match (parts.next(), parts.next(), parts.next(), parts.next()) {
                (Some(Some(foreground)), Some(Some(background)), Some(Some(cursor)), None) => Some(Colors { foreground, background, cursor }),
                _ => None,
            };
            return;
        }
        // And the images, in records of its own.
        self.images.record(data);
    }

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
            (None, b'=') => self.modes.app_keypad = true,
            (None, b'>') => self.modes.app_keypad = false,
            (None, b'7') => self.save_cursor(),
            (None, b'8') => self.restore_cursor(),
            (None, b'c') => self.full_reset(),
            // G0 and G1 designated: DEC's special graphics, or ASCII for
            // any other set.
            (Some(set @ (b'(' | b')')), final_byte) => self.charsets.graphics[usize::from(set == b')')] = final_byte == b'0',
            _ => {}
        }
    }

    fn print(&mut self, c: char) {
        let c = if self.charsets.graphics() { dec_graphic(c) } else { c };
        let cols = self.cols();
        let width = unicode::width(c);
        // The cluster `c` may join: the one just printed or, for a code
        // point that takes no column, the one left of the cursor.
        let continuing = self.last.is_some();
        if let Some(col) = self.last.or_else(|| if width == 0 { self.left_of_cursor() } else { None }) {
            let text = self.text(&self.cells[self.row][col]);
            if unicode::joins(text, c) {
                let mut joined = String::with_capacity(text.len() + c.len_utf8());
                joined.push_str(text);
                joined.push(c);
                self.join(col, &joined, continuing);
                return;
            }
        }
        // A code point that joins nothing and takes no column changes
        // nothing.
        if width == 0 {
            return;
        }
        if self.col == cols {
            match self.modes.autowrap {
                true => self.wrap(),
                false => self.col = cols - 1,
            }
        }
        if width > cols - self.col {
            // A wide character with one column left: the column is left
            // blank and the character goes whole to the next row; without
            // autowrap, or on a screen one column wide, nowhere.
            if !self.modes.autowrap || cols < width {
                self.last = None;
                return;
            }
            let line = &mut self.cells[self.row][..];
            line[self.col] = Cell::BLANK;
            mend(line, self.col, Cell::BLANK);
            self.wrap();
        }
        let col = self.col;
        self.place_cluster(col, Cell::with_width(c, self.pen, width), width, true);
        self.last = Some(col);
        self.col = self.after(col, width);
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
            // Shift out to G1, and back in to G0.
            0x0e => self.charsets.shifted = true,
            0x0f => self.charsets.shifted = false,
            _ => {}
        }
    }

    fn csi(&mut self, seq: &Csi, action: u8) {
        // The count or position most sequences take: 1 when left out.
        let n = usize::from(seq.param(0, 1));
        let last = self.last.take();
        match (seq.private, seq.intermediate, action) {
            (None, None, b'b') => {
                if let Some(col) = last {
                    let text = self.text(&self.cells[self.row][col]).to_owned();
                    for _ in 0..n.min(usize::from(u16::MAX)) {
                        for c in text.chars() {
                            self.print(c);
                        }
                    }
                }
            }
            (None, None, b'c') if seq.get(0) == 0 => self.reply(b"\x1b[?62;22c"),
            // XTWINOPS reports: the text area in pixels, a cell in pixels,
            // the text area in characters. Pixels only once a window has
            // told them.
            (None, None, b't') => {
                let (cols, rows) = (self.cols(), self.cells.len());
                match (seq.get(0), self.cell_pixels) {
                    (14, Some((w, h))) => self.reply(format!("\x1b[4;{};{}t", rows * usize::from(h), cols * usize::from(w)).as_bytes()),
                    (16, Some((w, h))) => self.reply(format!("\x1b[6;{h};{w}t").as_bytes()),
                    (18, _) => self.reply(format!("\x1b[8;{rows};{cols}t").as_bytes()),
                    // The title saved and put back, the window's: 0 is the
                    // icon's and the window's, 2 the window's alone.
                    (22, _) if matches!(seq.get(1), 0 | 2) => {
                        if self.titles.len() == TITLES_MAX {
                            self.titles.remove(0);
                        }
                        self.titles.push(self.title.clone());
                    }
                    (23, _) if matches!(seq.get(1), 0 | 2) => {
                        if let Some(title) = self.titles.pop() {
                            self.title = title;
                            self.title_version += 1;
                        }
                    }
                    _ => {}
                }
            }
            (Some(b'>'), None, b'c') if seq.get(0) == 0 => self.reply(b"\x1b[>1;1;0c"),
            (None, Some(b'!'), b'p') => self.soft_reset(),
            (None, None, b'n') => match seq.get(0) {
                5 => self.reply(b"\x1b[0n"),
                6 => {
                    let first = if self.modes.origin { self.top } else { 0 };
                    let position = format!("\x1b[{};{}R", self.row - first + 1, self.col.min(self.cols() - 1) + 1);
                    self.reply(position.as_bytes());
                }
                _ => {}
            },
            (Some(b'>'), None, b'q') if seq.get(0) == 0 => {
                let number = VERSION.get().copied().unwrap_or_default();
                self.reply(format!("\x1bP>|ghostty (Moonship {number})\x1b\\").as_bytes());
            }
            (None, None, b'I') => self.tab_forward(n),
            (None, None, b'Z') => self.tab_back(n),
            (None, None, b'g') => match seq.get(0) {
                0 => {
                    let col = self.col.min(self.cols() - 1);
                    self.tabs[col] = false;
                }
                3 => self.tabs.fill(false),
                _ => {}
            },
            (None, None, b'@') => {
                let (col, blank, cols) = (self.col.min(self.cols() - 1), self.blank(), self.cols());
                let line = &mut self.cells[self.row][..];
                let (n, wrapped) = (n.min(cols - col), line[cols - 1].wrapped());
                line[col..].rotate_right(n);
                line[col..col + n].fill(blank);
                for at in [col, col + n, cols] {
                    mend(line, at, blank);
                }
                keep_wrap(line, wrapped);
                self.col = col;
            }
            (None, None, b'P') => {
                let (col, blank, cols) = (self.col.min(self.cols() - 1), self.blank(), self.cols());
                let line = &mut self.cells[self.row][..];
                let (n, wrapped) = (n.min(cols - col), line[cols - 1].wrapped());
                line[col..].rotate_left(n);
                line[cols - n..].fill(blank);
                for at in [col, cols - n] {
                    mend(line, at, blank);
                }
                keep_wrap(line, wrapped);
                self.col = col;
            }
            (None, None, b'H' | b'f') => self.place(usize::from(seq.param(0, 1)) - 1, usize::from(seq.param(1, 1)) - 1),
            (None, None, b'A') => self.go_to_row(self.up(n)),
            (None, None, b'B' | b'e') => self.go_to_row(self.down(n)),
            (None, None, b'C' | b'a') => self.go_to_col(self.col.min(self.cols() - 1) + n),
            (None, None, b'D') => self.go_to_col(self.col.min(self.cols() - 1).saturating_sub(n)),
            (None, None, b'E') => self.go_to(self.down(n), 0),
            (None, None, b'F') => self.go_to(self.up(n), 0),
            (None, None, b'G' | b'`') => self.go_to_col(n - 1),
            (None, None, b'd') => self.place(n - 1, self.col.min(self.cols() - 1)),
            (None, None, b'h' | b'l') => {
                for i in 0..seq.len() {
                    match seq.get(i) {
                        4 => self.modes.insert = action == b'h',
                        20 => self.modes.newline = action == b'h',
                        _ => {}
                    }
                }
            }
            (None, Some(b' '), b'q') => {
                let shape = match seq.get(0) {
                    1 | 2 => Some(CursorShape::Block),
                    3 | 4 => Some(CursorShape::Underline),
                    5 | 6 => Some(CursorShape::Bar),
                    _ => None,
                };
                self.modes.cursor_shape = shape;
                self.modes.cursor_blink = shape.map(|_| seq.get(0) % 2 == 1);
            }
            (Some(b'?'), Some(b'$'), b'p') => {
                let state = self.private_mode_state(seq.get(0));
                self.reply(format!("\x1b[?{};{state}$y", seq.get(0)).as_bytes());
            }
            (None, Some(b'$'), b'p') => {
                let state = match seq.get(0) {
                    4 => 2 - u8::from(self.modes.insert),
                    20 => 2 - u8::from(self.modes.newline),
                    _ => 0,
                };
                self.reply(format!("\x1b[{};{state}$y", seq.get(0)).as_bytes());
            }
            (Some(b'>'), None, b'u') => {
                if self.keyboard.len() == KEYBOARD_STACK {
                    self.keyboard.remove(0);
                }
                self.keyboard.push(seq.get(0) as u8);
            }
            (Some(b'<'), None, b'u') => {
                let keep = self.keyboard.len().saturating_sub(n);
                self.keyboard.truncate(keep);
            }
            (Some(b'='), None, b'u') => {
                let (flags, current) = (seq.get(0) as u8, self.keyboard.last().copied().unwrap_or(0));
                let new = match seq.param(1, 1) {
                    1 => flags,
                    2 => current | flags,
                    3 => current & !flags,
                    _ => current,
                };
                match self.keyboard.last_mut() {
                    Some(top) => *top = new,
                    None => self.keyboard.push(new),
                }
            }
            (Some(b'?'), None, b'u') => {
                let flags = self.keyboard.last().copied().unwrap_or(0);
                self.reply(format!("\x1b[?{flags}u").as_bytes());
            }
            (None, None, b's') => self.save_cursor(),
            (None, None, b'u') => self.restore_cursor(),
            (Some(b'?'), None, b'h' | b'l') => {
                for i in 0..seq.len() {
                    self.set_private_mode(seq.get(i), action == b'h');
                }
            }
            (None, None, b'J') => self.erase_display(seq.get(0)),
            (None, None, b'K') => self.erase_line(seq.get(0)),
            (None, None, b'X') => {
                let col = self.col.min(self.cols() - 1);
                self.erase(self.row, col, col + n);
            }
            (None, None, b'm') => self.pen.sgr(seq),
            // XTMODKEYS for modifyOtherKeys, as vim sets it and sets it
            // back; and XTQMODKEYS, which asks it.
            (Some(b'>'), None, b'm') if seq.get(0) == 4 => self.modes.modify_other_keys = seq.get(1).min(2) as u8,
            (Some(b'?'), None, b'm') if seq.get(0) == 4 => {
                let answer = format!("\x1b[>4;{}m", self.modes.modify_other_keys);
                self.reply(answer.as_bytes());
            }
            (None, None, b'r') => {
                let rows = self.cells.len();
                let top = usize::from(seq.param(0, 1)) - 1;
                let bottom = usize::from(seq.param(1, rows as u16)).min(rows) - 1;
                if top < bottom {
                    (self.top, self.bottom) = (top, bottom);
                    self.place(0, 0);
                }
            }
            (None, None, b'S') => self.scroll_up(n),
            (None, None, b'T') => self.scroll_down(n),
            (None, None, b'L') if self.in_region() => {
                self.scroll_down_from(self.row, n);
                self.col = 0;
            }
            (None, None, b'M') if self.in_region() => {
                self.delete_rows(self.row, n);
                self.col = 0;
            }
            _ => {}
        }
    }
}

impl Style {
    /// Select Graphic Rendition: sets the pen.
    fn sgr(&mut self, seq: &Csi) {
        let n = seq.len();
        // SGR resets all but the link, which OSC 8 sets.
        let reset = Style { link: self.link, ..Style::DEFAULT };
        if n == 0 {
            *self = reset;
        }
        let pen = self;
        let mut i = 0;
        while i < n {
            // A parameter and the sub-parameters after it are one group.
            let mut next = i + 1;
            while next < n && seq.is_sub(next) {
                next += 1;
            }
            let subs = next - i - 1;
            match seq.get(i) {
                0 => *pen = reset,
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
                p @ 30..=37 => pen.fg = Color::indexed((p - 30) as u8),
                39 => pen.fg = Color::DEFAULT,
                p @ 40..=47 => pen.bg = Color::indexed((p - 40) as u8),
                49 => pen.bg = Color::DEFAULT,
                53 => pen.attrs.set(Attrs::OVERLINE, true),
                55 => pen.attrs.set(Attrs::OVERLINE, false),
                59 => pen.underline_color = Color::DEFAULT,
                p @ 90..=97 => pen.fg = Color::indexed((p - 90 + 8) as u8),
                p @ 100..=107 => pen.bg = Color::indexed((p - 100 + 8) as u8),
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
        (5, 2..) => value(from + 1).map(Color::indexed),
        (2, count @ 4..) => {
            let first = if colons && count >= 5 { from + 2 } else { from + 1 };
            Some(Color::rgb(value(first)?, value(first + 1)?, value(first + 2)?))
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

