//! Complete lines of output at the foot of the screen. A line that
//! scrolls straight into history needs only its bytes and column count.
//! Whenever that would change the result, stop before it and let the
//! parser take it as usual.

use crate::{Cell, Csi, Grid, PRINTABLE, Style, cluster_width, graphemes, printable_run, split_at_first, unicode, write_sgr};
use std::sync::OnceLock;

#[derive(Clone, Copy, Default)]
struct OutputLine<'a> {
    bytes: &'a [u8],
    cols: u16,
    kind: LineKind,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum LineKind {
    #[default]
    Ascii,
    /// A full row with at least one more printable ASCII byte following.
    WrappedAscii,
    Independent,
    Styled,
    /// Byte range from the first long cluster through the last, empty
    /// when every cluster fits inline. Lookahead is bounded by MAX_COLS.
    Clusters { first: u16, end: u16 },
}

/// A complete line can scroll off the screen between two paints. Keep
/// its validated bytes until the first edit, even if a reader has asked
/// for its cells in the meantime.
#[derive(Debug, Clone)]
pub(super) enum Row {
    Cells(Vec<Cell>),
    Printed(Box<Printed>),
}

#[derive(Debug, Clone, Default)]
pub(super) struct Printed {
    bytes: Vec<u8>,
    kind: LineKind,
    /// Columns of text, then the full width including blank padding.
    width: u16,
    cols: u16,
    /// The indices of the clusters too long for a cell, in order.
    indices: Vec<u32>,
    cells: OnceLock<Vec<Cell>>,
}

impl From<Vec<Cell>> for Row {
    fn from(cells: Vec<Cell>) -> Self {
        Self::Cells(cells)
    }
}

impl Default for Row {
    fn default() -> Self {
        Self::Cells(Vec::new())
    }
}

impl Row {
    pub(super) fn columns(&self) -> usize {
        match self {
            Self::Cells(cells) => cells.len(),
            Self::Printed(p) => usize::from(p.cols),
        }
    }

    pub(super) fn reset(&mut self, cols: usize, blank: Cell) {
        if let Self::Printed(p) = self {
            *self = Self::Cells(p.cells.take().unwrap_or_default());
        }
        let cells = &mut **self;
        cells.clear();
        cells.resize(cols, blank);
    }

    fn printed(&mut self) -> &mut Printed {
        if let Self::Cells(_) = self {
            *self = Self::Printed(Box::default());
        }
        let Self::Printed(p) = self else { unreachable!() };
        p
    }

    pub(super) fn renumber(&mut self, mut keep: impl FnMut(u32) -> u32) {
        match self {
            Self::Cells(cells) => {
                for cell in cells {
                    if let Some(i) = cell.index() {
                        cell.set_index(keep(i));
                    }
                }
            }
            Self::Printed(p) => {
                if !p.indices.is_empty() {
                    p.cells.take();
                    for i in &mut p.indices {
                        *i = keep(*i);
                    }
                }
            }
        }
    }
}

impl Printed {
    fn line(&self) -> OutputLine<'_> {
        OutputLine { bytes: &self.bytes, cols: self.width, kind: self.kind }
    }

    fn expand(&self) -> Vec<Cell> {
        let line = self.line();
        let mut row = Vec::with_capacity(usize::from(self.cols));
        match line.kind {
            LineKind::Ascii | LineKind::WrappedAscii => {
                row.extend(line.bytes.iter().map(|&b| Cell::ascii(b, Style::DEFAULT)));
                if line.kind == LineKind::WrappedAscii {
                    let last = row.last_mut().expect("full row");
                    *last = last.ending_wrapped();
                }
            }
            LineKind::Independent | LineKind::Styled => line.spans(|bytes, pen| {
                if bytes.is_ascii() {
                    row.extend(bytes.iter().map(|&b| Cell::ascii(b, pen)));
                    return;
                }
                for c in std::str::from_utf8(bytes).expect("validated text").chars() {
                    let width = unicode::width(c);
                    row.push(Cell::with_width(c, pen, width));
                    if width == 2 {
                        row.push(Cell::tail(pen));
                    }
                }
            }),
            LineKind::Clusters { .. } => {
                let text = std::str::from_utf8(line.bytes).expect("validated text");
                let mut indices = self.indices.iter();
                for cluster in graphemes(text) {
                    let width = cluster_width(cluster);
                    let cell = Cell::inline(cluster, Style::DEFAULT, width)
                        .unwrap_or_else(|| Cell::indexed(*indices.next().expect("stored cluster"), Style::DEFAULT, width));
                    row.push(cell);
                    if width == 2 {
                        row.push(Cell::tail(Style::DEFAULT));
                    }
                }
                debug_assert_eq!(indices.next(), None);
            }
        }
        debug_assert_eq!(row.len(), usize::from(self.width));
        row.resize(usize::from(self.cols), Cell::BLANK);
        row
    }
}

