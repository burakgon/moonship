//! Finding and counting text in a screen's history and in the rows it shows,
//! one line or one time slice at a time.

use std::time::{Duration, Instant};

use crate::cell::Cell;
use crate::{FindCount, Found, Grid, Row, Screen};

const ONE: u64 = 0x0101_0101_0101_0101;
const HIGH: u64 = 0x8080_8080_8080_8080;
const CASE: u64 = 0x2020_2020_2020_2020;

/// Searches a screen's history and the rows it shows, the alternate screen's
/// while that is shown, a piece at a time, so that a long history never holds
/// a caller's loop for long.
#[derive(Debug)]
pub struct Finder {
    needle: Vec<char>,
    /// The needle as ASCII bytes (lowercased when `!exact`), if all ASCII.
    ascii: Option<Vec<u8>>,
    exact: bool,
    probe: Option<Probe>,
    from: (u64, usize),
    backwards: bool,
    count: bool,
    /// Copy mode looks in the rows it can read, strictly beyond the cursor.
    copy: bool,
    /// Whether to look again from the other end if nothing is found.
    wrap: bool,
    /// `history_epoch` of the screen when this search began: a resize or
    /// clear changes it, and the search starts over.
    epoch: u64,
    /// The next row to search, or None once every row has been checked.
    next: Option<u64>,
    /// Matches seen so far, newest first (only used when `count` is set).
    seen: u32,
    found: Option<Found>,
    found_index: u32,
    /// Reusable buffers kept across steps so nothing allocates per line.
    bytes: Vec<u8>,
    chars: Vec<char>,
    at: Vec<(u64, usize, usize)>,
    decoder: Option<Box<Screen>>,
}

/// A single-byte raw filter over a history line's bytes, before escape
/// sequences are stripped. Never misses a line that matches the needle.
#[derive(Debug, Clone, Copy)]
enum Probe {
    Byte(u8),
    AsciiLetter(u8),
    NonAscii,
    AsciiLetterOrNonAscii(u8),
    ByteOrNonAscii(u8),
}

impl Probe {
    fn choose(needle: &[char], exact: bool) -> Probe {
        let is_sgr = |b: u8| b.is_ascii_digit() || matches!(b, b';' | b':' | b'[' | b'\\' | b'm' | b'M' | 0x1b);
        if exact {
            let mut non_sgr = None;
            let mut any = None;
            let mut buf = [0u8; 4];
            for &c in needle.iter().filter(|&&c| c != ' ') {
                for &b in c.encode_utf8(&mut buf).as_bytes() {
                    if b >= 0x80 {
                        return Probe::Byte(b);
                    }
                    if !is_sgr(b) && non_sgr.is_none() {
                        non_sgr = Some(b);
                    }
                    any.get_or_insert(b);
                }
            }
            return Probe::Byte(non_sgr.or(any).unwrap_or(b' '));
        }
        // Case-insensitive: any non-ASCII character except Turkish 'ı' can
        // match only another non-ASCII character (since ASCII folds to ASCII).
        if needle.iter().any(|&c| !c.is_ascii() && c != 'ı') {
            return Probe::NonAscii;
        }
        // Any ASCII character except 'i' and 'k' (which 'İ' and 'K' fold to)
        // can match only itself (or its uppercase ASCII letter).
        let mut sgr_fallback = None;
        let mut special = None;
        for &c in needle.iter().filter(|&&c| c != ' ') {
            if c.is_ascii() && c != 'i' && c != 'k' {
                let b = c as u8;
                let probe = if b.is_ascii_lowercase() { Probe::AsciiLetter(b) } else { Probe::Byte(b) };
                if !is_sgr(b) {
                    return probe;
                }
                sgr_fallback.get_or_insert(probe);
            } else {
                special.get_or_insert(c);
            }
        }
        if let Some(probe) = sgr_fallback {
            return probe;
        }
        match special.unwrap_or('i') {
            'ı' => Probe::ByteOrNonAscii(b'I'),
            c => Probe::AsciiLetterOrNonAscii(c as u8),
        }
    }

