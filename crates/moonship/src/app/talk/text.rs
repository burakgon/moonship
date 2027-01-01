//! Words of a chat laid out in lines: Markdown's blocks and spans, or plain
//! text, broken to a width in the fonts they are drawn in, and drawn. What
//! is laid out keeps, for each run of a line, where it was written, so that
//! a selection is copied as it was written.

use super::apart::{self, Callout};
use super::code;
use super::drawing::{self, Drawn, Press};
use super::footnotes;
use super::tables::Table;
use super::markdown::{self, ADDED, ASIDE, Align as Column, BOLD, Block, CODE, Flags, ITALIC, MARK, NOTE, SMALL, STRIKE, SUB, SUP, Span, UNDER};
use super::parts;
use crate::app::{
    card::{Paint, tint},
    files::syntax,
    glyphs::{Size, Style},
    icons::Icon,
    renderer::{Align, Mark},
    sidebar::Rect,
    theme::{Rgb, Theme},
};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

/// A color, named as the drawings name it, read from the theme when drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ink {
    Label,
    Secondary,
    Tertiary,
    Accent,
    Green,
    Red,
    Amber,
    Tone(syntax::Tone),
    /// What a remark is.
    Remark(Callout),
}

impl Ink {
    pub fn rgb(self, t: &Theme) -> Rgb {
        let c = &t.chrome;
        match self {
            Ink::Label => c.label,
            Ink::Secondary => c.secondary,
            Ink::Tertiary => c.tertiary,
            Ink::Accent => t.accent(),
            Ink::Green => c.status[3],
            Ink::Red => c.status[4],
            Ink::Amber => c.status[2],
            Ink::Tone(tone) => tone.ink(t),
            Ink::Remark(kind) => kind.rgb(t),
        }
    }
}

/// A run of one style on a line: where it starts, in points from the
/// line's start, its words, and where they were written: byte for byte from
/// `src` on, but a tab of a block of code, which is shown as four blanks.
#[derive(Debug, Clone)]
pub struct Run {
    pub x: f64,
    pub width: f64,
    pub text: String,
    pub style: Style,
    pub ink: Ink,
    pub code: bool,
    pub strike: bool,
    /// What else is drawn of how it looks: lowered or raised, underlined, on
    /// a ground of its own.
    pub looks: Flags,
    pub link: Option<String>,
    pub src: usize,
    /// The diagram or the formula drawn in place of its words, all of them
    /// or none: whatever is found or chosen in it is the whole.
    pub drawn: Option<Rc<Drawn>>,
}

/// A line of text: its top and height, in points from its block's top.
#[derive(Debug, Clone, Default)]
pub struct Line {
    pub x: f64,
    pub y: f64,
    pub height: f64,
    /// How much of its height is over the words and under them, for a
    /// formula higher than they are.
    pub over: f64,
    pub under: f64,
    pub runs: Vec<Run>,
    /// The table it is in that moves sideways, counted from 1; 0 if none.
    pub pan: u8,
    /// Whether it goes on from the line before, which was full: after how
    /// many blanks, which no line shows, or within a word after none.
    pub goes_on: Option<usize>,
}

/// What is drawn under or beside the lines.
#[derive(Debug, Clone)]
pub enum Deco {
    /// A box: a code block's, a table's line, a quote's bar.
    Fill { x: f64, y: f64, width: f64, height: f64, radius: f64, alpha: u8, ink: Ink, pan: u8 },
    /// A word that is no text of the message: a list's mark, a code
    /// block's language and its Copy.
    Word { x: f64, y: f64, width: f64, height: f64, text: String, style: Style, ink: Ink, align: Align },
    Check { x: f64, y: f64, ticked: bool },
    /// A Copy for the code block whose text it holds.
    Copy { x: f64, y: f64, width: f64, height: f64, text: String },
    /// The file a code block is of, which opens it.
    Named { x: f64, y: f64, width: f64, height: f64, path: String },
    /// What a word over or under a drawing does. Its icon alone where it is
    /// no wider than that.
    Does { x: f64, y: f64, width: f64, height: f64, press: Press },
    /// The Copy under a table, which offers it in every form.
    Table { x: f64, y: f64, width: f64, height: f64, table: Rc<Table> },
    /// What a press on a part of the text does, as an icon.
    Part { x: f64, y: f64, width: f64, height: f64, press: parts::Press },
    /// A sign that says what the words beside it are.
    Sign { x: f64, y: f64, side: f64, icon: Icon, ink: Ink },
    /// The card of a page its agent drew, with the width of the button at its
    /// end: what it says is how that page stands now (`visual`).
    Page { x: f64, y: f64, width: f64, height: f64, button: f64, shown: super::visual::Shown },
    /// Such a page in its place: its title from `y` on, with the button that
    /// opens it large at its end, and from `page` on the page itself, `high`
    /// points high (`in_place`). One that is `written` as code in the answer
    /// itself has no title, as its block has a head.
    Drawn { x: f64, y: f64, width: f64, button: f64, page: f64, high: f64, shown: super::visual::Shown, written: Option<Rc<str>> },
}

/// A table wider than its room, or code whose lines stay whole: where it is,
/// how wide it and its room are, in points, and whether it lies on the box of
/// a block of code.
#[derive(Debug, Clone, Copy)]
pub struct Pan {
    pub x: f64,
    pub y: f64,
    pub height: f64,
    pub width: f64,
    pub room: f64,
    pub boxed: bool,
}

impl Pan {
    pub fn most(&self) -> f64 {
        (self.width - self.room).max(0.)
    }
}

/// How far the table counted `pan` was moved sideways; what is in none is not.
pub fn moved_by(pan: u8, moved: &[f64]) -> f64 {
    usize::from(pan).checked_sub(1).and_then(|table| moved.get(table)).copied().unwrap_or(0.)
}

/// A row of a table: its cells stand beside each other, each with lines of
/// its own.
#[derive(Debug, Clone)]
pub struct Beside {
    pub y: f64,
    pub height: f64,
    /// As of its lines.
    pub pan: u8,
    /// Where each cell begins, and which lines are its.
    pub cells: Vec<(f64, std::ops::Range<usize>)>,
}

impl Beside {
    /// The lines of the cell at a width: of the last with words that begins
    /// before it, up to the middle of the room between two.
    fn lines_at(&self, x: f64) -> Option<std::ops::Range<usize>> {
        let mut cells = self.cells.iter().filter(|(_, lines)| !lines.is_empty());
        let first = cells.next()?;
        Some(cells.take_while(|(left, _)| x >= left - TABLE_GAP / 2.).last().unwrap_or(first).1.clone())
    }
}

/// Text laid out to a width.
#[derive(Debug, Clone, Default)]
pub struct Laid {
    pub lines: Vec<Line>,
    /// The rows of its tables, from the top.
    pub rows: Vec<Beside>,
    pub decos: Vec<Deco>,
    /// The tables wider than their room, which move sideways, and code whose
    /// lines stay whole.
    pub pans: Vec<Pan>,
    /// The heads of its blocks of code, from the top.
    pub heads: Vec<code::Head>,
    pub height: f64,
    /// The widest line, for what is as wide as its text.
    pub widest: f64,
    /// Only its size: its words were let go far from the view.
    pub stub: bool,
    /// Its diagrams and formulas, where they are drawn.
    pub drawings: drawing::Set,
    /// Of a plan that has notes or takes them, where its lines are and the
    /// room under them.
    pub plan: Option<Box<super::plan_lines::Lines>>,
    /// The files it names are links: no other code in it is one.
    pub told: bool,
    /// Of a change, what stands beside its lines.
    pub change: Option<Box<super::change::Beside>>,
    /// It is what the person wrote, on the ground of its bubble.
    pub said: bool,
    /// The pictures that stand in it, where each does; and the numbers of
    /// all that do, also in a part that is folded.
    pub shown: Vec<super::shown::Placed>,
    pub stands: Vec<usize>,
    /// The numbers of the films and sounds that stand in it, likewise.
    pub plays: Vec<usize>,
}

impl Laid {
    /// The colour of what it lies on.
    pub fn ground(&self, t: &Theme) -> Rgb {
        if self.said { super::view::blend(t.background, t.chrome.label, BUBBLE) } else { t.background }
    }

    /// How wide its room has to be for its lines to stay as they are, `most`
    /// points at most: the box of a block of code is wider than its lines,
    /// and has what is offered in its head beside each other.
    pub fn needs(&self, most: f64) -> f64 {
        let line = |line: &Line| match line.runs.last() {
            Some(run) if line.pan > 0 || run.drawn.as_ref().is_some_and(|drawn| drawn.alone()) => most,
            Some(run) if run.style == Style::Diff && !run.code => line.x + run.x + run.width + code::SIDE,
            Some(run) => line.x + run.x + run.width,
            None => 0.,
        };
        let deco = |deco: &Deco| match deco {
            Deco::Named { x, path, .. } => x + wide(Style::Note, path) + code::OFFERS,
            Deco::Table { x, width, .. } => x + width,
            _ => 0.,
        };
        let heads = self.heads.iter().map(|head| head.x + code::NARROWEST);
        self.lines.iter().map(line).chain(self.decos.iter().map(deco)).chain(heads).fold(0., f64::max).min(most)
    }