impl std::ops::Deref for Row {
    type Target = Vec<Cell>;

    fn deref(&self) -> &Self::Target {
        match self {
            Self::Cells(cells) => cells,
            Self::Printed(p) => p.cells.get_or_init(|| p.expand()),
        }
    }
}

impl std::ops::DerefMut for Row {
    fn deref_mut(&mut self) -> &mut Self::Target {
        if let Self::Printed(p) = self {
            *self = Self::Cells(p.cells.take().unwrap_or_else(|| p.expand()));
        }
        let Self::Cells(cells) = self else { unreachable!() };
        cells
    }
}

impl OutputLine<'_> {
    /// Only SGR changes the pen on these lines. Use the same parameter
    /// reader and pen as the parser, skipping changes with no text.
    fn spans(&self, mut visit: impl FnMut(&[u8], Style)) {
        let mut pen = Style::DEFAULT;
        if self.kind == LineKind::Independent {
            visit(self.bytes, pen);
            return;
        }
        let mut parts = self.bytes.split(|&byte| byte == 0x1b);
        visit(parts.next().unwrap_or_default(), pen);
        for part in parts {
            let (params, text) = split_at_first(&part[1..], b'm').expect("checked SGR");
            if matches!(params, b"" | b"0") {
                pen = Style::DEFAULT;
            } else {
                pen.sgr(&Csi::from_params(params));
            }
            if !text.is_empty() {
                visit(text, pen);
            }
        }
    }

    /// Reproduce only the pen changes that encoding the cells would
    /// write, including a final reset.
    #[inline(never)]
    fn encode_styled(&self, out: &mut Vec<u8>) {
        out.clear();
        let mut written = Style::DEFAULT;
        self.spans(|text, pen| {
            if written != pen {
                write_sgr(out, &pen);
                written = pen;
            }
            out.extend_from_slice(text);
        });
        if written != Style::DEFAULT {
            write_sgr(out, &Style::DEFAULT);
        }
    }
}

/// Rows ending in CR LF or a known wrap. Look one column ahead: a
/// full row alone leaves a wrap pending, and a combining mark may
/// still join its last character. Never rescan a long line's suffix.
fn output_lines(bytes: &[u8], cols: usize, autowrap: bool) -> impl Iterator<Item = OutputLine<'_>> {
    let mut rest = bytes;
    std::iter::from_fn(move || {
        let n = printable_run(&rest[..rest.len().min(cols + 1)]);
        if n > cols {
            if !autowrap {
                return None;
            }
            let bytes = &rest[..cols];
            rest = &rest[cols..];
            return Some(OutputLine { bytes, cols: cols as u16, kind: LineKind::WrappedAscii });
        }
        let (line, after) = rest.split_at(n);
        if after.starts_with(b"\r\n") {
            rest = &after[2..];
            return Some(OutputLine { bytes: line, cols: line.len() as u16, kind: LineKind::Ascii });
        }
        if after.first()?.is_ascii() && after[0] != 0x1b {
            return None;
        }
        let line = mixed_line(rest, line.len(), cols)?;
        rest = &rest[line.bytes.len() + 2..];
        Some(line)
    })
}

