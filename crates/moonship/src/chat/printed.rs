//! What a program printed, as a chat shows it: in its colours, and a line
//! that redraws itself as the line it is at last. A chat is no Terminal:
//! what moves between rows, speaks with a screen or gives a window its title
//! is left out, and no code ever stands there as letters.
//!
//! The rules and their cases are those of T3 Code's `terminalOutput.ts`,
//! under the MIT License: see LICENSE-T3CODE.

use super::js::J;
use std::borrow::Cow;

const ESC: u8 = 0x1b;

/// How far beyond a line's end the cursor can be moved.
const FARTHEST: usize = 256;

const TAB: usize = 8;

/// After this many pieces the rest of a text has one look.
pub const PIECES: usize = 2_000;

/// A colour a program asked for: one of the 256 of a terminal, whose first
/// sixteen are the theme's own, or one it mixed itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tint {
    Named(u8),
    Mixed([u8; 3]),
}

impl Tint {
    /// Its red, green and blue, the first sixteen as `own` has them.
    pub fn rgb(self, own: &[[u8; 3]; 16]) -> [u8; 3] {
        match self {
            Tint::Named(n @ 0..=15) => own[usize::from(n)],
            // A cube of six steps each way, then greys.
            Tint::Named(n @ 16..=231) => {
                let step = |n: u8| if n == 0 { 0 } else { 55 + 40 * n };
                let n = n - 16;
                [step(n / 36), step(n / 6 % 6), step(n % 6)]
            }
            Tint::Named(n) => [8 + 10 * (n - 232); 3],
            Tint::Mixed(rgb) => rgb,
        }
    }

    /// The numbers that ask for it as the ink, 10 more as the ground.
    fn code(self, ground: bool) -> String {
        let more = if ground { 10 } else { 0 };
        match self {
            Tint::Named(n @ 0..=7) => format!("{}", 30 + n + more),
            Tint::Named(n @ 8..=15) => format!("{}", 82 + n + more),
            Tint::Named(n) => format!("{};5;{n}", 38 + more),
            Tint::Mixed([r, g, b]) => format!("{};2;{r};{g};{b}", 38 + more),
        }
    }
}

/// How words are drawn: as the program last said.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Pen {
    pub bold: bool,
    pub dim: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    /// Its ink and its ground change places.
    pub inverse: bool,
    pub ink: Option<Tint>,
    pub ground: Option<Tint>,
}

impl Pen {
    /// The one code that sets exactly this, whatever held before.
    fn code(&self) -> String {
        let mut code = String::from("\x1b[0");
        for (on, n) in [(self.bold, 1), (self.dim, 2), (self.italic, 3), (self.underline, 4), (self.inverse, 7), (self.strike, 9)] {
            if on {
                code.push_str(&format!(";{n}"));
            }
        }
        for tint in [self.ink.map(|ink| ink.code(false)), self.ground.map(|ground| ground.code(true))].into_iter().flatten() {
            code.push(';');
            code.push_str(&tint);
        }
        code.push('m');
        code
    }

    /// The pen after the code between `\x1b[` and `m`.
    fn then(mut self, code: &str) -> Pen {
        let codes = numbers(code);
        let mut at = 0;
        while let Some(&n) = codes.get(at) {
            at += 1;
            match n {
                0 => self = Pen::default(),
                1 => self.bold = true,
                2 => self.dim = true,
                3 => self.italic = true,
                4 => self.underline = true,
                7 => self.inverse = true,
                9 => self.strike = true,
                22 => (self.bold, self.dim) = (false, false),
                23 => self.italic = false,
                24 => self.underline = false,
                27 => self.inverse = false,
                29 => self.strike = false,
                30..=37 => self.ink = Some(Tint::Named((n - 30) as u8)),
                90..=97 => self.ink = Some(Tint::Named((n - 82) as u8)),
                40..=47 => self.ground = Some(Tint::Named((n - 40) as u8)),
                100..=107 => self.ground = Some(Tint::Named((n - 92) as u8)),
                39 => self.ink = None,
                49 => self.ground = None,
                // 58 is the colour of an underline, which nobody sees here.
                38 | 48 | 58 => {
                    let mixed = codes.get(at) == Some(&2);
                    let needs = if mixed { 3 } else { 1 };
                    let values: Vec<u8> = codes.iter().skip(at + 1).take(needs).filter_map(|n| u8::try_from(*n).ok()).collect();
                    at += 1 + needs;
                    let tint = match values[..] {
                        [r, g, b] => Tint::Mixed([r, g, b]),
                        [one] if !mixed => Tint::Named(one),
                        _ => continue,
                    };
                    match n {
                        38 => self.ink = Some(tint),
                        48 => self.ground = Some(tint),
                        _ => {}
                    }
                }
                _ => {}
            }
        }
        self
    }
}