    /// The line a point is on, or the nearest to it, and how far along that
    /// line the point is. Over a table's row one height is of a line in every
    /// cell: it is a line of the cell the point is in. `moved` tells of each
    /// table how far it was moved sideways.
    pub fn line_at(&self, x: f64, y: f64, moved: &[f64]) -> Option<(usize, f64)> {
        let row = self.rows.get(self.rows.partition_point(|row| row.y + row.height <= y)).filter(|row| row.y <= y);
        let lines = row.and_then(|row| row.lines_at(self.within(row.pan, x, moved))).unwrap_or(0..self.lines.len());
        let at = lines.start + self.lines[lines.clone()].partition_point(|line| line.y + line.height <= y).min(lines.len().checked_sub(1)?);
        let line = &self.lines[at];
        Some((at, self.within(line.pan, x, moved) - line.x))
    }

    /// The words a point is on, if it is on any.
    pub fn run_at(&self, x: f64, y: f64, moved: &[f64]) -> Option<&Run> {
        let (at, along) = self.line_at(x, y, moved)?;
        let line = &self.lines[at];
        if y < line.y || y >= line.y + line.height || self.table(line.pan).is_some_and(|table| x < table.x || x > table.x + table.room) {
            return None;
        }
        let of = |more: f64| move |run: &&Run| along >= run.x - more && along <= run.x + run.width + more;
        let on = line.runs.iter().find(of(0.));
        // The name of a note is small: it is pressed beside it as well, but
        // for what leads somewhere itself.
        let note = || line.runs.iter().filter(|run| run.looks & NOTE != 0 && run.link.is_some()).find(of(BESIDE));
        on.filter(|run| run.link.is_some()).or_else(note).or(on)
    }

    /// Where a point across the text is in the table counted `pan`, never
    /// beyond what of that is in sight; in none it is where it is.
    fn within(&self, pan: u8, x: f64, moved: &[f64]) -> f64 {
        self.table(pan).map_or(x, |table| crate::between(x, table.x, table.x + table.room) + moved_by(pan, moved))
    }

    /// The table wider than its room that a line or a row counts as its own.
    fn table(&self, pan: u8) -> Option<&Pan> {
        self.pans.get(usize::from(pan).checked_sub(1)?)
    }

    /// Whether a text is so long that it folds: as it is written, for one
    /// must not fold as it is read, because a diagram in it was drawn; and
    /// where it is still higher than when it is folded.
    pub fn folds(&self, long: f64, folded: f64) -> bool {
        self.height - self.drawings.taller > long && self.height > folded
    }
}

/// How far beside the name of a note a press is still on it.
const BESIDE: f64 = 4.;

/// How wide words are, by style and size.
type Widths = HashMap<(Style, Size, Box<str>), f64>;

thread_local! {
    /// Measured once each.
    static WIDTHS: RefCell<Widths> = RefCell::default();
}

/// How wide `text` is in `style`, in points.
pub fn wide(style: Style, text: &str) -> f64 {
    if text.is_empty() {
        return 0.;
    }
    if text.len() > 64 {
        return style.wide(text);
    }
    WIDTHS.with_borrow_mut(|widths| {
        if widths.len() > 60_000 {
            widths.clear();
        }
        *widths.entry((style, Size::now(), text.into())).or_insert_with(|| style.wide(text))
    })
}

/// Text an agent asks to run or to touch, as it is: a line break, a
/// control character, a mark that turns the text's direction or is not
/// seen are shown by name, so that nothing is written to look like
/// something else. Line breaks still break the line, after their ␊.
pub fn as_is(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\n' => out.push_str("␊\n"),
            '\t' => out.push('␉'),
            '\u{7f}' => out.push('␡'),
            // ␀ to ␟, as the Control Pictures block names them.
            c if (c as u32) < 0x20 => out.push(char::from_u32(0x2400 + c as u32).unwrap_or('\u{fffd}')),
            '\u{80}'..='\u{9f}'
            | '\u{ad}'
            | '\u{61c}'
            | '\u{180e}'
            | '\u{200b}'..='\u{200f}'
            | '\u{2028}'..='\u{202e}'
            | '\u{2060}'..='\u{206f}'
            | '\u{feff}'
            | '\u{fff9}'..='\u{fffb}'
            | '\u{e0000}'..='\u{e007f}' => out.push_str(&format!("‹U+{:04X}›", c as u32)),
            c => out.push(c),
        }
    }
    out
}

/// The first character of `rest`, or all of the name that `as_is` gave one:
/// what no row ends in the middle of.
fn unit(rest: &str) -> &str {
    let name = rest.strip_prefix("‹U+").and_then(|code| {
        let digits = code.bytes().take(6).take_while(u8::is_ascii_hexdigit).count();
        (digits >= 4 && code[digits..].starts_with('›')).then_some("‹U+".len() + digits + '›'.len_utf8())
    });
    &rest[..name.or_else(|| Some(rest.chars().next()?.len_utf8())).unwrap_or(0)]
}

/// How wide a letter is in a style that has them all as wide.
fn cell(style: Style) -> Option<f64> {
    matches!(style, Style::Mono | Style::Printed | Style::PrintedStrong | Style::PrintedItalic | Style::Diff | Style::Code).then(|| wide(style, "0000000000") / 10.)
}

/// Code in rows at most `width` points wide, broken anywhere a row is
/// full; a row that goes on from the last starts two characters in.
pub fn wrap_code(text: &str, style: Style, width: f64) -> Vec<String> {
    let cell = cell(style);
    let wide = |text: &str| cell.filter(|_| text.is_ascii()).map_or_else(|| wide(style, text), |cell| cell * text.len() as f64);
    let indent = wide("  ");
    let mut rows = vec![];
    for line in text.split('\n') {
        let mut row = String::new();
        let mut used = 0.;
        let mut rest = line;
        // Whether it goes on from another, and has more than blanks.
        let (mut goes_on, mut says) = (false, false);
        while !rest.is_empty() {
            let unit = unit(rest);
            rest = &rest[unit.len()..];
            let w = wide(unit);
            if used + w > width && says {
                // After the row's last space, where that leaves it two
                // thirds full; else where it is full.
                let start = if goes_on { 2 } else { 0 };
                goes_on = true;
                let cut = row[start..].rfind(' ').map(|i| start + i + 1).filter(|&i| wide(&row[..i]) >= width * 2. / 3. && i < row.len());
                let tail = cut.map(|i| row.split_off(i)).unwrap_or_default();
                rows.push(std::mem::take(&mut row));
                says = !tail.trim().is_empty();
                row.push_str("  ");
                row.push_str(&tail);
                used = indent + wide(&tail);
            }
            row.push_str(unit);
            says |= !unit.trim().is_empty();
            used += w;
        }
        rows.push(row);
    }
    rows
}

/// A row of pieces, each in its colour.
pub type Pieces = Vec<(String, Ink)>;

/// A line of a file in rows at most `width` points wide, in the colours of
/// its kind, as `path` names it; a row that goes on starts two characters
/// in, and at a word where there is one near. What could look like
/// something else is named, as `as_is` does.
pub fn file_rows(line: &str, path: &str, style: Style, width: f64) -> Vec<Pieces> {
    let line = as_is(line).replace("␊\n", "␊");
    let mut toned: Vec<(&str, Ink)> = vec![];
    let lexed = syntax::lex(syntax::language(path), &line);
    if lexed.iter().map(|(r, _)| r.len()).sum::<usize>() == line.len() {
        for (range, tone) in lexed {
            toned.push((&line[range], Ink::Tone(tone)));
        }
    } else {
        toned.push((&line, Ink::Label));
    }
    wrap_pieces(toned, Ink::Label, style, width, usize::MAX)
}

/// A line of pieces, each with its look, in rows at most `width` points
/// wide, `most` of them: a row that goes on starts two characters in, which
/// look `plain`, and at a word where there is one near. A character named by
/// `as_is` is not broken.
pub fn wrap_pieces<'a, L: Copy + PartialEq>(pieces: impl IntoIterator<Item = (&'a str, L)>, plain: L, style: Style, width: f64, most: usize) -> Vec<Vec<(String, L)>> {
    let cell = cell(style);
    let wide = |text: &str| cell.filter(|_| text.is_ascii()).map_or_else(|| wide(style, text), |cell| cell * text.len() as f64);
    // The others are measured once each.
    let mut known: HashMap<&str, f64> = HashMap::new();
    let indent = wide("  ");
    let mut rows = vec![];
    let mut row: Vec<(String, L)> = vec![];
    let mut used = 0.;
    for (piece, look) in pieces {
        let mut rest = piece;
        while !rest.is_empty() {
            // Of letters that are all as wide, as many at once as have room:
            // a page or a packed script can be one line.
            let room = cell.map_or(0, |cell| ((width - used) / cell + 1e-6) as usize);
            let even = rest.bytes().take(room).take_while(u8::is_ascii).count();
            let unit = if even > 0 { &rest[..even] } else { unit(rest) };
            rest = &rest[unit.len()..];
            let w = if unit.is_ascii() { wide(unit) } else { *known.entry(unit).or_insert_with(|| wide(unit)) };
            if even == 0 && used + w > width && used > indent + 0.1 {
                let word = last_word(&mut row, if rows.is_empty() { 0 } else { 2 }, wide, width);
                rows.push(std::mem::take(&mut row));
                if rows.len() == most {
                    return rows;
                }
                row.push(("  ".to_owned(), plain));
                used = indent + word.iter().map(|(text, _)| wide(text)).sum::<f64>();
                row.extend(word);
            }
            match row.last_mut() {
                Some((text, last)) if *last == look => text.push_str(unit),
                _ => row.push((unit.to_owned(), look)),
            }
            used += w;
        }
    }
    rows.push(row);
    rows
}