    #[inline]
    fn matches(self, a: &[u8], b: &[u8]) -> bool {
        match self {
            Probe::Byte(byte) => has_byte(a, byte) || has_byte(b, byte),
            Probe::AsciiLetter(lower) => has_ascii_letter(a, lower) || has_ascii_letter(b, lower),
            Probe::NonAscii => has_non_ascii(a) || has_non_ascii(b),
            Probe::AsciiLetterOrNonAscii(lower) => {
                has_ascii_letter(a, lower) || has_non_ascii(a) || has_ascii_letter(b, lower) || has_non_ascii(b)
            }
            Probe::ByteOrNonAscii(byte) => has_byte(a, byte) || has_non_ascii(a) || has_byte(b, byte) || has_non_ascii(b),
        }
    }
}

impl Screen {
    /// Search from copy mode's cursor. The next match must start past it,
    /// the previous must end before it. At either end go round once.
    pub fn start_copy_find(&self, text: &str, from: (u64, usize), backwards: bool) -> Finder {
        let from = if backwards { from } else { (from.0, from.1.saturating_add(1)) };
        let mut finder = self.start_find(text, from, backwards, false);
        finder.copy = true;
        finder.wrap = true;
        finder.reset(self);
        finder
    }

    /// Every place `text` is in the rows shown, from the first to the last,
    /// each as [`Screen::find`] finds it: on the alternate screen while that
    /// is shown. A line that begins above the rows shown is looked at from
    /// there on.
    pub fn find_shown(&self, text: &str) -> Vec<Found> {
        self.start_find(text, (0, 0), false, false).shown(self)
    }
}

impl Finder {
    pub(crate) fn new(screen: &Screen, text: &str, from: (u64, usize), backwards: bool, count: bool) -> Self {
        let needle: Vec<char> = text.chars().collect();
        let blank = needle.iter().all(|&c| c == ' ');
        let exact = !blank && needle.iter().any(|&c| fold(c) != c);
        let ascii = (!blank && needle.iter().all(char::is_ascii)).then(|| {
            needle.iter().map(|&c| if exact { c as u8 } else { (c as u8).to_ascii_lowercase() }).collect()
        });
        let probe = (!blank).then(|| Probe::choose(&needle, exact));
        let mut finder = Self {
            needle,
            ascii,
            exact,
            probe,
            from,
            backwards,
            count,
            copy: false,
            wrap: false,
            epoch: screen.grid.history_epoch,
            next: None,
            seen: 0,
            found: None,
            found_index: 0,
            bytes: Vec::new(),
            chars: Vec::new(),
            at: Vec::new(),
            decoder: None,
        };
        if !blank {
            finder.reset(screen);
        }
        finder
    }