/// The numbers of a code of colours, one an entry. A colour written with
/// colons also names the space it is of, which is left out.
fn numbers(code: &str) -> Vec<u32> {
    let mut out = vec![];
    for part in code.split(';') {
        let mut parts: Vec<&str> = part.split(':').collect();
        if parts[0] == "4" && parts.len() > 1 {
            // An underline of some kind, or none.
            out.push(if parts[1] == "0" { 24 } else { 4 });
            continue;
        }
        if parts.get(1) == Some(&"2") && parts.len() > 5 {
            parts.remove(2);
        }
        out.extend(parts.iter().map(|n| if n.is_empty() { 0 } else { n.parse().unwrap_or(u32::MAX) }));
    }
    out
}

/// What begins a text for the terminal itself, as a title: OSC, DCS, SOS, PM
/// and APC.
fn opens(c: u8) -> bool {
    matches!(c, b']' | b'P' | b'X' | b'^' | b'_')
}

/// Without every code but those a line is made of: its colours, and the moves
/// within it. A line's end or a new code ends a text for the terminal that
/// never ends, and whatever is no part of a code ends that, so that something
/// broken never hides what comes after it. What is not whole yet at the end
/// stays, a text for the terminal as its first sign alone.
fn without_controls(raw: &str) -> Cow<'_, str> {
    let b = raw.as_bytes();
    let first = b.iter().position(|c| matches!(c, 0..=7 | 0x0b | 0x0c | 0x0e..=0x1f | 0x7f));
    let Some(first) = first else { return Cow::Borrowed(raw) };
    let mut out = String::with_capacity(raw.len());
    out.push_str(&raw[..first]);
    let (mut from, mut at) = (first, first);
    while at < b.len() {
        let (end, instead) = match b[at] {
            ESC => match code_at(b, at) {
                Some(found) => found,
                None => {
                    at += 1;
                    continue;
                }
            },
            0..=7 | 0x0b | 0x0c | 0x0e..=0x1a | 0x1c..=0x1f | 0x7f => (at + 1, String::new()),
            _ => {
                at += 1;
                continue;
            }
        };
        out.push_str(&raw[from..at]);
        out.push_str(&instead);
        (from, at) = (end, end);
    }
    out.push_str(&raw[from..]);
    Cow::Owned(out)
}

/// The code that begins at `at`: where it ends, and what stands in its place.
/// None where the rest of it may still come.
fn code_at(b: &[u8], at: usize) -> Option<(usize, String)> {
    let gone = |end: usize| Some((end, String::new()));
    let run = |from: usize, of: std::ops::RangeInclusive<u8>| from + b[from..].iter().take_while(|c| of.contains(c)).count();
    let printable = |c: u8| (b' '..=b'~').contains(&c);
    match b.get(at + 1).copied() {
        None => None,
        Some(kind) if opens(kind) => {
            // A whole picture may span lines.
            if kind == b'P'
                && let Some(end) = b[at + 2..].iter().position(|c| *c == ESC).map(|k| at + 2 + k)
                && b.get(end + 1) == Some(&b'\\')
            {
                return gone(end + 2);
            }
            let end = at + 2 + b[at + 2..].iter().take_while(|c| !matches!(**c, 7 | ESC | b'\n')).count();
            let begun = |more: &str| Some((b.len(), format!("\x1b{}{more}", char::from(kind))));
            match (b.get(end), b.get(end + 1)) {
                (None, _) => begun(""),
                (Some(7), _) => gone(end + 1),
                (Some(&ESC), None) => begun("\x1b"),
                (Some(&ESC), Some(b'\\')) => gone(end + 2),
                _ => gone(end),
            }
        }
        Some(b'[') => {
            let end = run(at + 2, b' '..=b'?');
            match b.get(end).copied() {
                Some(last @ b'@'..=b'~') => {
                    let says = std::str::from_utf8(&b[at + 2..end]).unwrap_or_default();
                    let digits = |s: &str| s.bytes().all(|c| c.is_ascii_digit());
                    let kept = match last {
                        b'm' => says.bytes().all(|c| c.is_ascii_digit() || matches!(c, b';' | b':')),
                        b'C' | b'D' | b'G' | b'K' => digits(says),
                        _ => false,
                    };
                    // All below is erased: of that a line knows its own end.
                    let instead = if kept { format!("\x1b[{says}{}", char::from(last)) } else if last == b'J' && matches!(says, "" | "0") { "\x1b[K".to_owned() } else { String::new() };
                    Some((end + 1, instead))
                }
                Some(_) => gone(end),
                None if end - (at + 2) >= LONGEST => gone(end),
                None => None,
            }
        }
        Some(kind) => {
            let end = run(at + 1, b' '..=b'/');
            match b.get(end).copied() {
                Some(b'0'..=b'~') if end > at + 1 => gone(end + 1),
                Some(c) if !printable(c) => gone(end),
                Some(_) => gone(at + 2),
                None if run(at + 1, b' '..=b'?') - (at + 1) >= LONGEST => gone(end),
                None => {
                    let _ = kind;
                    None
                }
            }
        }
    }
}