/// Takes off what stands after the row's last space, where that leaves it
/// two thirds full. `from` is where the row's own words begin.
fn last_word<L: Copy>(row: &mut Vec<(String, L)>, from: usize, wide: impl Fn(&str) -> f64, width: f64) -> Vec<(String, L)> {
    let whole: String = row.iter().map(|(text, _)| text.as_str()).collect();
    let cut = whole[from..].rfind(' ').map(|at| from + at + 1).filter(|&at| at < whole.len() && wide(&whole[..at]) >= width * 2. / 3.);
    let Some(cut) = cut else { return vec![] };
    let (mut word, mut at) = (vec![], 0);
    row.retain_mut(|(text, look)| {
        let start = at;
        at += text.len();
        if at > cut {
            word.push((text.split_off(cut.saturating_sub(start)), *look));
        }
        !text.is_empty()
    });
    word
}

/// A row of what is asked to run, in colours: the names `as_is` gives
/// stand out, a line's end is quiet.
pub fn named_pieces(row: &str) -> Pieces {
    let mut pieces: Pieces = vec![];
    let mut push = |text: &str, ink: Ink| match pieces.last_mut() {
        Some((last, i)) if *i == ink => last.push_str(text),
        _ => pieces.push((text.to_owned(), ink)),
    };
    let mut rest = row;
    while !rest.is_empty() {
        let unit = unit(rest);
        let mut letters = unit.chars();
        let ink = match (letters.next(), letters.next()) {
            (_, Some(_)) => Ink::Amber,
            (Some('\u{2400}'..='\u{2426}'), _) => Ink::Tertiary,
            _ => Ink::Label,
        };
        push(unit, ink);
        rest = &rest[unit.len()..];
    }
    pieces
}

/// Draws a row of pieces from `x`, in `r`'s height, clipped at its end.
pub fn paint_pieces(p: &mut Paint<'_, '_>, t: &Theme, pieces: &Pieces, style: Style, r: Rect) {
    let mut x = r.x;
    for (text, ink) in pieces {
        let w = (wide(style, text) * p.scale).round() as i32;
        if x >= r.x + r.width {
            break;
        }
        p.text(Rect { x, width: (w + 2).min(r.x + r.width - x), ..r }, text, style, Align::Start, ink.rgb(t));
        x += w;
    }
}

/// Words in lines at most `width` points wide; a word wider than a line
/// is broken where the line is full.
pub fn wrap_words(text: &str, style: Style, width: f64) -> Vec<String> {
    let space = wide(style, " ");
    let mut lines = vec![];
    for para in text.split('\n') {
        let mut line = String::new();
        let mut used = 0.;
        for word in para.split(' ') {
            let w = wide(style, word);
            if !line.is_empty() && used + space + w > width {
                lines.push(std::mem::take(&mut line));
                used = 0.;
            }
            if w > width {
                for c in word.chars() {
                    let mut buf = [0u8; 4];
                    let cw = wide(style, c.encode_utf8(&mut buf));
                    if used + cw > width && !line.is_empty() {
                        lines.push(std::mem::take(&mut line));
                        used = 0.;
                    }
                    line.push(c);
                    used += cw;
                }
                continue;
            }
            if !line.is_empty() {
                line.push(' ');
                used += space;
            }
            line.push_str(word);
            used += w;
        }
        lines.push(line);
    }
    lines
}

/// The style of a span's flags in a paragraph of `base`.
fn style_of(flags: Flags, base: Style) -> Style {
    if flags & CODE != 0 {
        return Style::Diff;
    }
    if flags & (SUB | SUP | NOTE) != 0 {
        return Style::Age;
    }
    if flags & SMALL != 0 {
        return Style::Note;
    }
    match (base, flags & BOLD != 0, flags & ITALIC != 0) {
        (Style::Body, true, true) => Style::StrongItalic,
        (Style::Body, true, false) => Style::Strong,
        (Style::Body, false, true) => Style::Italic,
        (Style::Cell, true, _) => Style::CellHead,
        (s, _, _) => s,
    }
}

/// A piece of text that is not broken: a word and the space after it, in
/// one style.
struct Atom<'a> {
    text: &'a str,
    span: &'a Span,
    /// Its byte in the span's text.
    from: usize,
    style: Style,
    /// A line break comes after it.
    breaks: bool,
}

/// How wide a part of a span is: a formula drawn is as wide as it is drawn.
fn wide_of(span: &Span, text: &str, style: Style) -> f64 {
    span.drawn.as_ref().map_or_else(|| wide(style, text), |drawn| drawn.width)
}

/// The same, or more than the room where it does not fit: see [`beginning`].
fn wide_in(span: &Span, text: &str, style: Style, room: f64) -> f64 {
    span.drawn.as_ref().map_or_else(|| wide(style, beginning(text, style, room)), |drawn| drawn.width)
}

/// As much of a text as it takes to say whether it fits: all of it, or a
/// beginning that is wider than the room. What a server answered is one word
/// of thousands of lines, and where all that was left of it was measured for
/// each of them, 64 KB of it held the window up for some ten seconds.
pub(super) fn beginning(text: &str, style: Style, room: f64) -> &str {
    let mut letters = 128;
    loop {
        let Some((end, _)) = text.char_indices().nth(letters) else { return text };
        if wide(style, &text[..end]) > room {
            return &text[..end];
        }
        letters *= 4;
    }
}

fn atoms<'a>(spans: &'a [Span], base: Style) -> Vec<Atom<'a>> {
    let mut out = vec![];
    for span in spans {
        let style = style_of(span.style, base);
        let text = span.text.as_str();
        if span.drawn.is_some() {
            out.push(Atom { text, span, from: 0, style, breaks: false });
            continue;
        }
        let mut start = 0;
        let mut chars = text.char_indices().peekable();
        while let Some((i, c)) = chars.next() {
            let next = chars.peek().map_or(text.len(), |p| p.0);
            if c == '\n' {
                out.push(Atom { text: &text[start..i], span, from: start, style, breaks: true });
                start = next;
            } else if c.is_whitespace() && chars.peek().is_none_or(|p| !p.1.is_whitespace()) {
                out.push(Atom { text: &text[start..next], span, from: start, style, breaks: false });
                start = next;
            }
        }
        if start < text.len() {
            out.push(Atom { text: &text[start..], span, from: start, style, breaks: false });
        }
    }
    out
}

/// What a paragraph's runs are drawn in.
#[derive(Debug, Clone, Copy)]
pub struct Look {
    pub style: Style,
    /// How high its lines are where the person chose no other height.
    pub line: f64,
    pub ink: Ink,
}

impl Look {
    fn high(self) -> f64 {
        high(self.line)
    }
}

/// How high a line of words is that is usually so many points high: higher
/// or lower as the chats' lines are.
pub fn high(line: f64) -> f64 {
    (line * Size::now().lines().0 * 2.).round() / 2.
}

/// The same of a line of code, and of one that a command printed, which grow
/// with the size of those letters too.
pub fn high_code(line: f64) -> f64 {
    (line * Size::now().lines().1 * 2.).round() / 2.
}

pub const BODY: Look = Look { style: Style::Body, line: 22., ink: Ink::Label };
/// What the person wrote, in its bubble, and how much of the words' colour
/// the ground of that has.
pub const SAID: Look = Look { style: Style::Body, line: 21., ink: Ink::Label };
pub const BUBBLE: u8 = 0x14;
pub const THOUGHT: Look = Look { style: Style::Quiet, line: 20., ink: Ink::Secondary };

/// Room a code span keeps each side of its words, in points.
pub(super) const CODE_PAD: f64 = 5.;