    /// The oldest row to look at, and the rows of the screen shown.
    fn rows<'a>(&self, screen: &'a Screen) -> (u64, &'a [Row]) {
        (if self.copy { screen.copy_rows().0 } else { screen.history_start() }, &screen.grid.cells)
    }

    fn reset(&mut self, screen: &Screen) {
        let g = &screen.grid;
        let (start, main) = self.rows(screen);
        let end = g.history_total + main.len() as u64;
        self.epoch = g.history_epoch;
        self.seen = 0;
        self.found = None;
        self.found_index = 0;
        self.next = if self.count { Some(end - 1) } else { Some(self.from.0.min(end - 1).max(start)) };
    }

    /// Searches further, for up to `budget` (at least one line, and the whole
    /// main screen before yielding): returns `Some` once done, else `None` to
    /// be called again.
    pub fn step(&mut self, screen: &Screen, budget: Duration) -> Option<FindCount> {
        if self.probe.is_none() {
            return Some(FindCount { found: None, index: 0, total: 0 });
        }
        let g = &screen.grid;
        if g.history_epoch != self.epoch {
            self.reset(screen);
        }
        let (start, main) = self.rows(screen);
        let total = g.history_total;
        let end = total + main.len() as u64;
        // What goes on past the history does so on the main screen, never on
        // the alternate one shown over it.
        let goes_on = |n: u64| row_wrapped(g, main, start, total, n) && (n + 1 != total || g.underneath.is_none());
        let timed = budget != Duration::MAX;
        let started = timed.then(Instant::now);
        let mut checked = 0usize;

        while let Some(mut n) = self.next {
            if self.count || self.backwards {
                if n < start {
                    self.next = None;
                    break;
                }
                if n >= end {
                    n = end - 1;
                }
            } else {
                if n < start {
                    n = start;
                }
                if n >= end {
                    self.next = None;
                    break;
                }
            }
            let (mut first, mut last) = (n, n);
            while first > start && goes_on(first - 1) {
                first -= 1;
            }
            while last + 1 < end && goes_on(last) {
                last += 1;
            }

            let decoded = self.visit_line(g, main, start, total, first, last);

            if !self.count && self.found.is_some() {
                self.next = None;
                break;
            }
            self.next = if self.count || self.backwards {
                first.checked_sub(1).filter(|&prev| prev >= start)
            } else {
                (last + 1 < end).then_some(last + 1)
            };

            // Check the clock every 64 fast lines (or 8 cell-decoded lines) so
            // the syscall costs nothing while every step stays near `budget`.
            checked += if decoded { 8 } else { 1 };
            // Finish the main screen before yielding so later steps read only
            // immutable history rows.
            if let Some(started) = started
                && self.next.is_some()
                && first < total
                && (budget.is_zero() || checked >= 64)
            {
                checked = 0;
                if started.elapsed() >= budget {
                    return None;
                }
            }
        }
        if self.wrap && self.found.is_none() {
            self.wrap = false;
            self.from = if self.backwards { (end, 0) } else { (start, 0) };
            self.reset(screen);
            return self.step(screen, started.map_or(budget, |t| budget.saturating_sub(t.elapsed())));
        }
        Some(FindCount { found: self.found, index: self.found_index, total: self.seen })
    }

    /// Visits logical line `first..=last`; returns whether it decoded cells.
    fn visit_line(&mut self, g: &Grid, main: &[Row], start: u64, total: u64, first: u64, last: u64) -> bool {
        let probe = self.probe.expect("non-blank needle");
        if last < total {
            let (a, b) = g.history.range((first - start) as usize, (last - start) as usize);
            if !probe.matches(a, b) {
                return false;
            }
            if let Some(needle) = self.ascii.as_deref() {
                let ascii_line: Option<&[u8]> = if b.is_empty() {
                    let (esc, non_ascii) = scan_until_esc(a);
                    if let Some(pos) = esc {
                        self.bytes.clear();
                        self.bytes.extend_from_slice(&a[..pos]);
                        let non_ascii = non_ascii | strip_escapes_from(a, pos, &mut self.bytes);
                        (!non_ascii).then(|| trim_spaces(&self.bytes))
                    } else {
                        (!non_ascii).then(|| trim_spaces(a))
                    }
                } else {
                    self.bytes.clear();
                    let non_ascii = strip_escapes_split(a, b, &mut self.bytes);
                    (!non_ascii).then(|| trim_spaces(&self.bytes))
                };
                if let Some(line) = ascii_line {
                    let want_hit = match self.backwards {
                        true => self.found.is_none() && first <= self.from.0,
                        false => last >= self.from.0,
                    };
                    let (line_count, hit) = match_ascii(line, needle, self.exact, self.from, self.backwards, self.copy, want_hit, first, last, g.cols());
                    if let Some((found, j)) = hit {
                        self.found = Some(found);
                        self.found_index = self.seen + (line_count - j);
                    }
                    self.seen += line_count;
                    return false;
                }
            }
        }
        self.visit_decoded(g, main, start, total, first, last);
        true
    }

    /// The places in the rows the screen shows, each start cell once.
    fn shown(mut self, screen: &Screen) -> Vec<Found> {
        let mut all = Vec::new();
        if self.probe.is_none() {
            return all;
        }
        let g = &screen.grid;
        let total = g.history_total;
        let mut first = 0;
        while first < g.cells.len() {
            let mut last = first;
            while last + 1 < g.cells.len() && g.cells[last].last().is_some_and(Cell::wrapped) {
                last += 1;
            }
            self.read_line(g, &g.cells, total, total, total + first as u64, total + last as u64);
            let mut before = None;
            for i in places(&self.chars, &self.needle, same(self.exact)) {
                let (row, col, _) = self.at[i];
                if before.replace((row, col)) == Some((row, col)) {
                    continue;
                }
                let (end_row, end_col, width) = self.at[i + self.needle.len() - 1];
                all.push(Found { first: (row, col), last: (end_row, end_col + width - 1) });
            }
            first = last + 1;
        }
        all
    }

    /// Reads the text of logical line `first..=last`, without the blanks at
    /// its end, and the cell each character is in.
    fn read_line(&mut self, g: &Grid, main: &[Row], start: u64, total: u64, first: u64, last: u64) {
        self.chars.clear();
        self.at.clear();
        let cols = g.cols();
        let mut spacer = false;
        for n in first..=last {
            let (cells, grid): (&[Cell], &Grid) = match n.checked_sub(total) {
                Some(row) => (&main[row as usize], g),
                None => {
                    let decoder = self.decoder.get_or_insert_with(|| Box::new(Screen::decoder(cols)));
                    if decoder.grid.cols() != cols {
                        **decoder = Screen::decoder(cols);
                    }
                    let (a, b) = g.history.row((n - start) as usize);
                    decoder.decode(a, b);
                    (&decoder.grid.cells[0], &decoder.grid)
                }
            };
            // The blank a wide cluster left as it went whole to this row is no
            // text.
            if spacer && cells.first().is_some_and(|cell| cell.width() == 2) {
                self.chars.pop();
                self.at.pop();
            }
            for (col, cell) in cells.iter().enumerate().filter(|(_, cell)| cell.width() > 0) {
                for c in grid.said(cell).chars() {
                    self.chars.push(c);
                    self.at.push((n, col, cell.width()));
                }
            }
            spacer = cells.last().is_some_and(|cell| cell.unwrapped() == Cell::BLANK);
        }
        while self.chars.last() == Some(&' ') {
            self.chars.pop();
            self.at.pop();
        }
    }

    /// Exact cell-based search for main-screen lines and non-ASCII lines.
    fn visit_decoded(&mut self, g: &Grid, main: &[Row], start: u64, total: u64, first: u64, last: u64) {
        self.read_line(g, main, start, total, first, last);
        let want_hit = match self.backwards {
            true => self.found.is_none() && first <= self.from.0,
            false => last >= self.from.0,
        };
        let mut line_count = 0u32;
        let mut prev_start: Option<(u64, usize)> = None;
        let mut hit: Option<(usize, u32)> = None;
        for i in places(&self.chars, &self.needle, same(self.exact)) {
            let pos = (self.at[i].0, self.at[i].1);
            if self.copy && self.backwards {
                let (row, col, width) = self.at[i + self.needle.len() - 1];
                if (row, col + width - 1) >= self.from {
                    break;
                }
            }
            // Two matches starting inside the same grapheme-cluster cell can
            // only be visited once: count each start cell once, keeping the
            // same end cell `Screen::find` picks in each direction.
            if prev_start == Some(pos) {
                if want_hit && self.backwards && pos < self.from {
                    hit = Some((i, line_count - 1));
                }
                continue;
            }
            prev_start = Some(pos);
            if want_hit {
                if self.backwards {
                    if pos < self.from {
                        hit = Some((i, line_count));
                    }
                } else if hit.is_none() && pos >= self.from {
                    hit = Some((i, line_count));
                }
            }
            line_count += 1;
        }
        if let Some((i, j)) = hit {
            let (row, col, width) = self.at[i + self.needle.len() - 1];
            self.found = Some(Found { first: (self.at[i].0, self.at[i].1), last: (row, col + width - 1) });
            self.found_index = self.seen + (line_count - j);
        }
        self.seen += line_count;
    }
}