/// The part after the ASCII prefix. Bound the lookahead even for a
/// stream without newlines. If characters can join, measure the whole
/// line together, including the ASCII character a mark might join.
fn mixed_line(bytes: &[u8], prefix: usize, cols: usize) -> Option<OutputLine<'_>> {
    let (mut at, mut width) = (prefix, prefix);
    for &triple in bytes[prefix..].as_chunks::<3>().0.iter().take(cols - prefix) {
        let w = unicode::triple_width(triple);
        if w == 0 {
            break;
        }
        width += w;
        at += 3;
    }
    let (mut kind, mut reset) = (LineKind::Independent, true);
    while width <= cols {
        let rest = &bytes[at..];
        if let Some((c, w)) = unicode::simple(rest) {
            at += c.len_utf8();
            width += w;
        } else if rest.starts_with(b"\r\n") {
            return reset.then_some(OutputLine { bytes: &bytes[..at], cols: width as u16, kind });
        } else if PRINTABLE.contains(rest.first()?) {
            let n = printable_run(&rest[..rest.len().min(cols - width + 1)]);
            at += n;
            width += n;
        } else if let Some(params) = rest.strip_prefix(b"\x1b[") {
            // Only SGR between independent characters, with an explicit
            // reset before the end of the line. Bound even a stream of
            // style changes that writes no text.
            if at > 4 * cols + 256 {
                return None;
            }
            let end = params.iter().take(128).position(|b| !(b'0'..=b';').contains(b))?;
            if params[end] != b'm' {
                return None;
            }
            kind = LineKind::Styled;
            reset = matches!(&params[..end], b"" | b"0");
            at += end + 3;
        } else {
            if kind == LineKind::Styled {
                return None;
            }
            let end = at + rest.iter().take(4 * cols + 1).position(|&b| b < b' ')?;
            if !bytes[end..].starts_with(b"\r\n") {
                return None;
            }
            let text = std::str::from_utf8(&bytes[..end]).ok()?;
            // Everything before the previous character is independent.
            // Include that character in case the next one joins it.
            let (start, before) = match text[..at].char_indices().next_back() {
                Some((start, c)) => (start, width - unicode::width(c)),
                None => (0, 0),
            };
            let (tail, long) = unicode::plain_width(&text[start..])?;
            let width = before + tail;
            let first = (start + long.start) as u16;
            let end = (start + long.end) as u16;
            return (width <= cols).then_some(OutputLine { bytes: text.as_bytes(), cols: width as u16, kind: LineKind::Clusters { first, end } });
        }
    }
    None
}

impl Grid {
    /// A row leaves the top of the main screen for the history: counted,
    /// and kept unless no row is.
    pub(super) fn enter_history(&mut self, row: &Row) {
        if self.history_lines == 0 {
            self.history_total += 1;
            return;
        }
        if let Row::Printed(p) = row {
            self.enter_history_text(p.line());
            return;
        }
        self.history_total += 1;
        let mut bytes = std::mem::take(&mut self.encoded);
        bytes.clear();
        let cols = self.encode(row, &mut bytes);
        let wrapped = row.last().is_some_and(Cell::wrapped);
        self.history.add(&bytes, cols, wrapped, self.history_lines, self.history_bytes);
        self.encoded = bytes;
    }

    /// A line that scrolled straight into history. Its encoding ends
    /// in a space only when the pen was plain, one column per space.
    #[inline]
    fn enter_history_text(&mut self, line: OutputLine<'_>) {
        self.history_total += 1;
        if line.kind == LineKind::WrappedAscii {
            // A wrapped space is part of the text, even in the last column.
            self.history.add(line.bytes, line.cols, true, self.history_lines, self.history_bytes);
            return;
        }
        let bytes = if line.kind == LineKind::Styled {
            line.encode_styled(&mut self.encoded);
            &self.encoded[..]
        } else {
            line.bytes
        };
        let end = bytes.iter().rposition(|&byte| byte != b' ').map_or(0, |last| last + 1);
        let cols = line.cols - (bytes.len() - end) as u16;
        self.history.add(&bytes[..end], cols, false, self.history_lines, self.history_bytes);
    }