/// Breaks spans into lines `room` points wide, from `top`; the lines.
pub fn paragraph(spans: &[Span], look: Look, room: f64, x: f64, top: f64, out: &mut Vec<Line>) -> f64 {
    let high = look.high();
    let mut line = Line { x, y: top, height: high, ..Line::default() };
    let mut at = 0.;
    let mut y = top;
    let room = room.max(24.);
    let mut was_code = false;
    // How many blanks were left out at its end, for the next to go on after.
    let finish = |line: &mut Line, out: &mut Vec<Line>, y: &mut f64| {
        // Spaces at a line's end take no room.
        let mut blanks = 0;
        if let Some(last) = line.runs.last_mut() {
            let kept = last.text.trim_end().len();
            if kept < last.text.len() && !last.code {
                let gone = wide(last.style, &last.text[kept..]);
                blanks = last.text[kept..].chars().count();
                last.text.truncate(kept);
                last.width -= gone;
            }
        }
        *y += line.height;
        out.push(std::mem::take(line));
        blanks
    };
    let atoms = atoms(spans, look.style);
    // How wide the word is that a piece is of, and the piece after it.
    let (mut word, mut ends) = (0., 0);
    for (k, atom) in atoms.iter().enumerate() {
        let code = atom.span.style & CODE != 0;
        // A code span keeps its room each side from the words around it.
        let pad = if code != was_code && (code || at > 0.) { CODE_PAD } else { 0. };
        let bare = atom.text.trim_end();
        let mut needs = pad + wide_in(atom.span, bare, atom.style, room) + if code { CODE_PAD } else { 0. };
        // What no blank parts from it stays on its line, as a comma after a
        // word in bold or a formula. A word wider than a line goes on in the
        // next one wherever that is full.
        let begins = k >= ends;
        if begins {
            let pieces;
            (word, pieces) = joined(&atoms[k..], needs, room);
            ends = k + pieces;
        }
        let one = word <= room - CODE_PAD;
        if at > 0. && (begins || !one) && at + if one { word } else { needs } > room {
            let blanks = finish(&mut line, out, &mut y);
            line = Line { x, y, height: high, goes_on: Some(blanks), ..Line::default() };
            at = 0.;
        }
        let mut text = atom.text;
        let mut from = atom.from;
        let mut first_pad = if at == 0. && code { CODE_PAD } else { pad };
        // A word longer than a whole line is broken where it must be.
        while needs > room && !text.is_empty() && atom.span.drawn.is_none() {
            let fits = cut(text, atom.style, room - first_pad - if code { CODE_PAD } else { 0. });
            add(&mut line, &mut at, atom.span, &text[..fits], from, atom.style, look, first_pad);
            let blanks = finish(&mut line, out, &mut y);
            line = Line { x, y, height: high, goes_on: Some(blanks), ..Line::default() };
            at = 0.;
            from += fits;
            text = &text[fits..];
            first_pad = if code { CODE_PAD } else { 0. };
            needs = first_pad + wide_in(atom.span, text.trim_end(), atom.style, room) + if code { CODE_PAD } else { 0. };
        }
        if !text.is_empty() {
            add(&mut line, &mut at, atom.span, text, from, atom.style, look, first_pad);
        }
        was_code = code;
        if atom.breaks {
            finish(&mut line, out, &mut y);
            line = Line { x, y, height: high, ..Line::default() };
            at = 0.;
            was_code = false;
        }
    }
    if !line.runs.is_empty() || out.last().is_none_or(|l| l.y < top) {
        finish(&mut line, out, &mut y);
    }
    y - top
}

/// How wide the first of these pieces is, `first` alone, with those after it
/// that no blank parts from it, and how many they are; no further than what is
/// wider than the room.
fn joined(atoms: &[Atom], first: f64, room: f64) -> (f64, usize) {
    let (mut width, mut n) = (first, 1);
    while width <= room
        && !atoms[n - 1].breaks
        && !atoms[n - 1].text.ends_with(char::is_whitespace)
        && let Some(next) = atoms.get(n)
    {
        let [before, code] = [&atoms[n - 1], next].map(|atom| atom.span.style & CODE != 0);
        width += wide_in(next.span, next.text.trim_end(), next.style, room) + if code && !before { 2. * CODE_PAD } else { 0. };
        n += 1;
    }
    (width, n)
}

/// A folder in one line. Where it is too long its middle goes: its own name
/// at the end stays whole, and with it as many of the folders before as leave
/// room for where it begins. What is left is measured as it stands there:
/// signs side by side are not as wide as the sum of them.
pub fn folder(path: &str, style: Style, room: f64) -> String {
    if wide(style, path) <= room {
        return path.to_owned();
    }
    let said = |start: usize, from: usize| format!("{}…{}", &path[..start], &path[from..]);
    let fits = |start: usize, from: usize| wide(style, &said(start, from)) <= room;
    let ends = path.trim_end_matches('/').rmatch_indices('/').map(|(at, _)| at);
    let own = ends.clone().next().unwrap_or(0);
    let from = ends.take_while(|&at| wide(style, &path[at..]) <= room * 0.6).last().unwrap_or(own);
    if from > 0 && fits(0, from) {
        let left = room - wide(style, "…") - wide(style, &path[from..]);
        let mut start = if left > 0. { cut(&path[..from], style, left) } else { 0 };
        while start > 0 && !fits(start, from) {
            start = path[..start].char_indices().last().map_or(0, |(at, _)| at);
        }
        return said(start, from);
    }
    // Its name alone is wider than the line: the end of that.
    let rest: Vec<usize> = path.char_indices().map(|(at, _)| at).chain([path.len()]).collect();
    said(0, rest[rest.partition_point(|&at| !fits(0, at)).min(rest.len() - 1)])
}

/// How many bytes of `text` fit in `room` points, at least one character.
pub(super) fn cut(text: &str, style: Style, room: f64) -> usize {
    let text = beginning(text, style, room);
    let ends: Vec<usize> = text.char_indices().skip(1).map(|(i, _)| i).chain([text.len()]).collect();
    let fits = ends.partition_point(|&end| wide(style, &text[..end]) <= room);
    ends[fits.saturating_sub(1).min(ends.len() - 1)].max(text.chars().next().map_or(0, char::len_utf8))
}

#[allow(clippy::too_many_arguments)]
fn add(line: &mut Line, at: &mut f64, span: &Span, text: &str, from: usize, style: Style, look: Look, pad: f64) {
    let code = span.style & CODE != 0;
    let strike = span.style & STRIKE != 0;
    let looks = span.style & (UNDER | SUB | SUP | MARK | NOTE | ADDED);
    let ink = match span.link {
        Some(_) => Ink::Accent,
        None if span.style & ASIDE != 0 => Ink::Secondary,
        None => look.ink,
    };
    *at += pad;
    let width = wide_of(span, text, style);
    let src = span.src + from;
    if let Some(drawn) = &span.drawn {
        let (over, under) = drawn.beyond(look.style, look.high());
        (line.over, line.under) = (line.over.max(over), line.under.max(under));
        line.height = look.high() + line.over + line.under;
    }
    match line.runs.last_mut() {
        Some(last)
            if span.drawn.is_none() && last.drawn.is_none() && last.style == style && last.code == code && last.strike == strike && last.looks == looks && last.link == span.link && last.ink == ink && pad == 0. && last.src + last.text.len() == src =>
        {
            last.text.push_str(text);
            last.width += width;
        }
        _ => line.runs.push(Run { x: *at, width, text: text.to_owned(), style, ink, code, strike, looks, link: span.link.clone(), src, drawn: span.drawn.clone() }),
    }
    *at += width;
}

/// Plain text as one paragraph of spans, its lines kept.
pub fn plain(text: &str) -> Vec<Span> {
    if text.is_empty() {
        return vec![];
    }
    vec![Span { text: text.to_owned(), end: text.len(), ..Span::default() }]
}

/// Space above a block, after another.
fn gap(block: &Block) -> f64 {
    match block {
        Block::Heading(..) => 16.,
        Block::Code { .. } | Block::Formula { .. } | Block::Table { .. } | Block::Quote(..) | Block::Callout { .. } | Block::Folded { .. } => 10.,
        Block::Rule => 12.,
        _ => 10.,
    }
}

/// A message's Markdown, laid out `room` points wide, its diagrams and
/// formulas as text.
pub fn blocks(blocks: &[Block], room: f64, ink: Ink) -> Laid {
    with(blocks, room, ink, drawing::Set::default())
}

/// The same, its diagrams and formulas drawn as `drawings` says.
pub fn with(blocks: &[Block], room: f64, ink: Ink, drawings: drawing::Set) -> Laid {
    let mut laid = Laid { drawings, ..Laid::default() };
    more(&mut laid, false, blocks, room, ink);
    laid
}

/// Lays `blocks` out under what is laid out already: `after` other blocks, or
/// as the first.
pub fn more(laid: &mut Laid, after: bool, blocks: &[Block], room: f64, ink: Ink) {
    let before = laid.lines.len();
    let mut y = laid.height + blocks.first().filter(|_| after).map_or(0., gap);
    put(blocks, room, 0., &mut y, ink, laid);
    laid.height = y;
    laid.widest = laid.lines[before..].iter().map(|l| l.x + l.runs.last().map_or(0., |r| r.x + r.width)).fold(laid.widest, f64::max);
}