/// A code with more than this many signs before its last is broken.
const LONGEST: usize = 65;

/// Where a code that is not whole yet begins at the end of a text; the text's
/// end where none does.
fn unfinished(text: &str) -> usize {
    let b = text.as_bytes();
    let Some(last) = b.iter().rposition(|c| *c == ESC) else { return b.len() };
    if last + 1 == b.len() && last >= 2 && b[last - 2] == ESC && opens(b[last - 1]) {
        return last - 2;
    }
    let rest = &b[last + 1..];
    let open = match rest.first() {
        Some(b'[') => rest[1..].iter().all(|c| (b' '..=b'?').contains(c)),
        Some(kind) if opens(*kind) => rest.len() == 1,
        _ => rest.iter().all(|c| (b' '..=b'/').contains(c)),
    };
    if open { last } else { b.len() }
}

/// Whether a line of it is written over: a return that ends no line, a step
/// back, or a move or an erasure within the line.
fn moves(text: &str) -> bool {
    let b = text.as_bytes();
    b.iter().enumerate().any(|(k, c)| match c {
        b'\r' => b.get(k + 1) != Some(&b'\n'),
        8 => true,
        &ESC => !matches!(end_of(b, k), Some((_, b'm'))),
        _ => false,
    })
}

/// Where the code at `at` ends in a text that holds only whole ones, and its
/// last sign.
fn end_of(b: &[u8], at: usize) -> Option<(usize, u8)> {
    let end = at + 2 + b.get(at + 2..)?.iter().position(|c| (b'@'..=b'~').contains(c))?;
    Some((end + 1, b[end]))
}

/// The pen after all the colours of a text that begins with `pen`.
fn pen_after(text: &str, mut pen: Pen) -> Pen {
    let b = text.as_bytes();
    let mut at = 0;
    while let Some(k) = b[at..].iter().position(|c| *c == ESC).map(|k| at + k) {
        let Some((end, last)) = end_of(b, k) else { break };
        if last == b'm' {
            pen = pen.then(&text[k + 2..end - 1]);
        }
        at = end;
    }
    pen
}

/// A line that was written over, as it stands at last: its words, where its
/// cursor is, as the moves that bring it there from its end, and the pen.
struct Line {
    text: String,
    cursor: String,
    pen: Pen,
}

/// What stays of a line written over whose cursor is at its end: to erase
/// there changes nothing, and tells a tab that comes later that this line
/// moves.
const WRITTEN_OVER: &str = "\x1b[K";