#[inline]
fn row_wrapped(g: &Grid, main: &[Row], start: u64, total: u64, n: u64) -> bool {
    match n.checked_sub(total) {
        Some(row) => main[row as usize].last().is_some_and(Cell::wrapped),
        None => g.history.wrapped((n - start) as usize),
    }
}

/// Counts and picks the target match on a pure-ASCII history line whose rows
/// each hold `cols` columns (except the last, trimmed of spaces).
#[allow(clippy::too_many_arguments)]
fn match_ascii(line: &[u8], needle: &[u8], exact: bool, from: (u64, usize), backwards: bool, copy: bool, want_hit: bool, first: u64, last: u64, cols: usize) -> (u32, Option<(Found, u32)>) {
    let m = needle.len();
    if line.len() < m {
        return (0, None);
    }
    let threshold = if want_hit {
        match backwards {
            true => {
                if last < from.0 {
                    usize::MAX
                } else {
                    (from.0 - first) as usize * cols + from.1
                }
            }
            false => {
                if first > from.0 {
                    0
                } else {
                    (from.0 - first) as usize * cols + from.1
                }
            }
        }
    } else {
        0
    };

    // In copy mode a backwards match must end before the cursor.
    let threshold = if copy && backwards { threshold.saturating_sub(m - 1) } else { threshold };
    let mut line_count = 0u32;
    let mut hit: Option<(usize, u32)> = None;
    let limit = line.len() - m + 1;
    let head = needle[0];
    let tail = &needle[1..];
    let ci_head = !exact && head.is_ascii_lowercase();
    let mask = ONE * u64::from(head);
    let mut base = 0usize;

    let mut check = |pos: usize| {
        let matched = if tail.is_empty() {
            true
        } else if exact {
            &line[pos + 1..pos + m] == tail
        } else {
            line[pos + 1..pos + m].iter().zip(tail).all(|(&a, &b)| a.to_ascii_lowercase() == b)
        };
        if matched {
            if want_hit {
                if backwards {
                    if pos < threshold {
                        hit = Some((pos, line_count));
                    }
                } else if hit.is_none() && pos >= threshold {
                    hit = Some((pos, line_count));
                }
            }
            line_count += 1;
        }
    };

    let chunks = line[..limit].as_chunks::<8>();
    for &chunk in chunks.0 {
        let word = u64::from_le_bytes(chunk);
        let x = if ci_head { (word | CASE) ^ mask } else { word ^ mask };
        let mut hits = x.wrapping_sub(ONE) & !x & HIGH;
        while hits != 0 {
            let lane = (hits.trailing_zeros() >> 3) as usize;
            check(base + lane);
            hits &= hits - 1;
        }
        base += 8;
    }
    for (offset, &byte) in chunks.1.iter().enumerate() {
        let ok = if ci_head { (byte | 0x20) == head } else { byte == head };
        if ok {
            check(base + offset);
        }
    }

    let hit = hit.map(|(pos, j)| {
        let end_pos = pos + m - 1;
        let found = Found {
            first: (first + (pos / cols) as u64, pos % cols),
            last: (first + (end_pos / cols) as u64, end_pos % cols),
        };
        (found, j)
    });
    (line_count, hit)
}