pub(super) fn put(blocks: &[Block], room: f64, x: f64, y: &mut f64, ink: Ink, laid: &mut Laid) {
    for (n, block) in blocks.iter().enumerate() {
        if n > 0 {
            *y += gap(block);
        }
        let body = Look { ink, ..if laid.said { SAID } else { BODY } };
        match block {
            Block::Paragraph(spans) => *y += paragraph(&laid.drawings.spans(spans, body, room), body, room, x, *y, &mut laid.lines),
            Block::Heading(level, spans) => {
                let (style, line) = match level {
                    // One's own words are of one size.
                    _ if laid.said => (Style::Strong, body.line),
                    1 => (Style::Dialog, 24.),
                    2 => (Style::Headline, 22.),
                    _ => (Style::Strong, 22.),
                };
                let look = Look { style, line, ink };
                *y += paragraph(&laid.drawings.spans(spans, look, room), look, room, x, *y, &mut laid.lines);
            }
            Block::Code { lang, text, lines, name, open, closed } => {
                let fence = code::Fence { lang, name, text, starts: lines, closed: *closed };
                let code = |beside: code::Beside<'_>, y: &mut f64, laid: &mut Laid| code::block(&fence, beside, (room, x, ink), y, laid);
                match laid.drawings.fence(lang, *open) {
                    Some(what) => drawing::fence(what, text, lines, (room, x, ink), y, laid, &code),
                    None => code(code::Beside::default(), y, laid),
                }
            }
            Block::Formula { text, written } => drawing::formula(text, written, (room, x, ink), y, laid),
            Block::Quote(inner) => {
                let top = *y;
                put(inner, room - 15.5, x + 15.5, y, Ink::Secondary, laid);
                laid.decos.push(Deco::Fill { x, y: top, width: 2.5, height: *y - top, radius: 1., alpha: 0xff, ink: Ink::Tertiary, pan: 0 });
            }
            Block::Callout { kind, blocks } => apart::lay_callout(*kind, blocks, (room, x, ink), y, laid),
            Block::Folded { at, title, blocks, open } => apart::lay_folded((*at, title, blocks, *open), (room, x, ink), y, laid),
            Block::Notes(notes) => footnotes::lay(notes, (room, x), y, laid),
            Block::List { ordered, start, items } => {
                // As it was typed, where it is not the usual one.
                let sign = |k: usize, item: &markdown::Item| match (item.mark.as_str(), *ordered) {
                    ("", true) => format!("{}.", u64::from(*start) + k as u64),
                    ("", false) => "•".to_owned(),
                    (typed, _) => typed.to_owned(),
                };
                // The words begin after the widest number, one of the last ten.
                let numbers = items.iter().enumerate().filter(|(k, item)| *ordered && (k + 10 >= items.len() || !item.mark.is_empty()));
                let mark = numbers.map(|(k, item)| wide(Style::Body, &sign(k, item)).ceil()).fold(15., f64::max) + 7.;
                for (k, item) in items.iter().enumerate() {
                    if k > 0 {
                        *y += 3.;
                    }
                    let top = *y;
                    match item.check {
                        Some(ticked) => laid.decos.push(Deco::Check { x: x + 2., y: top + (body.high() - 16.) / 2., ticked }),
                        None => {
                            // A number has room to spare on its left: in
                            // whole pixels its own can come out narrower
                            // than it is.
                            let (spare, align) = if *ordered { (2., Align::End) } else { (0., Align::Center) };
                            laid.decos.push(Deco::Word { x: x - spare, y: top, width: mark - 7. + spare, height: body.high(), text: sign(k, item), style: Style::Body, ink: Ink::Secondary, align });
                        }
                    }
                    let before = laid.lines.len();
                    put(&item.blocks, room - mark, x + mark, y, ink, laid);
                    if laid.lines.len() == before {
                        *y += body.high();
                    }
                }
            }
            Block::Rule => {
                laid.decos.push(Deco::Fill { x, y: *y + 6., width: room, height: 1., radius: 0., alpha: 0xff, ink: Ink::Tertiary, pan: 0 });
                *y += 13.;
            }
            Block::Table { align, head, rows } => table(align, head, rows, room, x, y, ink, laid),
            Block::Page(shown) => super::visual::put(shown, (room, x, ink), y, laid),
            Block::Pictures(all) => super::shown::put(all, (room, x, ink), y, laid),
        }
    }
}

/// The name a fence's language is shown by.
pub(crate) fn language_name(lang: &str) -> String {
    match lang.to_ascii_lowercase().as_str() {
        "" => "Code".into(),
        "rs" | "rust" => "Rust".into(),
        "sh" | "bash" | "shell" | "zsh" | "console" => "Shell".into(),
        "py" | "python" => "Python".into(),
        "js" | "javascript" => "JavaScript".into(),
        "ts" | "typescript" => "TypeScript".into(),
        "tsx" => "TSX".into(),
        "swift" => "Swift".into(),
        "kt" | "kotlin" => "Kotlin".into(),
        "go" => "Go".into(),
        "json" => "JSON".into(),
        "yaml" | "yml" => "YAML".into(),
        "toml" => "TOML".into(),
        "md" | "markdown" => "Markdown".into(),
        "diff" | "patch" => "Diff".into(),
        "html" => "HTML".into(),
        "css" => "CSS".into(),
        "sql" => "SQL".into(),
        "mermaid" => "Mermaid".into(),
        "text" | "txt" | "plaintext" => "Text".into(),
        "jsx" => "JSX".into(),
        "java" => "Java".into(),
        "c" => "C".into(),
        "cpp" | "c++" => "C++".into(),
        "cs" | "csharp" => "C#".into(),
        "rb" | "ruby" => "Ruby".into(),
        "php" => "PHP".into(),
        "xml" => "XML".into(),
        "powershell" | "pwsh" => "PowerShell".into(),
        "dockerfile" => "Dockerfile".into(),
        _ => lang.to_owned(),
    }
}

pub(crate) fn extension(lang: &str) -> &str {
    match lang.to_ascii_lowercase().as_str() {
        "rust" => "rs",
        "python" => "py",
        "javascript" => "js",
        "typescript" => "ts",
        "bash" | "shell" | "zsh" | "console" => "sh",
        "kotlin" => "kt",
        "yml" => "yaml",
        _ => lang,
    }
}

/// The longest a word keeps a table's column from being narrower, in
/// points.
const WORD_MOST: f64 = 220.;