/// Carries out what moves and erases within one line, so that what was
/// written later stands over what was there. It begins with `begins`.
fn fold(raw: &str, begins: Pen) -> Line {
    // Returns at its end may be the first half of a line's end: only what is
    // written after them makes it one that is written over.
    let line = raw.trim_end_matches('\r');
    if !moves(line) {
        return Line { text: line.to_owned(), cursor: String::new(), pen: pen_after(line, begins) };
    }
    let mut pen = begins;
    let mut cells: Vec<(char, Pen)> = vec![];
    let mut column = 0usize;
    let blank = (' ', Pen::default());
    let b = line.as_bytes();
    let mut at = 0;
    while at < b.len() {
        match b[at] {
            b'\r' => (column, at) = (0, at + 1),
            8 => (column, at) = (column.saturating_sub(1), at + 1),
            b'\t' => {
                column += TAB - column % TAB;
                // Blanks beyond the line's end keep the cursor on it.
                if cells.len() < column {
                    cells.resize(column, blank);
                }
                at += 1;
            }
            ESC => {
                let Some((end, last)) = end_of(b, at) else { break };
                let says = &line[at + 2..end - 1];
                at = end;
                let n = says.parse::<usize>().unwrap_or(if says.is_empty() { 0 } else { usize::MAX });
                let count = n.max(1);
                match last {
                    b'm' => pen = pen.then(says),
                    b'K' if says == "1" => {
                        let to = cells.len().min(column + 1);
                        cells[..to].fill(blank);
                    }
                    b'K' => cells.truncate(if n == 0 { column } else { 0 }),
                    _ => {
                        let to = match last {
                            b'G' => count - 1,
                            b'C' => column.saturating_add(count),
                            _ => column.saturating_sub(count),
                        };
                        column = to.min(cells.len().max(FARTHEST));
                    }
                }
            }
            _ => {
                let end = b[at..].iter().position(|c| matches!(c, b'\r' | 8 | b'\t' | &ESC)).map_or(b.len(), |k| at + k);
                if cells.len() < column {
                    cells.resize(column, blank);
                }
                for c in line[at..end].chars() {
                    if column < cells.len() {
                        cells[column] = (c, pen);
                    } else {
                        cells.push((c, pen));
                    }
                    column += 1;
                }
                at = end;
            }
        }
    }
    let mut text = String::with_capacity(line.len());
    let mut written = begins;
    for (c, own) in &cells {
        if *own != written {
            written = *own;
            text.push_str(&written.code());
        }
        text.push(*c);
    }
    if pen != written {
        text.push_str(&pen.code());
    }
    let cursor = match column.cmp(&cells.len()) {
        std::cmp::Ordering::Equal => WRITTEN_OVER.to_owned(),
        std::cmp::Ordering::Less if column == 0 => "\r".to_owned(),
        std::cmp::Ordering::Less => format!("\x1b[{}D", cells.len() - column),
        std::cmp::Ordering::Greater => format!("\x1b[{}C", column - cells.len()),
    };
    Line { text, cursor, pen }
}

/// The output of a program so far, as it is shown: its end, of which more
/// comes in pieces that may be cut anywhere. Only its last line can still
/// change, so that what is added costs no more than that line and itself.
#[derive(Debug, Clone)]
pub struct Printed {
    /// Its only codes are those of colours.
    text: String,
    /// Where the cursor is in a last line that was written over, and a code
    /// that is not whole yet.
    pending: String,
    /// The pen its last line begins with.
    pen: Pen,
    most: usize,
    left_out: usize,
}

impl Printed {
    /// None yet; of which at most `most` bytes are kept.
    pub fn new(most: usize) -> Printed {
        Printed { text: String::new(), pending: String::new(), pen: Pen::default(), most, left_out: 0 }
    }

    /// What a program printed, as it is shown.
    pub fn of(raw: &str) -> Printed {
        let mut printed = Printed::new(usize::MAX);
        printed.add(raw);
        printed
    }

    /// Its words, with the codes of their colours and no other.
    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn into_text(self) -> String {
        self.text
    }

    /// Its words and what of a move or of a code has come so far: what comes
    /// after this reads as it would after all that was printed.
    pub fn going_on(self) -> String {
        self.text + &self.pending
    }

    /// How many bytes of its words were left out at its beginning.
    pub fn left_out(&self) -> usize {
        self.left_out
    }

    pub fn add(&mut self, more: &str) {
        let settled = self.text.rfind('\n').map_or(0, |at| at + 1);
        // Only a tab asks whether the line was written over: for all else it
        // need not be gone through again.
        let over = self.pending.starts_with(WRITTEN_OVER) && !more.contains('\t');
        let kept = if over { &self.pending[WRITTEN_OVER.len()..] } else { &self.pending[..] };
        let mut raw = self.text.split_off(settled);
        raw.push_str(kept);
        raw.push_str(more);
        let told = without_controls(&raw);
        let whole = &told[..unfinished(&told)];
        let rest = &told[whole.len()..];
        if moves(whole) {
            let mut lines = whole.split('\n').peekable();
            let mut pending = String::new();
            while let Some(line) = lines.next() {
                let folded = fold(line, self.pen);
                self.text.push_str(&folded.text);
                if lines.peek().is_some() {
                    self.text.push('\n');
                    self.pen = folded.pen;
                } else {
                    pending = if line.ends_with('\r') { "\r".to_owned() } else { folded.cursor };
                }
            }
            pending.push_str(rest);
            self.pending = pending;
        } else {
            let lines = whole.rfind('\n').map_or(0, |at| at + 1);
            self.pen = pen_after(&whole[..lines], self.pen);
            self.pending = if over && lines == 0 { format!("{WRITTEN_OVER}{rest}") } else { rest.to_owned() };
            if whole.contains('\r') {
                self.text.push_str(&whole.replace("\r\n", "\n"));
            } else {
                self.text.push_str(whole);
            }
        }
        self.shorten();
    }