#[inline]
fn trim_spaces(mut bytes: &[u8]) -> &[u8] {
    while let Some((&b' ', rest)) = bytes.split_last() {
        bytes = rest;
    }
    bytes
}

/// Scans `s` for the first `0x1b` byte, eight bytes at a time, and reports
/// whether any byte before it (or in all of `s`, if there is no `0x1b`) is
/// non-ASCII.
#[inline]
fn scan_until_esc(s: &[u8]) -> (Option<usize>, bool) {
    const ESC: u64 = ONE * 0x1b;
    let mut high = 0u64;
    let mut i = 0;
    let chunks = s.as_chunks::<8>();
    for &chunk in chunks.0 {
        let word = u64::from_le_bytes(chunk);
        let x = word ^ ESC;
        let hits = x.wrapping_sub(ONE) & !x & HIGH;
        if hits != 0 {
            let lane = (hits.trailing_zeros() >> 3) as usize;
            for &b in &s[i..i + lane] {
                high |= u64::from(b);
            }
            return (Some(i + lane), (high & HIGH) != 0);
        }
        high |= word;
        i += 8;
    }
    for (offset, &b) in chunks.1.iter().enumerate() {
        if b == 0x1b {
            return (Some(i + offset), (high & HIGH) != 0);
        }
        high |= u64::from(b);
    }
    (None, (high & HIGH) != 0)
}

/// Strips escape sequences from `&s[pos..]` (where `s[pos] == 0x1b`) into
/// `out`, returning whether any text byte copied is non-ASCII.
fn strip_escapes_from(s: &[u8], mut i: usize, out: &mut Vec<u8>) -> bool {
    let mut non_ascii = false;
    while i < s.len() {
        // Skip the escape at `i`: CSI (`ESC [` .. 0x40..=0x7e), OSC (`ESC ]`
        // .. `ESC \`), or `ESC \`.
        i += 1;
        match s.get(i).copied() {
            Some(b'[') => {
                i += 1;
                while i < s.len() && !(0x40..=0x7e).contains(&s[i]) {
                    i += 1;
                }
                if i < s.len() {
                    i += 1;
                }
            }
            Some(b']') => {
                i += 1;
                while i < s.len() && s[i] != 0x1b {
                    i += 1;
                }
                i = (i + 2).min(s.len());
            }
            Some(_) => i += 1,
            None => break,
        }
        if i >= s.len() {
            break;
        }
        let rest = &s[i..];
        let (esc, hi) = scan_until_esc(rest);
        non_ascii |= hi;
        match esc {
            Some(len) => {
                out.extend_from_slice(&rest[..len]);
                i += len;
            }
            None => {
                out.extend_from_slice(rest);
                break;
            }
        }
    }
    non_ascii
}