/// A table: no column narrower than its longest word, up to `WORD_MOST`;
/// what is left goes to the columns by the length of their text. One that
/// needs more than the room moves sideways alone, as `pans` tells.
#[allow(clippy::too_many_arguments)]
fn table(align: &[Column], head: &[Vec<Span>], rows: &[Vec<Vec<Span>>], room: f64, x: f64, y: &mut f64, ink: Ink, laid: &mut Laid) {
    let columns = head.len().max(1);
    let gap = TABLE_GAP;
    let look = Look { style: Style::Cell, line: 20., ink };
    let set = laid.drawings.cells(head, rows, look, room);
    let (head, rows) = set.as_ref().map_or((head, rows), |(head, rows)| (&head[..], &rows[..]));
    let cells = |c: usize| std::iter::once((head.get(c), true)).chain(rows.iter().map(move |r| (r.get(c), false))).filter_map(|(cell, h)| Some((cell?, h)));
    let style = |s: &Span, head: bool| style_of(s.style | if head { BOLD } else { 0 }, Style::Cell);
    // A word of code has its own room on both sides.
    let room_of = |s: &Span| if s.style & CODE != 0 { 2. * CODE_PAD } else { 0. };
    let natural: Vec<f64> = (0..columns)
        .map(|c| {
            // The longest of a cell's lines.
            let wide = |(cell, h): (&Vec<Span>, bool)| {
                let (mut most, mut line) = (0f64, 0.);
                for s in cell {
                    for (k, part) in s.text.split('\n').enumerate() {
                        if k > 0 {
                            (most, line) = (most.max(line), 0.);
                        }
                        line += if part.is_empty() && s.drawn.is_none() { 0. } else { wide_of(s, part, style(s, h)) + room_of(s) };
                    }
                }
                most.max(line)
            };
            cells(c).map(wide).fold(24., f64::max)
        })
        .collect();
    let words: Vec<f64> = (0..columns)
        .map(|c| {
            cells(c)
                .flat_map(|(cell, h)| cell.iter().filter(|s| s.drawn.is_none()).flat_map(move |s| s.text.split_whitespace().map(move |w| wide(style(s, h), w) + room_of(s))))
                .fold(24., f64::max)
                .min(WORD_MOST)
        })
        // A formula is as wide as it is.
        .zip((0..columns).map(|c| cells(c).flat_map(|(cell, _)| cell).filter_map(|s| s.drawn.as_ref()).map(|drawn| drawn.width).fold(0., f64::max)))
        .map(|(word, formula): (f64, f64)| word.max(formula))
        .collect();
    let gaps = gap * (columns - 1) as f64;
    let free = room - gaps;
    let least: f64 = words.iter().sum();
    let widths: Vec<f64> = if natural.iter().sum::<f64>() <= free {
        natural.clone()
    } else if least >= free {
        words.clone()
    } else {
        // What is left over goes by the length of the text a column has
        // beyond its longest word.
        let more: f64 = natural.iter().zip(&words).map(|(n, w)| (n - w).max(0.)).sum::<f64>().max(1.);
        natural.iter().zip(&words).map(|(n, w)| (w + (free - least) * (n - w).max(0.) / more).min(n.max(*w))).collect()
    };
    let total = widths.iter().sum::<f64>() + gaps;
    let pan = if total > room + 0.5 {
        laid.pans.push(Pan { x, y: *y, height: 0., width: total, room, boxed: false });
        laid.pans.len() as u8
    } else {
        0
    };
    let row_of = |cells: &[Vec<Span>], strong: bool, y: &mut f64, laid: &mut Laid| {
        let top = *y;
        let mut placed = vec![];
        let mut beside = vec![];
        let mut at = x;
        for (c, width) in widths.iter().enumerate() {
            let spans: Vec<Span> = cells
                .get(c)
                .cloned()
                .unwrap_or_default()
                .into_iter()
                .map(|mut s| {
                    if strong {
                        s.style |= BOLD;
                    }
                    s
                })
                .collect();
            let start = laid.lines.len();
            let height = paragraph(&spans, look, width + 0.5, at, top + 6., &mut laid.lines);
            let used = laid.lines[start..].iter().map(|l| l.runs.last().map_or(0., |r| r.x + r.width)).fold(0., f64::max);
            let shift = match align.get(c) {
                Some(Column::Right) => *width - used,
                Some(Column::Center) => (*width - used) / 2.,
                _ => 0.,
            };
            for line in &mut laid.lines[start..] {
                line.x += shift.max(0.);
                line.pan = pan;
            }
            placed.push((start..laid.lines.len(), height));
            beside.push((at, start..laid.lines.len()));
            at += width + gap;
        }
        // The words of a row stand on one line, beside a formula higher than
        // they are too.
        let over = |lines: &[Line]| lines.first().map_or(0., |line| line.over);
        let most = placed.iter().map(|(lines, _)| over(&laid.lines[lines.clone()])).fold(0., f64::max);
        let mut bottom = top;
        for (lines, height) in placed {
            let down = most - over(&laid.lines[lines.clone()]);
            laid.lines[lines].iter_mut().for_each(|line| line.y += down);
            bottom = f64::max(bottom, top + 6. + down + height + 6.);
        }
        laid.decos.push(Deco::Fill { x, y: bottom - 1., width: at - gap - x, height: 1., radius: 0., alpha: 0xff, ink: Ink::Tertiary, pan });
        laid.rows.push(Beside { y: top, height: bottom - top, pan, cells: beside });
        *y = bottom;
    };
    let top = *y;
    row_of(head, true, y, laid);
    for row in rows {
        row_of(row, false, y, laid);
    }
    if pan > 0 {
        laid.pans[usize::from(pan) - 1].height = *y - top;
    }
    // Its Copy, under its right end, as T3 Code's MarkdownTable has it.
    let table = Rc::new(Table::new(align, head, rows, room));
    let right = x + total.min(room);
    laid.decos.push(Deco::Table { x: (right - TABLE_COPY).max(x), y: *y + 2., width: TABLE_COPY, height: 20., table });
    *y += 24.;
}

/// The room between two columns of a table, in points.
const TABLE_GAP: f64 = 18.;

/// How wide the Copy under a table is, in points.
const TABLE_COPY: f64 = 66.;

/// Draws laid out text with its top left at (`x`, `y`) pixels, only what
/// lies between `clip`'s top and bottom; a table that moves sideways moved
/// by `pans`, its edges fading where more of it lies beyond. Of its code,
/// `copying` is what the pointer is over the copying of, and what was just
/// copied.
#[allow(clippy::too_many_arguments)]
pub fn paint(laid: &Laid, p: &mut Paint<'_, '_>, t: &Theme, x: i32, y: i32, clip: Rect, copying: (Option<&str>, Option<&str>), pans: &[f64]) {
    let scale = p.scale;
    let px = |v: f64| (v * scale).round() as i32;
    let shift = |pan: u8| px(moved_by(pan, pans));
    let visible = |top: i32, height: i32| top + height >= clip.y && top <= clip.y + clip.height;
    for pan in 0..=laid.pans.len() as u8 {
        let region = if pan == 0 {
            None
        } else {
            let k = laid.pans[usize::from(pan) - 1];
            let r = Rect { x: x + px(k.x), y: y + px(k.y), width: px(k.room), height: px(k.height) };
            if k.height == 0. || !visible(r.y, r.height) {
                continue;
            }
            Some((r, k))
        };
        if let Some((r, _)) = region {
            p.marks.push(Mark::Clip(Some(meet(r, clip))));
        }
        let dx = shift(pan);
        for deco in &laid.decos {
            match deco {
                Deco::Fill { x: fx, y: fy, width, height, radius, alpha, ink, pan: at } if *at == pan => {
                    let r = Rect { x: x + px(*fx) - dx, y: y + px(*fy), width: px(*width).max(1), height: px(*height).max(1) };
                    if !visible(r.y, r.height) {
                        continue;
                    }
                    let r = in_sight(r, clip, px(*radius));
                    // A line or a bar is the theme's rule; a box is its alpha
                    // of the label.
                    let color = if *alpha == 0xff && *ink == Ink::Tertiary { t.chrome.edge } else { tint(ink.rgb(t), *alpha) };
                    p.fill(r, *radius, color);
                }
                Deco::Word { x: dx, y: dy, width, height, text, style, ink, align } if pan == 0 => {
                    let r = Rect { x: x + px(*dx), y: y + px(*dy), width: px(*width), height: px(*height) };
                    if visible(r.y, r.height) {
                        p.text(r, text, *style, *align, ink.rgb(t));
                    }
                }
                Deco::Check { x: dx, y: dy, ticked } if pan == 0 => {
                    let r = Rect { x: x + px(*dx), y: y + px(*dy), width: px(15.), height: px(15.) };
                    if !visible(r.y, r.height) {
                        continue;
                    }
                    if *ticked {
                        p.fill(r, 4., tint(t.blue(), 0xff));
                        p.sized(r, crate::app::icons::Icon::Check, 12., [0xff; 3]);
                    } else {
                        p.fill(r, 4., tint(t.chrome.label, 0x1a));
                    }
                }
                Deco::Named { x: dx, y: dy, width, height, path } if pan == 0 => {
                    let r = Rect { x: x + px(*dx), y: y + px(*dy), width: px(*width), height: px(*height) };
                    if visible(r.y, r.height) {
                        let lit = copying.0 == Some(path.as_str());
                        p.text(r, path, Style::Note, Align::Start, if lit { t.accent() } else { t.chrome.label });
                    }
                }
                Deco::Table { x: dx, y: dy, width, height, table } if pan == 0 => {
                    let r = Rect { x: x + px(*dx), y: y + px(*dy), width: px(*width), height: px(*height) };
                    if !visible(r.y, r.height) {
                        continue;
                    }
                    let ink = if copying.0 == Some(table.markdown.as_str()) { t.chrome.label } else { t.chrome.secondary };
                    p.sized(Rect { width: px(16.), ..r }, crate::app::icons::Icon::Copy, 14., ink);
                    p.text(Rect { x: r.x + px(20.), width: r.width - px(36.), ..r }, "Copy", Style::Note, Align::Start, ink);
                    p.sized(Rect { x: r.x + r.width - px(14.), width: px(14.), ..r }, crate::app::icons::Icon::Down, 10., t.chrome.tertiary);
                }
                Deco::Copy { x: dx, y: dy, width, height, text } if pan == 0 => {
                    let r = Rect { x: x + px(*dx), y: y + px(*dy), width: px(*width), height: px(*height) };
                    if !visible(r.y, r.height) {
                        continue;
                    }
                    let done = copying.1 == Some(text.as_str());
                    let ink = if done || copying.0 == Some(text.as_str()) { t.chrome.label } else { t.chrome.secondary };
                    let (icon, word) = if done { (crate::app::icons::Icon::Check, "Copied") } else { (crate::app::icons::Icon::Copy, "Copy") };
                    p.sized(Rect { width: px(16.), ..r }, icon, 14., ink);
                    p.text(Rect { x: r.x + px(20.), width: r.width - px(20.), ..r }, word, Style::Note, Align::Start, ink);
                }
                Deco::Does { x: dx, y: dy, width, height, press } if pan == 0 => {
                    let r = Rect { x: x + px(*dx), y: y + px(*dy), width: px(*width), height: px(*height) };
                    if visible(r.y, r.height) {
                        press.paint(p, t, r, copying.0 == Some(press.mark.as_str()));
                    }
                }
                Deco::Part { x: dx, y: dy, width, height, press } if pan == 0 => {
                    let r = Rect { x: x + px(*dx), y: y + px(*dy), width: px(*width), height: px(*height) };
                    if visible(r.y, r.height) {
                        press.paint(p, t, r, copying.0 == Some(press.mark.as_str()));
                    }
                }
                Deco::Sign { x: dx, y: dy, side, icon, ink } if pan == 0 => {
                    let r = Rect { x: x + px(*dx), y: y + px(*dy), width: px(*side), height: px(*side) };
                    if visible(r.y, r.height) {
                        p.sized(r, *icon, *side, ink.rgb(t));
                    }
                }
                _ => {}
            }
        }
        for line in laid.lines.iter().filter(|l| l.pan == pan) {
            let ly = y + px(line.y);
            if !visible(ly, px(line.height)) {
                continue;
            }
            // The words' own height, without what a formula takes beyond it.
            let own = line.height - line.over - line.under;
            let (ly, h) = (ly + px(line.over), px(own));
            for run in &line.runs {
                let rx = x + px(line.x + run.x) - dx;
                let w = px(run.width);
                // Of a long line of code no more than its room shows.
                if region.is_some_and(|(r, k)| k.boxed && (rx + w < r.x || rx > r.x + r.width)) {
                    continue;
                }
                if let Some(drawn) = &run.drawn {
                    // Those of a wide table are painted as they come in sight.
                    if region.is_none_or(|(r, _)| rx + w >= r.x && rx <= r.x + r.width) {
                        drawn.paint(p, rx, ly, h, run.style);
                    }
                    continue;
                }
                if run.code {
                    let pad = px(CODE_PAD);
                    let inset = px(((own - 19.) / 2.).max(1.));
                    p.fill(Rect { x: rx - pad, y: ly + inset, width: w + 2 * pad, height: h - 2 * inset }, 5., tint(t.chrome.label, 0x17));
                }
                // What is raised or lowered stands off the line of the words.
                let line = ly + h / 2;
                let off = px(if run.looks & (SUP | NOTE) != 0 { -5. } else if run.looks & SUB != 0 { 3.5 } else { 0. });
                if run.looks & MARK != 0 {
                    p.fill(Rect { x: rx - px(2.), y: ly + px(1.), width: w + px(4.), height: h - px(2.) }, 3., tint(t.palette[3], if t.is_dark() { 0x40 } else { 0x55 }));
                }
                p.marks.push(Mark::Label {
                    text: shown(&run.text).into(),
                    style: run.style,
                    size: Size::now(),
                    x: rx,
                    y: line + off + px(run.style.font().0 * 0.34),
                    width: (w + px(4.)).max(1) as u16,
                    align: Align::Start,
                    color: run.ink.rgb(t),
                });
                if run.strike {
                    p.fill(Rect { x: rx, y: line + off, width: w, height: px(1.).max(1) }, 0., tint(run.ink.rgb(t), 0xff));
                }
                if run.looks & UNDER != 0 {
                    p.fill(Rect { x: rx, y: line + off + px(run.style.font().0 * 0.34) + px(2.), width: w, height: px(1.).max(1) }, 0., tint(run.ink.rgb(t), 0xff));
                }
            }
        }
        if let Some((r, k)) = region {
            let offset = pans.get(usize::from(pan) - 1).copied().unwrap_or(0.);
            let ground = if k.boxed { code::ground(t, laid.ground(t)) } else { laid.ground(t) };
            let fade = |p: &mut Paint<'_, '_>, from_right: bool| {
                let steps = 8;
                for s in 0..steps {
                    let width = px(2.);
                    let at = if from_right { r.x + r.width - (s + 1) * width } else { r.x + s * width };
                    let alpha = (255 * (steps - s) / (steps + 1)) as u8;
                    p.fill(Rect { x: at, width, ..r }, 0., tint(ground, alpha));
                }
            };
            if offset < k.most() - 0.5 {
                fade(p, true);
            }
            if offset > 0.5 {
                fade(p, false);
            }
            p.marks.push(Mark::Clip(Some(clip)));
        }
    }
    code::paint_over(laid, p, t, (x, y), clip, copying);
}