    /// Keeps the end, from the beginning of a line where one is near, in the
    /// colours that held there, and never from within a code. The code that
    /// puts those back counts as well: a window takes an output that is longer
    /// than what it is told of one for all there is, and copied that.
    fn shorten(&mut self) {
        let (mut start, mut pen, mut room) = (0, Pen::default(), self.most);
        let mut code = String::new();
        while self.text.len() - start + code.len() > self.most && start < self.text.len() {
            let from = std::mem::replace(&mut start, self.beginning(room));
            pen = pen_after(&self.text[from..start], pen);
            code = if pen == Pen::default() { String::new() } else { pen.code() };
            room = self.most.saturating_sub(code.len());
        }
        if start > 0 {
            self.left_out += plain(&self.text[..start]).len();
            self.text.replace_range(..start, &code);
        }
    }

    /// Where the last `room` bytes begin: at a line where one is near, else
    /// at a whole character that is in no code.
    fn beginning(&self, room: usize) -> usize {
        let b = self.text.as_bytes();
        let mut start = b.len().saturating_sub(room);
        let line = b[start.saturating_sub(1)..].iter().position(|c| *c == b'\n').map(|k| start.saturating_sub(1) + k);
        match line {
            Some(line) if line < start + room.div_ceil(4) => start = line + 1,
            _ => {
                if let Some(code) = b[..start].iter().rposition(|c| *c == ESC) {
                    let end = end_of(b, code).map_or(start, |(end, _)| end);
                    start = start.max(end);
                }
                while !self.text.is_char_boundary(start) {
                    start += 1;
                }
            }
        }
        start
    }
}

/// Without the colours: a text whose codes are all of colours.
fn plain(text: &str) -> Cow<'_, str> {
    if !text.contains('\x1b') {
        return Cow::Borrowed(text);
    }
    Cow::Owned(pieces(text, usize::MAX).into_iter().map(|(words, _)| words).collect())
}

/// What a step printed, without the line its agent puts before that of how
/// it ended, where the step's own line says so.
pub fn said(step: &J) -> &str {
    let out = step.str("out").unwrap_or_default();
    match step.num("exit").and_then(|exit| out.strip_prefix(&format!("Exit code {exit}"))) {
        Some("") => "",
        Some(rest) => rest.strip_prefix('\n').unwrap_or(out),
        None => out,
    }
}

/// What a program printed in letters alone, as it is copied, found and read
/// by an agent.
pub fn words(raw: &str) -> String {
    let printed = Printed::of(raw).into_text();
    match plain(&printed) {
        Cow::Owned(words) => words,
        Cow::Borrowed(_) => printed,
    }
}

/// What a program printed as it is shown, where that is not as it came:
/// most of it is.
pub fn settled(raw: &str) -> Option<String> {
    raw.bytes().any(|c| matches!(c, 0..=8 | 0x0b..=0x1f | 0x7f)).then(|| Printed::of(raw).into_text())
}

/// The pieces of what `Printed` tells, each with its look. After `most` of
/// them the rest is one, without a look.
pub fn pieces(text: &str, most: usize) -> Vec<(Cow<'_, str>, Pen)> {
    let b = text.as_bytes();
    let mut out = vec![];
    let mut pen = Pen::default();
    let mut from = 0;
    while let Some(at) = b[from..].iter().position(|c| *c == ESC).map(|k| from + k) {
        if at > from {
            out.push((Cow::Borrowed(&text[from..at]), pen));
        }
        let Some((end, _)) = end_of(b, at) else {
            from = b.len();
            break;
        };
        pen = pen.then(&text[at + 2..end - 1]);
        from = end;
        if out.len() >= most {
            let rest = plain(&text[from..]);
            if !rest.is_empty() {
                out.push((rest, Pen::default()));
            }
            return out;
        }
    }
    if from < text.len() {
        out.push((Cow::Borrowed(&text[from..]), pen));
    }
    out
}