/// Strips escape sequences from a ring-wrapped slice pair `(a, b)` into `out`,
/// returning whether any text byte copied is non-ASCII.
fn strip_escapes_split(a: &[u8], b: &[u8], out: &mut Vec<u8>) -> bool {
    let mut non_ascii = false;
    let mut bytes = a.iter().chain(b).copied();
    while let Some(byte) = bytes.next() {
        match byte {
            0x1b => match bytes.next() {
                Some(b'[') => drop(bytes.by_ref().find(|b| (0x40..=0x7e).contains(b))),
                Some(b']') => drop(bytes.by_ref().find(|&b| b == 0x1b).and_then(|_| bytes.next())),
                _ => {}
            },
            _ => {
                non_ascii |= byte >= 0x80;
                out.push(byte);
            }
        }
    }
    non_ascii
}

#[inline]
fn has_byte(bytes: &[u8], target: u8) -> bool {
    let mask = ONE * u64::from(target);
    let chunks = bytes.as_chunks::<8>();
    for &chunk in chunks.0 {
        let x = u64::from_le_bytes(chunk) ^ mask;
        if x.wrapping_sub(ONE) & !x & HIGH != 0 {
            return true;
        }
    }
    chunks.1.contains(&target)
}

#[inline]
fn has_ascii_letter(bytes: &[u8], lower: u8) -> bool {
    let mask = ONE * u64::from(lower);
    let chunks = bytes.as_chunks::<8>();
    for &chunk in chunks.0 {
        let x = (u64::from_le_bytes(chunk) | CASE) ^ mask;
        if x.wrapping_sub(ONE) & !x & HIGH != 0 {
            return true;
        }
    }
    chunks.1.iter().any(|&b| (b | 0x20) == lower)
}

#[inline]
fn has_non_ascii(bytes: &[u8]) -> bool {
    let chunks = bytes.as_chunks::<8>();
    for &chunk in chunks.0 {
        if u64::from_le_bytes(chunk) & HIGH != 0 {
            return true;
        }
    }
    chunks.1.iter().any(|&b| b >= 0x80)
}

/// A letter as its small one, where that is one character: İ as i.
fn fold(c: char) -> char {
    if c.is_ascii() {
        return c.to_ascii_lowercase();
    }
    let mut small = c.to_lowercase();
    match (small.next(), small.next()) {
        (Some(small), None) => small,
        _ if c == 'İ' => 'i',
        _ => c,
    }
}

/// Whether a character there is one wanted: itself, or not `exact` its small
/// letter.
fn same(exact: bool) -> impl Fn(char, char) -> bool {
    move |want, c| want == c || !exact && (fold(c) == want || want == 'ı' && c == 'I')
}

/// Where each place `needle` is in `hay` starts, as `same` tells a character
/// wanted from one there.
fn places<'a>(hay: &'a [char], needle: &'a [char], same: impl Fn(char, char) -> bool + 'a) -> impl Iterator<Item = usize> + 'a {
    (0..(hay.len() + 1).saturating_sub(needle.len())).filter(move |&at| needle.iter().zip(&hay[at..]).all(|(&want, &c)| same(want, c)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The raw-byte prefilter assumes only 'İ' and 'K' fold from non-ASCII
    /// into ASCII: verify over every Unicode scalar value.
    #[test]
    fn only_dotted_i_and_kelvin_fold_from_non_ascii_to_ascii() {
        let mut folded: Vec<(char, char)> = ('\0'..=char::MAX)
            .filter(|c| !c.is_ascii())
            .filter_map(|c| {
                let small = fold(c);
                small.is_ascii().then_some((c, small))
            })
            .collect();
        folded.sort();
        assert_eq!(folded, vec![('İ', 'i'), ('K', 'k')]);
    }
}