/// The part of a box that is in sight, and its corners where they are
/// beyond that: that of a long text is higher than any mark can be.
pub(super) fn in_sight(r: Rect, clip: Rect, corner: i32) -> Rect {
    let top = r.y.max(clip.y - corner - 1);
    let bottom = (r.y + r.height).min(clip.y + clip.height + corner + 1);
    Rect { y: top, height: (bottom - top).max(1), ..r }
}

fn meet(a: Rect, b: Rect) -> Rect {
    let x = a.x.max(b.x);
    let y = a.y.max(b.y);
    let right = (a.x + a.width).min(b.x + b.width);
    let bottom = (a.y + a.height).min(b.y + b.height);
    Rect { x, y, width: (right - x).max(0), height: (bottom - y).max(0) }
}

/// Text as it is safe to draw: what would turn it around or hide it shown
/// as itself.
fn shown(text: &str) -> String {
    if text.chars().all(|c| !c.is_control() && !matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{200e}' | '\u{200f}' | '\u{061c}')) {
        return text.to_owned();
    }
    text.chars()
        .map(|c| match c {
            '\t' => ' ',
            c if c.is_control() || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{200e}' | '\u{200f}' | '\u{061c}') => '\u{fffd}',
            c => c,
        })
        .collect()
}

/// Markdown of a message, laid out.
pub fn markdown(text: &str, open: bool, room: f64, ink: Ink) -> Laid {
    blocks(&markdown::parse(text, open), room, ink)
}

/// The character of `run` nearest `x` points from its start, in characters.
pub fn char_at(run: &Run, x: f64) -> usize {
    if x <= 0. {
        return 0;
    }
    if run.drawn.is_some() {
        return if x * 2. > run.width { run.text.chars().count() } else { 0 };
    }
    let ends: Vec<usize> = run.text.char_indices().skip(1).map(|(i, _)| i).chain([run.text.len()]).collect();
    let k = ends.partition_point(|&end| wide(run.style, &run.text[..end]) <= x);
    let before = if k == 0 { 0. } else { wide(run.style, &run.text[..ends[k - 1]]) };
    let after = ends.get(k).map(|&e| wide(run.style, &run.text[..e]));
    if after.is_some_and(|a| x * 2. > before + a) { k + 1 } else { k }
}

/// The `char`th place of a line; within the words of one that is drawn,
/// the start of it, or its `end`.
pub fn whole(line: &Line, char: usize, end: bool) -> usize {
    let mut from = 0;
    for run in &line.runs {
        let to = from + run.text.chars().count();
        if run.drawn.is_some() && from < char && char < to {
            return if end { to } else { from };
        }
        from = to;
    }
    char
}