/// The lines of what `Printed` tells, each in pieces with their looks: one
/// that holds none is empty.
pub fn lines(text: &str) -> Vec<Vec<(String, Pen)>> {
    let mut out = vec![vec![]];
    for (words, pen) in pieces(text, PIECES) {
        for (k, part) in words.split('\n').enumerate() {
            if k > 0 {
                out.push(vec![]);
            }
            if !part.is_empty() {
                out.last_mut().expect("the first is there").push((part.to_owned(), pen));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEPT: usize = 64 * 1024;

    const DARK: [[u8; 3]; 16] = [[1; 3], [0xf4, 0x70, 0x67], [2; 3], [3; 3], [4; 3], [5; 3], [6; 3], [7; 3], [8; 3], [9; 3], [10; 3], [11; 3], [12; 3], [13; 3], [14; 3], [15; 3]];

    fn feed<'a>(parts: impl IntoIterator<Item = &'a str>, most: usize) -> Printed {
        let mut printed = Printed::new(most);
        parts.into_iter().for_each(|part| printed.add(part));
        printed
    }

    /// Each is read whole, letter by letter, and cut in two at every place.
    #[test]
    fn output_shows_the_same_however_it_comes() {
        let cases = [
            ("progress bar", "[1/3]\r[2/3]\r[3/3] done\nnext", "[3/3] done\nnext"),
            ("bar that ends each frame with a return", "10%\r20%\r", "20%"),
            ("erased line", "installing\r\u{1b}[Kadded 3 packages\nold\u{1b}[2K\u{1b}[1Gnew", "added 3 packages\nnew"),
            ("stray return", "file.cpp\r|\nnext", "|ile.cpp\nnext"),
            ("trailing backspace", "[....]\u{8}\nnext", "[....]\nnext"),
            ("bar that moves within its line", "[   ] 1/2\u{1b}[8D=\u{1b}[4C2\u{1b}[2G==", "[== ] 2/2"),
            ("right-aligned status", "test\u{1b}[8Gok\u{1b}[2Cend", "test   ok  end"),
            ("tabbed status redraw", "lint:   FAIL\r\tPASS\tok", "lint:   PASS    ok"),
            ("spinner cleared at the end", "⠋ working\r\u{1b}[K", ""),
            ("spinner that backs up", "10%\u{8}\u{8}\u{8}20%\u{8}\u{8}\u{8}30%", "30%"),
            ("CRLF", "one\tfield\r\ntwo\tfield\r\r\n", "one\tfield\ntwo\tfield\n"),
            ("title, link and mode sequences", "a\u{1b}]0;title\u{7}b\u{1b}]8;;http://x\u{1b}\\c\u{1b}[?25l\u{1b}(Bd", "abcd"),
            ("title with a return inside", "a\u{1b}]0;x\ry\u{7}b", "ab"),
            ("unterminated title", "ok\u{1b}]0;title\nafter", "ok\nafter"),
            ("interrupted escape", "a\u{1b}[1;\u{1b}[32mb\u{1b}[0m", "a\u{1b}[32mb\u{1b}[0m"),
            ("redraw inside a cut-off escape", "50%\u{1b}[1\r\u{1b}]0;zsh\u{7}\u{1b}[K100%\n", "100%\n"),
            ("cursor movement between rows", "a: 10%\n\u{1b}[1A\u{1b}[2Ka: 90%\n", "a: 10%\na: 90%\n"),
        ];
        for (name, raw, shown) in cases {
            assert_eq!(feed([raw], KEPT).text(), shown, "{name}");
            let letters: Vec<String> = raw.chars().map(String::from).collect();
            assert_eq!(feed(letters.iter().map(String::as_str), KEPT).text(), shown, "{name}, letter by letter");
            for (cut, _) in raw.char_indices().skip(1) {
                assert_eq!(feed([&raw[..cut], &raw[cut..]], KEPT).text(), shown, "{name}, cut at {cut}");
            }
        }
    }

    #[test]
    fn a_colour_stays_once_where_the_text_that_set_it_is_written_over() {
        assert_eq!(feed(["\u{1b}[31mred\nstill\u{1b}[0m\rplain"], KEPT).text(), "\u{1b}[31mred\n\u{1b}[0mplain");
        let bar: Vec<String> = (0..50).map(|n| format!("\r\u{1b}[32m{n}%")).collect();
        assert_eq!(feed(bar.iter().map(String::as_str), KEPT).text(), "\u{1b}[0;32m49%");
        assert_eq!(feed(["\u{1b}[32m|\u{1b}[0m\u{8}"; 50], KEPT).text(), "\u{1b}[0;32m|\u{1b}[0m");
    }

    #[test]
    fn a_code_that_never_ends_is_not_kept() {
        let long = "x".repeat(200_000);
        let mut printed = feed(["a\u{1b}]1337;File=", &long], KEPT);
        assert!(printed.pending.len() < 10, "{}", printed.pending.len());
        printed.add("\u{7}b");
        assert_eq!(printed.text(), "ab");
        let printed = feed([format!("a\u{1b}[{}", "1".repeat(200_000)).as_str()], KEPT);
        assert_eq!((printed.text(), printed.pending.as_str()), ("a", ""));
    }

    #[test]
    fn the_end_that_is_kept_begins_with_a_line_and_never_within_a_code() {
        let lines: Vec<String> = (0..2_000).map(|n| format!("line {n}\n")).collect();
        let printed = feed(lines.iter().map(String::as_str), 1_000);
        assert!(printed.left_out() > 0 && printed.text().len() <= 1_000);
        assert_eq!(printed.left_out() + printed.text().len(), lines.concat().len());
        assert!(printed.text().starts_with("line ") && printed.text().ends_with("line 1999\n"), "{}", &printed.text()[..20]);
        assert_eq!(feed(["abcdefgh\nij\nklmnop"], 8).text(), "klmnop");
        assert_eq!(feed(["\u{1b}[31mred\n", "still red\n", "and here"], 16).text(), "\u{1b}[0;31mand here");
        // The colour put back can be longer than what went, and has its room.
        let mut cut = feed(["\u{1b}[31m!xxxxxxxx"], 13);
        assert_eq!((cut.text(), cut.left_out()), ("\u{1b}[0;31mxxxxxx", 3));
        cut.add("\r\u{1b}[Kok");
        assert!(cut.left_out() > 0);
        assert_eq!(feed(["\u{1b}[31;1;31;1;31;1mxxxxxxxx"], 17).left_out(), 0);
        for most in 40..400 {
            let lines: String = (0..30).map(|n| format!("\u{1b}[1;38;5;{n};48;2;200;{n};3mline {n}\n")).collect();
            for text in [lines, format!("\u{1b}[4;38;5;44m{}", "wide ".repeat(100)), format!("\u{1b}[36m{}", "ığ".repeat(200))] {
                let printed = feed([text.as_str()], most);
                assert!(printed.text().len() <= most && printed.text().len() + 60 > most && printed.text().starts_with("\u{1b}["), "{most}: {}", printed.text());
                assert_eq!(printed.left_out(), plain(&text).len() - plain(printed.text()).len());
            }
        }
        for most in 1..20 {
            let printed = feed(["aaaa\u{1b}[31mbbbb\u{1b}[0mcccc"], most);
            let words = plain(printed.text()).into_owned();
            assert!(words.trim_start_matches('a').trim_start_matches('b').chars().all(|c| c == 'c') && words.ends_with('c'), "{most}: {words}");
        }
        // Of letters of two bytes and more none is cut in two.
        for most in 1..12 {
            assert!(feed(["çığöşü", "ğğğ"], most).text().chars().all(|c| "çığöşü".contains(c)), "{most}");
        }
    }

    /// However it comes in pieces, long after its beginning was let go: what
    /// all of it at once gives.
    #[test]
    fn what_is_added_bit_by_bit_is_what_all_of_it_gives() {
        type Part = fn(usize) -> String;
        let kinds: [(&str, Part); 5] = [
            ("short lines", |n| format!("line {n}\n")),
            ("a colour left open across lines", |n| format!("\u{1b}[3{}mline {n}\n", n % 8)),
            ("redraws and split codes", |n| ["10%", "\r\u{1b}[3", "1m20%", "\r\n"][n % 4].to_owned()),
            ("lines longer than what is kept", |n| if n.is_multiple_of(40) { "z".repeat(300) } else { format!("{n}\n") }),
            ("one very large piece", |n| if n == 100 { "big\n".repeat(500) } else { format!("{n}\n") }),
        ];
        for (name, part) in kinds {
            let parts: Vec<String> = (0..400).map(part).collect();
            let bits = feed(parts.iter().map(String::as_str), 200);
            let all = Printed::of(&parts.concat());
            assert!(bits.text().len() <= 200 + 16, "{name}: {}", bits.text().len());
            let (bits, all) = (plain(bits.text()).into_owned(), plain(all.text()).into_owned());
            assert!(all.ends_with(&bits) && bits.len() > 100, "{name}: {bits:?}");
        }
    }

    #[test]
    fn letters_alone_lose_nothing_that_is_none() {
        let names = "0 Bo\u{9e}ena\n1 Anna\n2 c\u{9c}ur\n3 x";
        assert_eq!(words(names), names);
        assert_eq!(words("\u{1b}[1;32m   Compiling\u{1b}[0m orbit\r\n 10%\r100%\n"), "   Compiling orbit\n100%\n");
        assert_eq!((settled("one\ttwo\nçığ ✓"), settled("one\rtwo").as_deref(), settled("\u{1b}[?25l\u{1b}[1mone").as_deref()), (None, Some("two"), Some("\u{1b}[1mone")));
    }

    #[test]
    fn colours_are_read_however_they_are_written() {
        let looks = |text: &str| pieces(text, PIECES).into_iter().map(|(_, pen)| pen).collect::<Vec<_>>();
        assert_eq!(
            looks("\u{1b}[1;31ma\u{1b}[39mb\u{1b}[mc"),
            [Pen { bold: true, ink: Some(Tint::Named(1)), ..Pen::default() }, Pen { bold: true, ..Pen::default() }, Pen::default()]
        );
        let rgb: Vec<_> = looks("\u{1b}[38;5;196ma\u{1b}[38;2;1;2;3mb\u{1b}[38:2::12:34:56mc\u{1b}[38;5;244md\u{1b}[91me\u{1b}[31mf").into_iter().map(|pen| pen.ink.unwrap().rgb(&DARK)).collect();
        assert_eq!(rgb, [[255, 0, 0], [1, 2, 3], [12, 34, 56], [128, 128, 128], [9, 9, 9], [0xf4, 0x70, 0x67]]);
        // One that asks for what no colour is changes nothing.
        assert_eq!(looks("\u{1b}[32;38;5;999;1mx"), [Pen { bold: true, ink: Some(Tint::Named(2)), ..Pen::default() }]);
        assert_eq!(looks("\u{1b}[4:3mx\u{1b}[4:0my\u{1b}[7;9mz"), [Pen { underline: true, ..Pen::default() }, Pen::default(), Pen { inverse: true, strike: true, ..Pen::default() }]);
    }

    #[test]
    fn after_very_many_pieces_the_rest_is_one() {
        let printed = Printed::of(&"\u{1b}[31mx\u{1b}[32my".repeat(50));
        let read = pieces(printed.text(), 10);
        assert_eq!((read.len(), read.last().unwrap().1), (11, Pen::default()));
        assert_eq!(read.iter().map(|(words, _)| words.as_ref()).collect::<String>(), "xy".repeat(50));
        let lines = lines("a\u{1b}[31mb\nc\n\n\u{1b}[0md");
        assert_eq!(lines.iter().map(Vec::len).collect::<Vec<_>>(), [2, 1, 0, 1]);
        assert_eq!(lines[1], [("c".to_owned(), Pen { ink: Some(Tint::Named(1)), ..Pen::default() })]);
    }

    /// Output that nothing good prints, and very much of it, is read in a
    /// time in step with its length.
    #[test]
    fn hostile_output_is_read_in_a_moment() {
        for raw in ["\u{1b}[".repeat(100_000), "\u{1b}P".repeat(100_000), "\u{1b}]0;".repeat(60_000), "\r\u{1b}[K|".repeat(60_000), "\t\r".repeat(60_000), "\u{1b}[999999999Cx\r".repeat(20_000), "\u{8}".repeat(200_000), "\u{1b}[31mx".repeat(50_000)] {
            let began = crate::sys::worked();
            let printed = Printed::of(&raw);
            lines(printed.text());
            let took = crate::sys::worked() - began;
            assert!(took < std::time::Duration::from_millis(1500), "{:?}: {took:?}", &raw[..4]);
        }
    }
}