    /// Reserve grid-wide cluster indices immediately. Renumbering can
    /// happen even part way through a line, so put them in the row as we
    /// go. Everything else can be read from the line itself.
    fn show_line(&mut self, at: usize, line: &OutputLine<'_>, cols: usize) {
        let p = self.cells[at].printed();
        p.cells.take();
        p.indices.clear();
        p.bytes.clear();
        p.bytes.extend_from_slice(line.bytes);
        p.kind = line.kind;
        p.width = line.cols;
        p.cols = cols as u16;
        if let LineKind::Clusters { first, end } = line.kind && first < end {
            let text = std::str::from_utf8(&line.bytes[usize::from(first)..usize::from(end)]).expect("validated clusters");
            for cluster in graphemes(text).filter(|c| c.len() > 4) {
                let index = self.intern_cluster(cluster);
                self.cells[at].printed().indices.push(index);
            }
        }
    }

    /// Prints complete rows ending in CR LF or a wrap. Start at the
    /// left edge of a blank bottom row with the whole screen scrolling.
    /// Insert mode has no effect on that blank row. Rows that would
    /// only pass through the screen go straight into history as bytes.
    /// Returns the number of input bytes consumed, if any.
    pub(super) fn flood(&mut self, bytes: &[u8]) -> Option<usize> {
        let (rows, cols) = (self.cells.len(), self.cols());
        let plain = self.row == rows - 1 && self.col == 0 && self.top == 0 && self.bottom == rows - 1;
        if !plain || self.last.is_some() || self.pen != Style::DEFAULT || self.charsets.graphics() || self.underneath.is_some() {
            return None;
        }
        if self.cells[rows - 1].iter().any(|cell| *cell != Cell::BLANK) {
            return None;
        }
        // One pass over the lines, keeping a ring of the last `keep`
        // lines that will stay on the screen: each earlier line leaves for
        // the history as soon as `keep` lines follow it.
        let keep = rows - 1;
        let mut stack = [OutputLine::default(); 64];
        let mut heap = Vec::new();
        let ring = if keep <= stack.len() {
            &mut stack[..keep]
        } else {
            heap.resize(keep, OutputLine::default());
            &mut heap
        };
        let keeping = self.history_lines > 0;
        let (mut count, mut taken, mut slot) = (0usize, 0usize, 0usize);
        for line in output_lines(bytes, cols, self.modes.autowrap) {
            taken += line.bytes.len() + if line.kind == LineKind::WrappedAscii { 0 } else { 2 };
            if keep == 0 {
                if keeping {
                    self.enter_history_text(line);
                }
            } else if count < keep {
                if keeping {
                    let cells = std::mem::take(&mut self.cells[count]);
                    self.enter_history(&cells);
                    self.cells[count] = cells;
                }
                ring[count] = line;
            } else {
                if keeping {
                    self.enter_history_text(ring[slot]);
                }
                ring[slot] = line;
                slot += 1;
                if slot == keep {
                    slot = 0;
                }
            }
            count += 1;
        }
        if count == 0 {
            return None;
        }
        if !keeping {
            self.history_total += count as u64;
        }
        // The rest stay above the cursor's row, which is left blank.
        let shown = count.min(keep);
        // Leave the blank bottom row in place. Reuse the outgoing
        // rows' buffers for the new lines above it.
        self.cells[..keep].rotate_left(shown);
        let tail = if count <= keep {
            ring[..count].iter().chain([].iter())
        } else {
            ring[slot..keep].iter().chain(ring[..slot].iter())
        };
        for (at, line) in (rows - 1 - shown..).zip(tail) {
            self.show_line(at, line, cols);
        }
        self.scrolled += count as u64;
        self.images.scrolls += count as i64;
        // A carriage return ends the cluster. For a wrap, the next
        // character is known to be ASCII and starts its own cluster.
        self.last = None;
        Some(taken)
    }
}