/// Where the `n`th character of a run starts, in points from its start.
pub fn x_of(run: &Run, n: usize) -> f64 {
    if run.drawn.is_some() {
        return if n > 0 { run.width } else { 0. };
    }
    let end = run.text.char_indices().nth(n).map_or(run.text.len(), |(i, _)| i);
    wide(run.style, &run.text[..end])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// At every width, in every size of the text: signs side by side are not
    /// as wide as the sum of them, on a Mac above all.
    #[test]
    fn a_folder_that_lost_its_middle_is_never_wider_than_its_line() {
        let paths = ["/Users/ada/Developer/customers/north/web", "/Users/ada/Developer/customers/north/çalışma-alanı-sunucusu", "/srv/AVATAR/Ty/To.WAV/api"];
        for style in [Style::Message, Style::Body, Style::Mono] {
            for path in paths {
                let name = &path[path.rfind('/').unwrap()..];
                for room in 40..420 {
                    let room = f64::from(room);
                    let shown = folder(path, style, room);
                    assert!(wide(style, &shown) <= room, "{room}: {shown}");
                    if wide(style, &format!("…{name}")) <= room {
                        assert!(shown.ends_with(name) && (shown == path || shown.contains('…')), "{room}: {shown}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_number_of_a_list_is_never_cut_and_the_words_stand_in_line() {
        let list = |from: u32, items: usize| {
            let source = (0..items).map(|k| format!("{}. Step", from as usize + k)).collect::<Vec<_>>().join("\n");
            let laid = markdown(&source, false, 400., Ink::Label);
            for deco in &laid.decos {
                let Deco::Word { width, text, .. } = deco else { panic!("only numbers") };
                let needs = wide(Style::Body, text);
                // At every size of the text, in whole pixels.
                for scale in (11..=20).flat_map(|points| [1., 1.25, 2.].map(|window| window * Size::of(points).by())) {
                    assert!(needs * scale <= (width * scale).round(), "{text} needs {needs} of {width} at {scale}");
                }
            }
            let words: Vec<_> = laid.lines.iter().map(|line| line.x).collect();
            assert!(words.len() == items && words.iter().all(|x| *x == words[0]), "{words:?}");
            words[0]
        };
        assert_eq!(list(1, 9), 22.);
        assert!(list(1, 12) > 22. && list(1999, 1) > list(1, 12));
    }

    #[test]
    fn what_is_asked_to_run_is_shown_as_it_is_in_rows_that_go_on_two_in() {
        assert_eq!(as_is("a\u{202e}b\nc\t\u{0}\u{7f}\u{200b}"), "a‹U+202E›b␊\nc␉␀␡‹U+200B›");
        let rows = wrap_code("abcdefghij‹U+202E›klm", Style::Diff, wide(Style::Diff, "abcdefghijk"));
        assert!(rows.len() > 1 && rows.iter().skip(1).all(|r| r.starts_with("  ")), "{rows:?}");
        assert!(rows.iter().any(|r| r.contains("‹U+202E›")), "{rows:?}");
        assert_eq!(rows.concat().replace("  ", ""), "abcdefghij‹U+202E›klm");
        let words = wrap_words("To keep this build's numbers", Style::Entry, wide(Style::Entry, "To keep this"));
        assert_eq!(words.join(" "), "To keep this build's numbers");
        assert!(words.len() > 1);
    }

    /// A page that was fetched, a packed script or data can be one line of
    /// hundreds of thousands of letters. An opened step has it in rows, and a
    /// question of what it asks to run, without the window standing still.
    #[test]
    fn a_line_of_hundreds_of_thousands_of_letters_is_in_rows_in_a_moment() {
        let width = wide(Style::Mono, "0000000000") * 10.;
        let most = std::time::Duration::from_millis(if cfg!(debug_assertions) { 400 } else { 40 });
        for (name, line) in [
            ("data", r#"{"city":"Izmir","degrees":31},"#.repeat(10_000)),
            ("one word", "x".repeat(300_000)),
            ("other letters", "şehir‹".repeat(50_000)),
            ("blanks", " ".repeat(300_000) + "x"),
        ] {
            let began = std::time::Instant::now();
            let rows = wrap_pieces([(line.as_str(), 0)], 0, Style::Mono, width, usize::MAX);
            let took = began.elapsed();
            assert!(took < most, "{name}: {took:?}");
            assert!(rows.len() >= line.chars().count() / 100 && rows.iter().flatten().map(|(text, _)| text.trim_start().len()).sum::<usize>() >= line.replace(' ', "").len(), "{name}");
            let began = std::time::Instant::now();
            let rows = wrap_code(&line, Style::Mono, width);
            let took = began.elapsed();
            assert!(took < most, "{name}, asked: {took:?}");
            assert!(rows.iter().map(|row| row.trim_start().len()).sum::<usize>() >= line.replace(' ', "").len(), "{name}");
        }
        // Only what `as_is` named stays whole, and stands out.
        assert_eq!(["‹U+202E›b", "‹U+E0001›", "‹U+20›b", "‹words›", "é‹", ""].map(unit), ["‹U+202E›", "‹U+E0001›", "‹", "‹", "é", ""]);
        assert_eq!(named_pieces("a ‹b› ‹U+200B›␊"), [("a ‹b› ".to_owned(), Ink::Label), ("‹U+200B›".to_owned(), Ink::Amber), ("␊".to_owned(), Ink::Tertiary)]);
    }

    #[test]
    fn a_line_of_a_file_goes_on_at_a_word_where_one_is_near() {
        let read = |row: &Pieces| row.iter().map(|(text, _)| text.as_str()).collect::<String>();
        let line = "An orbit is the path one body follows around another under gravity.";
        let rows: Vec<String> = file_rows(line, "notes.md", Style::Diff, wide(Style::Diff, "An orbit is the path one body follows ar")).iter().map(read).collect();
        assert_eq!(rows, ["An orbit is the path one body follows ", "  around another under gravity."]);
        // Nothing to break at: where it is full, and every character is there.
        let long = "x".repeat(30);
        let rows: Vec<String> = file_rows(&long, "a.txt", Style::Diff, wide(Style::Diff, "0123456789")).iter().map(read).collect();
        assert_eq!(rows.iter().map(|row| row.trim()).collect::<String>(), long);
        // The colours stay with their words.
        let code = file_rows("let dirty = self.panes.iter().any(Pane::dirty);", "a.rs", Style::Diff, wide(Style::Diff, "let dirty = self.panes.iter().an"));
        assert!(code[0].iter().any(|(text, ink)| text == "let" && *ink != Ink::Label), "{code:?}");
        assert_eq!(code.iter().map(read).collect::<String>().replace("  ", ""), "let dirty = self.panes.iter().any(Pane::dirty);");
    }

    #[test]
    fn a_long_turkish_word_breaks_inside_the_column() {
        let word = "Çekoslovakyalılaştıramadıklarımızdanmışsınızcasına";
        let laid = markdown(&format!("Bir {word} daha"), false, 120., Ink::Label);
        assert!(laid.lines.len() >= 3, "{:?}", laid.lines.len());
        for line in &laid.lines {
            let end = line.runs.last().map_or(0., |r| r.x + r.width);
            assert!(end <= 120.5, "{end}");
        }
        let all: String = laid.lines.iter().flat_map(|l| l.runs.iter().map(|r| r.text.as_str())).collect();
        assert_eq!(all.replace(' ', ""), format!("Bir{word}daha"));
    }

    #[test]
    fn code_spans_keep_their_room_and_runs_their_source() {
        let md = "Each pane keeps a `dirty` flag.";
        let laid = markdown(md, false, 600., Ink::Label);
        let code = laid.lines[0].runs.iter().find(|r| r.code).unwrap();
        assert_eq!(code.text, "dirty");
        assert_eq!(&md[code.src..code.src + 5], "dirty");
        let before = &laid.lines[0].runs[0];
        assert!(code.x >= before.x + before.width + CODE_PAD - 0.01);
    }

    /// Wherever the column ends, a comma or a bracket stands with the word it
    /// is written to, whatever that looks like.
    #[test]
    fn what_no_blank_parts_from_a_word_stays_on_its_line() {
        let text = "It keeps **every pane**, (*also* hidden ones), in `src/render.rs`, see [the docs](https://x.com/a); `a`/`b`, too.";
        // From where the widest of them has room, with what is written to it.
        let widest = markdown("`src/render.rs`,", false, 1000., Ink::Label).lines[0].runs.last().map_or(0., |run| run.x + run.width) + CODE_PAD;
        for room in widest.ceil() as u32..520 {
            let laid = markdown(text, false, f64::from(room), Ink::Label);
            for line in &laid.lines {
                let words: String = line.runs.iter().map(|run| run.text.as_str()).collect();
                assert!(!words.starts_with([',', ')', ';', '/']) && !words.ends_with(['(', '/']), "{words:?} at {room}");
                let last = line.runs.last().unwrap();
                assert!(last.x + last.width <= f64::from(room) + 0.5, "{words:?} at {room}");
            }
        }
        // One that no line has room for goes on where it is full.
        let laid = markdown(&format!("see **{}**{}", "a".repeat(90), "b".repeat(90)), false, 300., Ink::Label);
        assert!(laid.lines.len() > 3 && laid.lines.iter().all(|line| line.runs.last().is_some_and(|run| run.x + run.width <= 300.5)));
    }

    #[test]
    fn a_tables_column_has_room_for_its_code_in_one_line() {
        let md = "| File | Purpose |\n|---|---|\n| `tests/test_planet.py` | Gravity values checked by hand, plus the edge cases |";
        for width in [2000., 420.] {
            let laid = markdown(md, false, width, Ink::Label);
            let code: Vec<&str> = laid.lines.iter().flat_map(|l| &l.runs).filter(|r| r.code).map(|r| r.text.as_str()).collect();
            assert_eq!(code, ["tests/test_planet.py"], "{width}");
        }
    }

    #[test]
    fn a_table_wider_than_the_column_fits_it() {
        let row = "| a very long first cell with many words | another long cell with words | third |";
        let md = format!("{row}\n|---|---|---|\n{row}");
        let laid = markdown(&md, false, 300., Ink::Label);
        for line in &laid.lines {
            let end = line.x + line.runs.last().map_or(0., |r| r.x + r.width);
            assert!(end <= 301., "{end}");
        }
    }

    /// The ground of code of thousands of lines is drawn, as that of a few.
    #[test]
    fn a_box_higher_than_any_mark_is_drawn_where_it_is_in_sight() {
        let clip = Rect { x: 0, y: 100, width: 800, height: 900 };
        for (y, height) in [(-200_000, 400_000), (300, 400_000), (-399_500, 400_000)] {
            let r = in_sight(Rect { x: 10, y, width: 700, height }, clip, 24);
            assert!(u16::try_from(r.height).is_ok() && (r.x, r.width) == (10, 700), "{r:?}");
            // Its corners are where it ends, and out of sight where it goes on.
            assert!(if y > clip.y { r.y == y } else { r.y + 24 < clip.y }, "{r:?}");
            assert!(if y + height < 1000 { r.y + r.height == y + height } else { r.y + r.height - 24 > 1000 }, "{r:?}");
        }
        let whole = Rect { x: 10, y: 200, width: 700, height: 300 };
        assert_eq!(in_sight(whole, clip, 24), whole);
    }
}
