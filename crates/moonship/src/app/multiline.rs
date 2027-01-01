//! One editing surface for multiline drafts. Coordinates use the same
//! font, line breaks and scroll offset for drawing, IME and pointer input.
pub(super) mod code;
mod lists;
mod marks;
mod moved;
pub(super) mod pieces;

use super::{
    card::{Paint, tint},
    glyphs::Style,
    pane::pull_pace,
    renderer::Align,
    sidebar::Rect,
    text_field::TextField,
    theme::{Rgb, Theme},
    undo::Run,
};
use desktop::{
    font::Font,
    window::{Key, Mouse, MouseKind, View, modifiers},
};
use pieces::{Among, Laid, Names, Stretch, Told};
pub use pieces::Piece;
use std::{
    cell::{Cell, Ref, RefCell},
    ops::Range,
    rc::Rc,
    time::{Duration, Instant},
};

/// How its text looks: the letters, how far apart the lines are and how far
/// they keep from the edges of the field, and at their end from the bar that
/// says where one is in them, in points. And how much it holds, in bytes.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Look {
    style: Style,
    line: f64,
    inset: (f64, f64),
    bar: f64,
    most: usize,
}

const MESSAGE: Look = Look { style: Style::Entry, line: 21., inset: (12., 9.), bar: 0., most: crate::consult::QUESTION };
const COMMIT: Look = Look { style: Style::Quiet, line: 18., inset: (11., 9.), bar: 0., most: crate::projects::TEXT };
const TITLE: Look = Look { style: Style::Headline, line: 22., inset: (4., 2.), bar: 0., most: 512 };
const BODY: Look = Look { inset: (4., 2.), ..COMMIT };
/// What a person writes to an agent in a chat: as it will read, and as much
/// as a message may hold.
const CHAT: Look = Look { style: Style::Body, line: 21., inset: (0., 0.), bar: 8., most: 1 << 20 };
/// An answer of one's own to a question, written in the chat's field under
/// its card: as the field's own words read, and as much as an answer holds.
const ANSWER: Look = Look { most: 1 << 16, ..CHAT };
/// What is given to be read as it is, or what a program said: in letters of
/// one width, as much as a file of settings holds.
const CODE: Look = Look { style: Style::Mono, line: 18., inset: (10., 8.), bar: 0., most: 1 << 18 };

/// How long after a step of a list Shift+Tab, or Tab, is still the list's
/// though it has nowhere further to go: held or pressed once too often it is
/// not to change what an agent may do.
const STEPS: Duration = Duration::from_secs(1);
/// The longest step that lines moved under a held pointer make in a frame that
/// came late.
const LATE: Duration = Duration::from_millis(100);

pub(super) fn width(s: &str) -> f64 {
    Style::Entry.wide(s)
}

#[derive(Default, Debug)]
struct Layout {
    text: String,
    room: i32,
    scale: f64,
    rows: Vec<Range<usize>>,
    style: Option<Style>,
    /// What stands in the text as things: as they were told of what is
    /// written, and as they are drawn.
    told: Rc<Vec<Piece>>,
    laid: Vec<Laid>,
    /// What of it looks as it will read, and whether anything does.
    marks: Vec<marks::Shown>,
    marked: bool,
}

/// Whether what is written in a chat's field looks as it will read, from now
/// on (0.54).
pub fn show_marks(does: bool) {
    marks::show(does);
}

#[derive(Debug)]
pub struct Editor {
    pub field: TextField,
    offset: Cell<f64>,
    reveal: Cell<bool>,
    column: Option<f64>,
    layout: RefCell<Layout>,
    /// The same at a width it was only measured at, and is not drawn in.
    measured: RefCell<Layout>,
    undo: Vec<TextField>,
    redo: Vec<TextField>,
    run: Run,
    /// How many changes there were, but for those taken back or done again.
    changes: u64,
    look: Look,
    /// When Tab or Shift+Tab last moved something in the text.
    stepped: Option<Instant>,
    /// How long the text was, and where the caret, as a row that closes a
    /// block of code was typed: with both the same it was just typed.
    closed: Option<(usize, usize)>,
    /// Where the line begins that two empty lines of code led out to, for as
    /// long as the caret is in it: whoever writes on there may take it for
    /// code still.
    led_out: Option<usize>,
    /// Words being said into the field, shown at its cursor until they
    /// land (voice, 0.29).
    pub heard: Option<crate::app::voice::Shown>,
    /// Tells what stands in the words as things, and what it told last; and
    /// where the one begins that the pointer is over.
    names: Option<Rc<dyn Names>>,
    told: RefCell<Told>,
    over: Cell<Option<usize>>,
    /// The words that are marked as not known, and where each stood.
    pub wrong: Vec<(Range<usize>, String)>,
    /// The thing that is held and moved to another place among the words.
    carried: Option<moved::Carried>,
    /// Where the bar is held that says where one is in the words, in pixels
    /// from its top; and where a pointer is that chooses words past those in
    /// sight, and since when they went on last.
    bar: Option<f64>,
    pulled: Option<(f64, f64, Instant)>,
    /// Its own among all fields, by which what is said into it finds it.
    pub number: u64,
}

/// The number of the field made next.
static NUMBER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

#[derive(Clone, Copy)]
struct Area {
    r: Rect,
    scale: f64,
    line: i32,
}
impl Area {
    fn new(r: Rect, scale: f64, look: Look) -> Self {
        let line = (scale * look.line).round() as i32;
        let dx = (scale * look.inset.0).round() as i32;
        let dy = (scale * look.inset.1).round() as i32;
        let y = dy.min(((r.height - line) / 2).max(0));
        Self {
            r: Rect {
                x: r.x + dx,
                y: r.y + y,
                width: (r.width - 2 * dx - (scale * look.bar).round() as i32).max(1),
                height: (r.height - 2 * y).max(1),
            },
            line: line.max(1),
            scale,
        }
    }
    fn page(self) -> f64 {
        (self.r.height as f64 / self.line as f64).max(1.)
    }
    /// How far a pointer at `y`, in pixels, is past the lines in sight, in
    /// lines: less than nothing over them.
    fn past(self, y: f64) -> f64 {
        let (top, bottom) = (f64::from(self.r.y), f64::from(self.r.y + self.r.height - 1));
        (y - crate::between(y, top, bottom)) / f64::from(self.line)
    }
}

/// Read-only messages can use native line breaking. Keep byte ranges in
/// the original string so a large transcript only copies the visible rows.
pub(super) fn display_lines(text: &str, room: f64) -> Vec<Range<usize>> {
    Style::Entry.face(|font| lines_in(text, room, font, |s| font.and_then(|f| f.line(s)).map_or(0., |l| l.bounds().0)))
}

pub(super) fn lines_in(text: &str, room: f64, font: Option<&Font>, measure: impl Fn(&str) -> f64) -> Vec<Range<usize>> {
    let mut rows = Vec::new();
    let mut base = 0;
    for paragraph in text.split('\n') {
        // Invisible trailing spaces should not force the final word onto
        // another line. Include those bytes in the final range for copying.
        let visible = paragraph.trim_end_matches([' ', '\t']);
        if visible.is_empty() {
            rows.push(base..base + paragraph.len());
        } else if let Some(ends) = font.and_then(|f| f.line_ends(visible, room)) {
            let mut start = 0;
            let mut boundary = 0;
            let mut clusters = vt::graphemes(paragraph);
            let ascii = paragraph.is_ascii();
            for end in ends {
                // Platform Unicode versions can differ from the terminal's.
                // Never split a combining sequence or a joined emoji.
                if !ascii {
                    while boundary < end {
                        let Some(next) = clusters.next() else { break };
                        boundary += next.len();
                    }
                } else {
                    boundary = end.min(paragraph.len());
                }
                if boundary > start {
                    rows.push(base + start..base + boundary);
                    start = boundary;
                }
            }
        } else {
            rows.extend(wrap(visible, room, &measure).into_iter().map(|r| base + r.start..base + r.end));
        }
        if let Some(last) = rows.last_mut() {
            last.end = base + paragraph.len();
        }
        base += paragraph.len() + 1;
    }
    rows
}

pub(super) fn wrap(text: &str, room: f64, measure: impl Fn(&str) -> f64) -> Vec<Range<usize>> {
    pieces::lines(text, room, |at| at + vt::graphemes(&text[at..]).next().map_or(0, str::len), |of| measure(&text[of]))
}

impl Layout {
    fn row(&self, pos: usize) -> usize {
        self.rows
            .partition_point(|r| r.start <= pos)
            .saturating_sub(1)
    }
    fn among(&self) -> Among<'_> {
        Among { text: &self.text, laid: &self.laid, style: self.style.unwrap_or(Style::Entry), marks: &self.marks }
    }
    fn x(&self, i: usize, pos: usize) -> f64 {
        let r = &self.rows[i];
        self.among().wide(r.start..crate::between(pos, r.start, r.end)) * self.scale
    }
    fn pos(&self, i: usize, x: f64) -> usize {
        let r = &self.rows[i];
        if x <= 0. {
            return r.start;
        }
        let mut positions = vec![r.start];
        let mut n = r.start;
        while n < r.end {
            n = crate::between(self.among().next(n), n + 1, r.end);
            positions.push(n);
        }
        if positions.len() > 1 && self.rows.get(i + 1).is_some_and(|next| next.start == r.end) {
            positions.pop();
        }
        let k = positions.partition_point(|&j| self.x(i, j) <= x);
        let a = positions[k.saturating_sub(1)];
        if let Some(&b) = positions.get(k)
            && x * 2. > self.x(i, a) + self.x(i, b)
        {
            b
        } else {
            a
        }
    }
}

impl Editor {
    pub fn new(text: String) -> Self {
        Self {
            field: TextField::new(text, false),
            offset: Cell::new(0.),
            reveal: Cell::new(true),
            column: None,
            layout: RefCell::default(),
            measured: RefCell::default(),
            undo: vec![],
            redo: vec![],
            run: Run::default(),
            changes: 0,
            look: MESSAGE,
            stepped: None,
            closed: None,
            led_out: None,
            heard: None,
            names: None,
            told: RefCell::default(),
            over: Cell::new(None),
            wrong: Vec::new(),
            carried: None,
            bar: None,
            pulled: None,
            number: NUMBER.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
        }
    }
    /// The message of a commit, in the panel.
    pub fn commit(text: String) -> Self {
        Self { look: COMMIT, ..Self::new(text) }
    }
    /// The title of a pull request, and what it says.
    pub fn title(text: String) -> Self {
        Self { look: TITLE, ..Self::new(text) }
    }
    pub fn body(text: String) -> Self {
        Self { look: BODY, ..Self::new(text) }
    }
    /// The composer of a chat.
    pub fn chat(text: String) -> Self {
        Self { look: CHAT, ..Self::new(text) }
    }
    /// An answer of one's own to a question on a card, in the chat's field.
    pub fn answer(text: String) -> Self {
        Self { look: ANSWER, ..Self::new(text) }
    }
    /// A command, a block of settings, or a program's last words.
    pub fn code(text: String) -> Self {
        Self { look: CODE, ..Self::new(text) }
    }
    /// Whether what it holds is one line, as a title is.
    pub fn one_line(&self) -> bool {
        self.look == TITLE
    }
    /// Other words take its place, and what is being said into it goes there.
    pub fn becomes(&mut self, words: Self) {
        *self = Self { number: self.number, ..words };
    }
    /// Whether something is written in it, or is being said into it.
    pub fn begun(&self) -> bool {
        !self.field.value.trim().is_empty() || super::voice::fields::hears(self)
    }
    fn area(&self, rect: Rect, scale: f64) -> Area {
        Area::new(rect, scale, self.look)
    }
    /// What stands in its words as things is told by `names` from here on.
    pub fn named_by(&mut self, names: Rc<dyn Names>) {
        self.names = Some(names);
        self.told.get_mut().anew();
    }
    /// Every thing in its words is whole, also one the caret is right behind:
    /// it was pasted, or put there.
    pub fn settle(&mut self) {
        if let Some(names) = &self.names {
            self.told.get_mut().settle(&**names, &self.field.value);
        }
    }
    /// What stands in its words as things.
    pub fn things(&self) -> Rc<Vec<Piece>> {
        let mut told = self.told.borrow_mut();
        match &self.names {
            Some(names) => told.of(&**names, &self.field.value, self.field.cursor),
            None => Rc::clone(&told.pieces),
        }
    }
    /// The thing at a point, in pixels.
    pub fn thing_at(&self, x: f64, y: f64, rect: Rect, scale: f64) -> Option<Piece> {
        let a = self.area(rect, scale);
        let (l, _) = self.layout(a);
        if l.laid.is_empty() || !a.r.contains(x, y) {
            return None;
        }
        let i = ((y - a.r.y as f64) / a.line as f64 + self.offset.get()).floor().max(0.) as usize;
        let row = l.rows.get(i)?;
        let x = x - a.r.x as f64;
        let over = |laid: &&Laid| laid.piece.at.start >= row.start && laid.piece.at.end <= row.end && x >= l.x(i, laid.piece.at.start) && x < l.x(i, laid.piece.at.end);
        l.told.get(l.laid.iter().position(|laid| over(&laid))?).cloned()
    }
    /// The place in what is written under a point, in pixels, if a letter is
    /// there.
    pub fn place_at(&self, x: f64, y: f64, rect: Rect, scale: f64) -> Option<usize> {
        let a = self.area(rect, scale);
        let (l, _) = self.layout(a);
        let i = ((y - a.r.y as f64) / a.line as f64 + self.offset.get()).floor().max(0.) as usize;
        let row = l.rows.get(i).filter(|_| self.heard.is_none() && a.r.contains(x, y))?;
        let x = x - a.r.x as f64;
        let mut at = row.start;
        while at < row.end {
            let next = crate::between(l.among().next(at), at + 1, row.end);
            if x < l.x(i, next) {
                return Some(at);
            }
            at = next;
        }
        None
    }
    /// A line of dots under the words of line `i` that are not known, but for
    /// the one that is being written.
    fn paint_wrong(&self, p: &mut Paint<'_, '_>, r: Rect, l: &Layout, i: usize, theme: &Theme) {
        if self.wrong.is_empty() || !self.field.composing.is_empty() {
            return;
        }
        let row = &l.rows[i];
        let (dot, step) = (p.px(2.).max(1), p.px(3.5).max(2));
        let y = r.y + (r.height + p.px(self.look.style.font().0 + 4.5)) / 2 - dot;
        for (at, word) in &self.wrong {
            let written = (at.start..=at.end).contains(&self.field.cursor);
            let (from, to) = (at.start.max(row.start), at.end.min(row.end));
            if written || from >= to || l.text.get(at.clone()) != Some(word) {
                continue;
            }
            let (mut x, end) = (r.x + l.x(i, from).round() as i32, r.x + l.x(i, to).round() as i32);
            while x + dot <= end {
                p.fill(Rect { x, y, width: dot, height: dot }, 1., tint(theme.danger(), 255));
                x += step;
            }
        }
    }
    /// The things in sight, and where each is, in pixels, as it was last drawn
    /// in `rect`.
    pub fn things_in(&self, rect: Rect) -> Vec<(Piece, Rect)> {
        let l = self.layout.borrow();
        if l.laid.is_empty() || l.scale == 0. {
            return Vec::new();
        }
        let a = self.area(rect, l.scale);
        let place = |laid: &Laid, piece: &Piece| {
            let i = l.row(laid.piece.at.start);
            let y = ((i as f64 - self.offset.get()) * a.line as f64).round() as i32;
            let (x, end) = (l.x(i, laid.piece.at.start), l.x(i, laid.piece.at.end));
            let r = Rect { x: a.r.x + x.round() as i32, y: a.r.y + y, width: (end - x).round() as i32, height: a.line };
            (y > -a.line && y < a.r.height).then(|| (piece.clone(), r))
        };
        l.laid.iter().zip(l.told.iter()).filter_map(|(laid, piece)| place(laid, piece)).collect()
    }
    /// Lights the thing that the pointer is over; whether that changed.
    pub fn point_at(&self, thing: Option<&Piece>) -> bool {
        let over = thing.map(|thing| thing.at.start);
        self.over.replace(over) != over
    }
    /// How high it is with every line in sight, in pixels.
    pub fn height(&self, width: i32, scale: f64) -> i32 {
        let px = |n: f64| (scale * n).round() as i32;
        self.rows(width, scale) as i32 * px(self.look.line).max(1) + 2 * px(self.look.inset.1)
    }
    /// Where the caret stands in what is laid out: while words are heard,
    /// after them.
    fn caret(&self) -> usize {
        let f = &self.field;
        let heard = self.heard.as_ref().map_or("", |h| h.text.as_str());
        if heard.is_empty() {
            f.cursor
                + f.composing
                    .chars()
                    .take(f.composing_cursor)
                    .map(char::len_utf8)
                    .sum::<usize>()
        } else {
            f.cursor + f.composing.len() + heard.len()
        }
    }
    /// Lays what is written out in `kept`, `width` pixels wide, where that is
    /// not of now. Whether its words or its width are others than before.
    fn lay(&self, kept: &RefCell<Layout>, width: i32, scale: f64) -> bool {
        let f = &self.field;
        let heard = self.heard.as_ref().map_or("", |h| h.text.as_str());
        let told = self.things();
        let mut cached = kept.borrow_mut();
        let resized = cached.room != width || cached.scale != scale;
        if !resized && cached.marked == marks::shown_now() && f.composing.is_empty() && heard.is_empty() && cached.text == f.value && cached.style.is_some() && Rc::ptr_eq(&cached.told, &told) {
            return false;
        }
        let mut text = f.value.clone();
        text.insert_str(f.cursor, &f.composing);
        text.insert_str(f.cursor + f.composing.len(), heard);
        let (style, room) = (self.look.style, (f64::from(width) / scale - 3.).max(3.));
        // Behind the caret all stands further on by what is not
        // written yet.
        let mut laid = pieces::laid(&told, style, room);
        for laid in laid.iter_mut().filter(|laid| laid.piece.at.start >= f.cursor) {
            let by = f.composing.len() + heard.len();
            laid.piece.at = laid.piece.at.start + by..laid.piece.at.end + by;
        }
        // A message to an agent is Markdown.
        let marks = if style == Style::Body { marks::of(&text) } else { Vec::new() };
        let rows = Among { text: &text, laid: &laid, style, marks: &marks }.lines(room);
        let other = resized || cached.style.is_none() || !f.composing.is_empty() || cached.text != text;
        *cached = Layout { text, room: width, scale, rows, style: Some(style), told, laid, marks, marked: marks::shown_now() };
        other
    }
    fn layout(&self, a: Area) -> (Ref<'_, Layout>, usize) {
        let cursor = self.caret();
        if self.lay(&self.layout, a.r.width, a.scale) {
            self.reveal.set(true);
        }
        let laid = self.layout.borrow();
        let row = laid.row(cursor);
        let max = (laid.rows.len() as f64 - a.page()).max(0.);
        let mut top = crate::between(self.offset.get(), 0., max);
        if self.reveal.replace(false) {
            top = crate::between(top, (row as f64 + 1. - a.page().floor()).max(0.).min(max), row as f64);
        }
        self.offset.set(top);
        (laid, cursor)
    }
    /// How many rows its words take so wide. Only asked, it moves none of
    /// them: what is in sight is settled where they are drawn, which is higher
    /// than this knows.
    pub fn rows(&self, width: i32, scale: f64) -> usize {
        let room = self.area(Rect { width, height: 0, ..Rect::default() }, scale).r.width;
        let drawn = {
            let layout = self.layout.borrow();
            layout.room == room && layout.scale == scale
        };
        if !drawn {
            self.lay(&self.measured, room, scale);
            return self.measured.borrow().rows.len();
        }
        if self.lay(&self.layout, room, scale) {
            self.reveal.set(true);
        }
        self.layout.borrow().rows.len()
    }
    /// Whether it has more lines than `rect` shows.
    pub fn overflows(&self, rect: Rect, scale: f64) -> bool {
        let a = self.area(rect, scale);
        self.layout(a).0.rows.len() as f64 > a.page() + 0.1
    }
    /// Whether the cursor stands behind all that is written, and nothing is
    /// chosen.
    pub fn at_end(&self) -> bool {
        self.field.selection().is_none() && self.field.cursor == self.field.value.len()
    }
    /// Whether the cursor is on the first of its lines.
    pub fn at_first_line(&self, rect: Rect, scale: f64) -> bool {
        let (l, pos) = self.layout(self.area(rect, scale));
        l.row(pos) == 0
    }
    /// Whether the cursor is on the last of its lines.
    pub fn at_last_line(&self, rect: Rect, scale: f64) -> bool {
        let (l, pos) = self.layout(self.area(rect, scale));
        l.row(pos) + 1 >= l.rows.len()
    }
    fn changed(&mut self) {
        self.stays_led_out();
        self.column = None;
        self.reveal.set(true);
        self.field.clear_composing();
    }
    /// Keeps the text as it was `before` `cut` of it became `new`, for Undo.
    fn remember(&mut self, before: TextField, cut: Range<usize>, new: &str) {
        if before.value == self.field.value {
            return;
        }
        self.changes += 1;
        self.redo.clear();
        if self.run.goes_on(cut.start, &before.value[cut], new) && !self.undo.is_empty() {
            return;
        }
        if self.undo.len() >= 256 {
            self.undo.remove(0);
        }
        self.undo.push(before);
    }
    /// How many changes Undo can take back.
    pub fn undoable(&self) -> usize {
        self.undo.len()
    }
    /// How many there were in all: the same as long as nothing new is written,
    /// however much is taken back and done again.
    pub fn changes(&self) -> u64 {
        self.changes
    }
    /// What is written next is taken back by an Undo of its own.
    pub fn apart(&mut self) {
        self.run.end();
    }
    /// Takes back the last change, or does again the last taken back.
    pub fn undo(&mut self, redo: bool) {
        let (from, to) = if redo { (&mut self.redo, &mut self.undo) } else { (&mut self.undo, &mut self.redo) };
        if let Some(prev) = from.pop() {
            to.push(std::mem::replace(&mut self.field, prev));
            self.field.dragging = false;
            self.led_out = None;
            if let Some(names) = &self.names {
                self.told.get_mut().again(&**names, &self.field.value);
                self.whole_things();
            }
        }
        self.run.end();
    }
    pub fn insert(&mut self, text: &str) -> bool {
        self.changed();
        let s: String = text
            .replace("\r\n", "\n")
            .replace('\r', "\n")
            .chars()
            .filter(|c| !c.is_control() || matches!(*c, '\t' | '\n'))
            .collect();
        if s.is_empty() {
            return true;
        }
        let (at, end) = self.field.selection().unwrap_or((self.field.cursor, self.field.cursor));
        if self.field.value.len() - (end - at) + s.len() > self.look.most {
            return false;
        }
        let before = self.field.clone();
        self.field.value.replace_range(at..end, &s);
        self.field.set_cursor(at + s.len(), false);
        self.remember(before, at..end, &s);
        // A row that closes a block of code takes the place of the one that
        // was made for it when it was opened. A dead key can give two of its
        // signs at once.
        if matches!(s.as_str(), "`" | "``" | "```" | "~" | "~~" | "~~~") && self.prose() && let Some(gone) = code::closed(&self.field.value, self.field.cursor) {
            self.field.value.replace_range(gone, "");
            self.closed = Some((self.field.value.len(), self.field.cursor));
        }
        true
    }
    /// Whether it is words, in which lists and blocks of code go on as they
    /// do in Markdown: no title, and no file or command given as it is.
    fn prose(&self) -> bool {
        self.look != TITLE && self.look != CODE
    }
    /// What is chosen, or the caret at both.
    fn chosen(&self) -> (usize, usize) {
        self.field.selection().unwrap_or((self.field.cursor, self.field.cursor))
    }
    /// A step of a list or of a block of code, which one Undo takes back.
    fn step(&mut self, edit: lists::Edit) -> bool {
        self.changed();
        if self.field.value.len() - edit.cut.len() + edit.text.len() > self.look.most {
            return false;
        }
        let before = self.field.clone();
        let backwards = before.cursor < before.anchor;
        self.field.value.replace_range(edit.cut.clone(), &edit.text);
        (self.field.anchor, self.field.cursor) = if backwards { (edit.to, edit.from) } else { (edit.from, edit.to) };
        self.run.end();
        self.remember(before, edit.cut, &edit.text);
        self.run.end();
        true
    }
    /// Puts `text` in the place of a piece of what is written, the caret
    /// behind it: a step of its own for Undo.
    pub fn put(&mut self, piece: Range<usize>, text: &str) -> bool {
        let caret = piece.start + text.len();
        self.step(lists::Edit::new(piece, text.to_owned(), caret))
    }
    /// The new line of a Return. In words a list goes on in it, an empty
    /// item goes a level out and from the outermost leaves the list, and a
    /// block of code is made, gone on in and left.
    pub fn new_line(&mut self) -> bool {
        let (text, (from, to)) = (&self.field.value, self.chosen());
        let edit = self.prose().then(|| code::goes_on(text, from, to).or_else(|| (from == to).then(|| lists::goes_on(text, from)).flatten())).flatten();
        let in_code = self.in_code();
        let fits = match edit {
            Some(edit) => self.step(edit),
            None => self.insert("\n"),
        };
        self.led_out = (in_code && !self.in_code()).then(|| self.line(self.field.cursor).start);
        fits
    }
    /// Whether a Return here is the text's own, and none that sends: in a
    /// block of code, behind the row that opens one, behind the one that
    /// closes it as long as that was just typed, and in the line that two
    /// empty ones led out to.
    pub fn keeps_return(&self) -> bool {
        let (from, to) = self.chosen();
        let typed = self.closed == Some((self.field.value.len(), self.field.cursor)) && from == to;
        self.prose() && (typed || self.led_out == Some(self.line(self.field.cursor).start) || code::goes_on(&self.field.value, from, to).is_some())
    }
    /// Forgets that it was led out of a block once the caret is elsewhere.
    fn stays_led_out(&mut self) {
        let start = self.led_out.map(|_| self.line(self.field.cursor).start);
        self.led_out.take_if(|led| start != Some(*led));
    }
    /// Whether the caret stands among the lines of a block of code.
    pub fn in_code(&self) -> bool {
        self.prose() && code::inside(&self.field.value, self.field.cursor)
    }
    /// Whether there is a block of code in it, wherever the caret is.
    pub fn has_code(&self) -> bool {
        self.prose() && !code::blocks(&self.field.value).is_empty()
    }
    /// Tab, or with `out` Shift+Tab, where it is the text's: the lines of
    /// code or the items of a list that are chosen, or that the caret is in,
    /// go one step in or out. Whether it was. What is at the edge already
    /// has it for a moment after its last step all the same.
    pub fn tab(&mut self, out: bool) -> bool {
        if !self.prose() {
            return false;
        }
        let (text, (from, to)) = (&self.field.value, self.chosen());
        let code = code::moves(text, from, to, out);
        let held = code.is_some() || lists::inside(text, self.field.cursor) && self.stepped.is_some_and(|at| at.elapsed() < STEPS);
        let Some(edit) = code.or_else(|| lists::moves(text, from, to, out)) else { return held };
        self.stepped = Some(Instant::now());
        self.step(edit)
    }
    /// Whether an arrow that goes on from here, down or to the right, has no
    /// line to go to under a block of code that ends the text.
    fn under_block(&self, down: bool) -> bool {
        let (text, at) = (&self.field.value, self.field.cursor);
        let closes = self.prose() && self.field.selection().is_none() && (down || at == text.len());
        closes && code::blocks(text).last().and_then(|block| block.closes.as_ref()).is_some_and(|row| row.end == text.len() && row.start <= at)
    }
    /// Deletes what is selected, if anything is.
    fn delete_selection(&mut self) -> bool {
        let Some((start, end)) = self.field.selection() else { return false };
        let before = self.field.clone();
        self.field.delete_selection();
        self.remember(before, start..end, "");
        true
    }
    /// What is chosen begins and ends at things, and in none: whoever came
    /// into one by a word or a double click takes the whole.
    fn whole_things(&mut self) {
        let things = self.things();
        if things.is_empty() {
            return;
        }
        let f = &mut self.field;
        let backwards = f.cursor < f.anchor;
        f.cursor = pieces::outside(&things, f.cursor, !backwards);
        f.anchor = pieces::outside(&things, f.anchor, backwards);
    }
    /// Where the line the cursor is in begins or ends, as it is written.
    fn line(&self, at: usize) -> Range<usize> {
        let text = &self.field.value;
        let start = text[..at].rfind('\n').map_or(0, |n| n + 1);
        start..text[at..].find('\n').map_or(text.len(), |n| at + n)
    }
    /// Where a key goes that goes to an edge: to that of the row the cursor
    /// shows on, and from there to that of its line. `whole` goes there at
    /// once.
    fn edge(&self, left: bool, whole: bool, deleting: bool, rect: Rect, scale: f64) -> usize {
        let at = self.field.cursor;
        let line = self.line(at);
        let (l, _) = self.layout(self.area(rect, scale));
        let row = l.rows[l.row(at)].clone();
        let edge = if left {
            row.start
        } else if row.end < line.end && !deleting {
            // The place after its last character, most often a space, is
            // the next row's.
            row.end - vt::graphemes(&l.text[row.clone()]).last().map_or(0, str::len)
        } else {
            row.end
        };
        match (whole || edge == at, left) {
            (false, _) => edge,
            (true, true) => line.start,
            (true, false) => line.end,
        }
    }
    pub fn select_all(&mut self) {
        self.changed();
        self.field.select_all();
    }
    pub fn scroll(&self, dy: f64, precise: bool, rect: Rect, scale: f64) {
        let a = self.area(rect, scale);
        let (l, _) = self.layout(a);
        let by = if precise { dy / self.look.line } else { dy };
        self.offset
            .set(crate::between(self.offset.get() - by, 0., (l.rows.len() as f64 - a.page()).max(0.)));
    }
    /// Shows the lines a page further up or down, with the cursor where it is.
    /// Whether there were more that way.
    pub fn page(&self, up: bool, rect: Rect, scale: f64) -> bool {
        let a = self.area(rect, scale);
        let rows = self.layout(a).0.rows.len();
        let was = self.offset.get();
        let to = crate::between(was + (a.page() - 1.).max(1.) * if up { -1. } else { 1. }, 0., (rows as f64 - a.page()).max(0.));
        // Less than a pixel is its end.
        let more = (to - was).abs() * f64::from(a.line) > 1.;
        if more {
            self.offset.set(to);
        }
        more
    }
    /// The bar at its right that says where one is in its words, with `rows` of
    /// them, where it does not show all: its place in pixels, how far it can go
    /// there, and how far its words can, in lines.
    fn bar(&self, rect: Rect, a: Area, rows: usize) -> Option<(Rect, f64, f64)> {
        let max = rows as f64 - a.page();
        let px = |n: f64| (a.scale * n).round() as i32;
        (max > 0.).then(|| {
            let height = ((f64::from(a.r.height) * a.page() / rows as f64).round() as i32).max(px(15.)).min(a.r.height);
            let room = f64::from(a.r.height - height);
            let y = a.r.y + (room * self.offset.get() / max).round() as i32;
            (Rect { x: rect.x + rect.width - px(7.), y, width: px(3.), height }, room, max)
        })
    }
    /// That bar, where a point of `rect` is on it or beside it at the end of
    /// the lines, over none of their letters.
    fn bar_at(&self, x: f64, y: f64, rect: Rect, scale: f64) -> Option<Rect> {
        let a = self.area(rect, scale);
        let rows = self.layout(a).0.rows.len();
        let (bar, ..) = self.bar(rect, a, rows)?;
        let from = (f64::from(bar.x) - 4. * scale).max(f64::from(a.r.x + a.r.width) - 3. * scale);
        (x >= from && rect.contains(x, y)).then_some(bar)
    }
    /// Whether a press there takes the bar, and not a place in the words.
    pub fn on_bar(&self, x: f64, y: f64, rect: Rect, scale: f64) -> bool {
        self.bar_at(x, y, rect, scale).is_some()
    }
    /// The words go where the bar is, held `at` so far from its top, with the
    /// pointer at `y`.
    fn bar_goes(&self, at: f64, y: f64, rect: Rect, scale: f64) {
        let a = self.area(rect, scale);
        let rows = self.layout(a).0.rows.len();
        if let Some((_, room, max)) = self.bar(rect, a, rows).filter(|(_, room, _)| *room > 0.) {
            self.offset.set(crate::between((y - at - f64::from(a.r.y)) / room * max, 0., max));
        }
    }
    /// The pointer in one whose lines are moved by `goes_on` with every frame:
    /// held past those in sight, it goes on choosing.
    pub fn mouse_on(&mut self, m: &Mouse, rect: Rect, scale: f64) -> bool {
        let a = self.area(rect, scale);
        let chooses = m.kind == MouseKind::Dragged && self.field.dragging && self.bar.is_none();
        let past = if chooses { a.past(m.y) } else { 0. };
        let since = self.pulled.map_or_else(Instant::now, |(.., since)| since);
        self.pulled = (past != 0.).then_some((m.x, m.y, since));
        self.mouse(&Mouse { y: m.y - past * f64::from(a.line), ..*m }, rect, scale)
    }
    /// Whether a pointer is held past its lines in sight.
    pub fn pulls(&self) -> bool {
        self.pulled.is_some()
    }
    /// Moves its lines by as much as is due now under a pointer that is held
    /// past them, and chooses on to there.
    pub fn goes_on(&mut self, rect: Rect, scale: f64) {
        // Another may have let go of it meanwhile.
        self.pulled.take_if(|_| !self.field.dragging);
        let Some((x, y, since)) = self.pulled else { return };
        let a = self.area(rect, scale);
        let rows = self.layout(a).0.rows.len() as f64;
        let (past, passed) = (a.past(y), since.elapsed().min(LATE).as_secs_f64());
        self.offset.set(crate::between(self.offset.get() + pull_pace(past) * passed, 0., (rows - a.page()).max(0.)));
        self.pulled = Some((x, y, Instant::now()));
        self.mouse(&Mouse { kind: MouseKind::Dragged, button: 0, x, y: y - past * f64::from(a.line), modifiers: 0, clicks: 1 }, rect, scale);
    }
    pub fn mouse(&mut self, m: &Mouse, rect: Rect, scale: f64) -> bool {
        if m.button != 0 {
            return false;
        }
        if m.kind == MouseKind::Up && self.field.dragging {
            self.field.dragging = false;
            (self.bar, self.pulled) = (None, None);
            self.lets_go();
            return true;
        }
        if m.kind == MouseKind::Down {
            // The bar is taken where it is pressed; beside it, it comes there.
            self.bar = self.bar_at(m.x, m.y, rect, scale).map(|bar| {
                let (at, high) = (m.y - f64::from(bar.y), f64::from(bar.height));
                if (0. ..high).contains(&at) { at } else { high / 2. }
            });
            self.field.dragging |= self.bar.is_some();
        }
        if let Some(at) = self.bar.filter(|_| self.field.dragging) {
            self.carried = None;
            self.bar_goes(at, m.y, rect, scale);
            return true;
        }
        if m.kind == MouseKind::Down {
            let thing = if m.clicks < 2 && m.modifiers & modifiers::SHIFT == 0 && self.heard.is_none() { self.thing_at(m.x, m.y, rect, scale) } else { None };
            self.carried = thing.map(|thing| moved::Carried::new(thing.at, (m.x, m.y)));
        }
        let drag = m.kind == MouseKind::Dragged && self.field.dragging;
        if !drag && !(m.kind == MouseKind::Down && rect.contains(m.x, m.y)) {
            return false;
        }
        let a = self.area(rect, scale);
        self.field.clear_composing();
        let (l, _) = self.layout(a);
        let y = (m.y - a.r.y as f64) / a.line as f64;
        let i = (y + self.offset.get()).floor().max(0.) as usize;
        let at = self.unheard(l.pos(i.min(l.rows.len() - 1), m.x - a.r.x as f64));
        drop(l);
        self.changed();
        // What is pressed is in sight: nothing moves under the pointer, but
        // where it is held past the lines, by `goes_on`.
        self.reveal.set(drag && self.pulled.is_none());
        self.run.end();
        self.field.dragging = true;
        if drag && self.carried.is_some() {
            self.carries(at, (m.x, m.y), scale);
            return true;
        }
        if drag { self.field.drag_to(at) } else { self.field.press_at(at, m.modifiers & modifiers::SHIFT != 0, m.clicks) }
        self.whole_things();
        true
    }
    /// A place in what is laid out, as a place in what is written: the
    /// words heard at the cursor are not written yet.
    fn unheard(&self, at: usize) -> usize {
        let Some(heard) = &self.heard else { return at };
        let f = &self.field;
        let extra = f.composing.len() + heard.text.len();
        if at <= f.cursor {
            at
        } else if at < f.cursor + extra {
            f.cursor
        } else {
            (at - extra).min(f.value.len())
        }
    }
    fn vertical(&mut self, dir: isize, extend: bool, rect: Rect, scale: f64) {
        let (l, pos) = self.layout(self.area(rect, scale));
        let row = l.row(pos);
        let x = self.column.unwrap_or_else(|| l.x(row, pos));
        let at = if dir < 0 && row == 0 {
            0
        } else if dir > 0 && row + 1 >= l.rows.len() {
            l.text.len()
        } else {
            l.pos(row.saturating_add_signed(dir).min(l.rows.len() - 1), x)
        };
        let at = self.unheard(at);
        drop(l);
        self.column = Some(x);
        self.run.end();
        self.field.set_cursor(at, extend);
    }
    pub fn key(&mut self, view: View, key: &Key, rect: Rect, scale: f64) -> bool {
        let key = &*super::text_keys::plain(key, true);
        let held = key.modifiers;
        let shift = held & modifiers::SHIFT != 0;
        let ctrl = held & modifiers::CONTROL != 0;
        let cmd = held & modifiers::COMMAND != 0;
        let primary = cmd || cfg!(target_os = "linux") && ctrl;
        let word = held & modifiers::OPTION != 0 || cfg!(target_os = "linux") && ctrl;
        self.reveal.set(true);
        self.stays_led_out();
        if key.composing {
            // What is composed on was told before this key, as
            // `Event::Marked`, and stays: only what came of it is typed.
            let on = (std::mem::take(&mut self.field.composing), self.field.composing_cursor);
            let fits = self.insert(&key.text);
            (self.field.composing, self.field.composing_cursor) = on;
            return fits;
        }
        self.field.clear_composing();
        if let Some(fits) = self.ruled(key) {
            return fits;
        }
        if matches!(key.code, 0x7d | 0x7e) && !cmd {
            self.vertical(if key.code == 0x7e { -1 } else { 1 }, shift, rect, scale);
            return true;
        }
        self.column = None;
        let base = key.base.to_ascii_lowercase();
        if primary {
            match base.as_str() {
                "a" => {
                    self.select_all();
                    return true;
                }
                "z" | "y" => {
                    self.undo(shift || base == "y");
                    return true;
                }
                "v" => {
                    #[cfg(target_os = "linux")]
                    view.read_paste();
                    return true;
                }
                "x" | "c" => {
                    if let Some(s) = self.field.selected_text()
                        && view.set_pasteboard_text(s).is_ok()
                        && base == "x"
                    {
                        self.delete_selection();
                    }
                    return true;
                }
                _ => {}
            }
        }
        if matches!(
            key.code,
            0x7b | 0x7c | 0x33 | 0x75 | 0x73 | 0x77 | 0x7e | 0x7d
        ) {
            let left = matches!(key.code, 0x7b | 0x33 | 0x73 | 0x7e);
            let deleting = matches!(key.code, 0x33 | 0x75);
            if deleting && self.delete_selection() {
                return true;
            }
            let by_line = cmd || matches!(key.code, 0x73 | 0x77);
            let edge = by_line
                .then(|| self.edge(left, ctrl, deleting, rect, scale))
                // From a line's edge, deleting takes the break after it.
                .filter(|&to| to != self.field.cursor || !deleting);
            let things = self.things();
            let f = &mut self.field;
            let to = if matches!(key.code, 0x7e | 0x7d)
                || (primary && matches!(key.code, 0x73 | 0x77))
            {
                if left { 0 } else { f.value.len() }
            } else if let Some(to) = edge {
                to
            } else if word && !by_line {
                let mut probe = f.clone();
                if left {
                    probe.move_left(false, true, false)
                } else {
                    probe.move_right(false, true, false)
                }
                probe.cursor
            } else if !shift && let Some((a, b)) = f.selection() {
                if left { a } else { b }
            } else if left {
                vt::graphemes(&f.value[..f.cursor])
                    .last()
                    .map_or(0, |s| f.cursor - s.len())
            } else {
                f.cursor
                    + vt::graphemes(&f.value[f.cursor..])
                        .next()
                        .map_or(0, str::len)
            };
            // Over a thing it goes as over one letter.
            let to = pieces::outside(&things, to, !left);
            if deleting {
                let before = f.clone();
                let cut = to.min(f.cursor)..to.max(f.cursor);
                f.set_cursor(to, true);
                f.delete_selection();
                let thing = things.iter().any(|piece| piece.at.start < cut.end && piece.at.end > cut.start);
                if thing {
                    self.run.end();
                }
                self.remember(before, cut, "");
                if thing {
                    self.run.end();
                }
            } else {
                f.set_cursor(to, shift);
                self.run.end();
            }
            return true;
        }
        primary || ctrl || self.insert(&key.text)
    }
    /// Whether the caret is in an item of a list, whose tabs are its own also
    /// where it goes no further in.
    pub fn in_item(&self) -> bool {
        self.prose() && lists::inside(&self.field.value, self.field.cursor)
    }
    /// What a key does that a text has a rule of its own for, and whether
    /// what came of it fits.
    fn ruled(&mut self, key: &Key) -> Option<bool> {
        let held = key.modifiers & (modifiers::SHIFT | modifiers::CONTROL | modifiers::OPTION | modifiers::COMMAND);
        let shift = held & modifiers::SHIFT != 0;
        match key.code {
            // A Return that is left to the field is a new line, the number
            // pad's Enter too, whose own character is none that is written.
            0x24 | 0x4c if shift || held & (modifiers::CONTROL | modifiers::COMMAND) == 0 => Some(self.new_line()),
            // A tab is no blank among the words of an item.
            0x30 if held & !modifiers::SHIFT == 0 && (self.tab(shift) || self.in_item()) => Some(true),
            // From wherever it is on the row that closes the block.
            0x7c | 0x7d if held == 0 && self.under_block(key.code == 0x7d) => {
                self.field.set_cursor(self.field.value.len(), false);
                Some(self.insert("\n"))
            }
            _ => None,
        }
    }
    /// Draws a part of line `i` in its place in `r`, the letters in `ink` and
    /// each thing as one.
    fn paint_part(&self, p: &mut Paint<'_, '_>, r: Rect, (l, i): (&Layout, usize), of: Range<usize>, ink: Rgb, theme: &Theme) {
        for stretch in l.among().stretches(of) {
            let x = l.x(i, stretch.start()).round() as i32;
            let r = Rect { x: r.x + x, width: (r.width - x).max(0), ..r };
            match stretch {
                Stretch::Letters(at) if l.marks.is_empty() => p.text(r, &l.text[at], self.look.style, Align::Start, ink),
                Stretch::Letters(at) => self.paint_marked(p, Rect { x: r.x - x, width: r.width + x, ..r }, (l, i), at, ink, theme),
                Stretch::Thing(laid) => pieces::paint(p, r, laid, self.look.style, self.over.get() == Some(laid.piece.at.start), theme),
            }
        }
    }
    /// Letters of which some look as they will read.
    fn paint_marked(&self, p: &mut Paint<'_, '_>, r: Rect, (l, i): (&Layout, usize), of: Range<usize>, ink: Rgb, theme: &Theme) {
        use marks::Ink;
        for (at, shown) in marks::within(&l.marks, of) {
            let (x, end) = (l.x(i, at.start).round() as i32, l.x(i, at.end).round() as i32);
            let place = Rect { x: r.x + x, width: (r.width - x).max(0), ..r };
            let color = match shown.map(|shown| shown.ink) {
                Some(Ink::Sign) => theme.chrome.tertiary,
                Some(Ink::Link) if ink == theme.chrome.label => theme.accent(),
                Some(Ink::Struck) => theme.chrome.secondary,
                Some(Ink::Code(tone)) if ink == theme.chrome.label => tone.ink(theme),
                _ => ink,
            };
            if shown.is_some_and(|shown| shown.ink == Ink::Dot) {
                let side = p.px(4.5);
                let middle = r.y + (r.height + p.px(1.)) / 2;
                p.fill(Rect { x: r.x + (x + end - side) / 2, y: middle - side / 2, width: side, height: side }, 2.25, tint(color, 0xff));
                continue;
            }
            p.text(place, &l.text[at], shown.map_or(self.look.style, |shown| shown.style), Align::Start, color);
            if shown.is_some_and(|shown| shown.ink == Ink::Struck) {
                p.fill(Rect { y: r.y + r.height / 2, width: end - x, height: p.px(1.).max(1), ..place }, 0., tint(color, 0xff));
            }
        }
    }
    pub fn draw_focused(&self, p: &mut Paint<'_, '_>, rect:Rect, theme:&Theme, placeholder:&str, focused:bool) -> Rect {
        let a = self.area(rect, p.scale);
        let (l, pos) = self.layout(a);
        let top = self.offset.get();
        let accent = theme.chrome.status[1];
        let mut caret = Rect {
            x: a.r.x,
            y: a.r.y,
            width: p.px(1.5).max(1),
            height: p.px(self.look.style.font().0 + 4.5).min(a.line),
        };
        // On a page that scrolls it stays inside the page, and what is
        // painted after it does too.
        let page = p.clip();
        p.marks.push(super::renderer::Mark::Clip(Some(page.map_or(a.r, |page| a.r.within(page)))));
        let first = top.floor() as usize;
        let focus = l.row(pos);
        // The level stands behind the caret where no controls of talking are.
        let spoken = self.heard.as_ref().is_some_and(|heard| heard.at_caret);
        let mut said_at = None;
        for (i, row) in l
            .rows
            .iter()
            .enumerate()
            .skip(first)
            .take(a.page().ceil() as usize + 1)
        {
            let r = Rect {
                y: a.r.y + ((i as f64 - top) * a.line as f64).round() as i32,
                height: a.line,
                ..a.r
            };
            // What is selected is replaced by the words heard, which stand
            // at the cursor, at its one end.
            let shifted = |at: usize| if self.heard.is_some() && at > self.field.cursor { at + self.heard.as_ref().map_or(0, |h| h.text.len()) } else { at };
            if let Some((s, e)) = self
                .field
                .selection()
                .filter(|_| self.field.composing.is_empty())
                .map(|(s, e)| (shifted(s), shifted(e)))
                && s < row.end
                && row.start < e
            {
                let x = l.x(i, s).round() as i32;
                p.fill(
                    Rect {
                        x: r.x + x,
                        width: (l.x(i, e).round() as i32 - x).max(1),
                        ..r
                    },
                    2.,
                    if focused { tint(theme.selection, 255) } else { theme.selected_idle() },
                );
            }
            if i == focus && spoken {
                said_at = Some(Rect { x: r.x + l.x(i, pos).round() as i32, width: caret.width, ..r });
            }
            if i == focus && focused {
                caret.x = r.x + l.x(i, pos).round() as i32;
                caret.y = r.y + (r.height - caret.height) / 2;
                if self.field.selection().is_none() || !self.field.composing.is_empty() {
                    p.fill(caret, 0., tint(accent, 255));
                }
            }
            if l.text.is_empty() && said_at.is_some() {
                // What it asks for is told by the level's words.
            } else if l.text.is_empty() {
                // On as many lines as there is room for: cut short, it says
                // nothing.
                let (style, width) = (self.look.style, r.width - p.px(4.));
                let most = (a.page() as usize).max(1);
                let hint = wrap(placeholder, f64::from(width) / p.scale, |words| style.wide(words));
                for (at, line) in hint.iter().take(most).enumerate() {
                    let words = if at + 1 == most { &placeholder[line.start..] } else { placeholder[line.clone()].trim_end() };
                    let r = Rect { x: r.x + p.px(4.), y: r.y + at as i32 * a.line, width, ..r };
                    p.text(r, words, style, Align::Start, theme.chrome.secondary);
                }
            } else if let Some(heard) = self.heard.as_ref().filter(|h| !h.text.is_empty()) {
                // The words being said: those that may still change are
                // lighter than what stands.
                let start = self.field.cursor + self.field.composing.len();
                let soft = start + heard.settled.min(heard.text.len());
                let end = start + heard.text.len();
                let mut at = row.start;
                for (to, ink) in [(start, theme.chrome.label), (soft, theme.chrome.label), (end, theme.chrome.tertiary), (row.end, theme.chrome.label)] {
                    let to = crate::between(to, at, row.end);
                    if to > at && l.text.is_char_boundary(at) && l.text.is_char_boundary(to) {
                        self.paint_part(p, r, (&l, i), at..to, ink, theme);
                    }
                    at = to;
                }
            } else {
                self.paint_part(p, r, (&l, i), row.clone(), theme.chrome.label, theme);
                self.paint_wrong(p, r, &l, i, theme);
            }
        }
        p.marks.push(super::renderer::Mark::Clip(page));
        if let Some((bar, ..)) = self.bar(rect, a, l.rows.len()) {
            p.fill(bar, 1.5, tint(theme.chrome.secondary, if self.bar.is_some() && self.field.dragging { 190 } else { 110 }));
        }
        if let Some(at) = said_at {
            super::voice::at_caret(p, theme, at, rect, l.text.is_empty());
        }
        caret
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// What a key makes of a text with the caret at `~|`, and `|~` where what
    /// is chosen begins.
    fn pressed(field: &mut Editor, code: u16, held: usize) -> String {
        assert_eq!(field.ruled(&Key { code, modifiers: held, ..Key::default() }), Some(true));
        shown(field)
    }
    fn shown(field: &Editor) -> String {
        let mut text = field.field.value.clone();
        let chosen = field.field.selection().map(|_| field.field.anchor);
        for (at, sign) in [(field.field.cursor, "~|")].into_iter().chain(chosen.map(|at| (at, "|~"))).collect::<std::collections::BTreeMap<_, _>>().into_iter().rev() {
            text.insert_str(at, sign);
        }
        text
    }
    fn written(mut field: Editor, text: &str) -> Editor {
        field.field.value = text.replace("|~", "").replace("~|", "");
        let plain = |sign: &str, other: &str| text.replace(other, "").find(sign);
        field.field.set_cursor(plain("|~", "~|").or(plain("~|", "|~")).unwrap(), false);
        field.field.set_cursor(plain("~|", "|~").unwrap(), true);
        field
    }
    const RETURN: u16 = 0x24;
    const TAB: u16 = 0x30;
    const DOWN: u16 = 0x7d;
    #[test]
    fn a_list_goes_on_in_the_next_line_of_words_and_an_empty_item_leaves_it() {
        for (before, after) in [
            ("- one~|", "- one\n- ~|"),
            ("- one\n- ~|", "- one\n~|"),
            ("  * one~| two", "  * one\n  * ~| two"),
            ("- one\n  - ~|", "- one\n- ~|"),
            ("9. nine~|\n10. ten", "9. nine\n10. ~|\n11. ten"),
            ("1) one~|", "1) one\n2) ~|"),
            ("- [x] done~|", "- [x] done\n- [ ] ~|"),
            ("- [ ] ~|", "~|"),
            ("-one~|", "-one\n~|"),
            ("2026. ~|", "~|"),
            ("20261. a year~|", "20261. a year\n20262. ~|"),
            ("```\n  - a~|", "```\n  - a\n  ~|"),
            ("```\nx\n```\n- a~|", "```\nx\n```\n- a\n- ~|"),
            // What is chosen becomes a line, and no item.
            ("- |~one~|", "- \n~|"),
        ] {
            for field in [Editor::chat, Editor::answer, Editor::new, Editor::commit, Editor::body] {
                assert_eq!(pressed(&mut written(field(String::new()), before), RETURN, 0), after, "{before}");
            }
        }
        // What is no prose has what was pressed.
        for field in [Editor::title, Editor::code] {
            assert_eq!(pressed(&mut written(field(String::new()), "- one~|"), RETURN, 0), "- one\n~|");
        }
    }
    #[test]
    fn tab_moves_an_item_and_one_undo_takes_a_step_back_with_its_numbers() {
        let text = "1. one\n2. two~|\n3. three";
        let mut field = written(Editor::chat(String::new()), text);
        let inner = "1. one\n   1. two~|\n2. three";
        assert_eq!(pressed(&mut field, TAB, 0), inner);
        assert_eq!(field.undoable(), 1);
        let undone = |field: &mut Editor, redo: bool| {
            field.undo(redo);
            shown(field)
        };
        assert_eq!(undone(&mut field, false), text);
        assert_eq!(undone(&mut field, true), inner);
        // A letter typed next is a step of its own.
        assert!(field.insert("s"));
        assert_eq!(undone(&mut field, false), inner);
        // Out again, and pressed once more right after that it is still the
        // list's: at the edge there is nothing to do.
        assert_eq!(pressed(&mut field, TAB, modifiers::SHIFT), text);
        assert!(field.tab(true));
        field.stepped = field.stepped.and_then(|at| at.checked_sub(STEPS));
        assert!(!field.tab(true));
        // The first item has nothing to go under, and gets no tab.
        let mut field = written(Editor::chat(String::new()), "- one~|");
        assert!(!field.tab(false));
        assert_eq!(pressed(&mut field, TAB, 0), "- one~|");
        // In other words Tab is nobody's, and is written.
        assert!(!written(Editor::chat(String::new()), "one~|").tab(false));
    }
    #[test]
    fn what_was_chosen_backwards_stays_so_as_tab_moves_it() {
        let mut field = written(Editor::chat(String::new()), "- a\n- b~|\n- c|~");
        assert_eq!(pressed(&mut field, TAB, 0), "- a\n  - b~|\n  - c|~");
        assert_eq!(pressed(&mut field, TAB, modifiers::SHIFT), "- a\n- b~|\n- c|~");
        let mut field = written(Editor::chat(String::new()), "```\n~|a\nb|~\n```");
        assert_eq!(pressed(&mut field, TAB, 0), "```\n  ~|a\n  b|~\n```");
    }
    #[test]
    fn a_return_in_a_block_of_code_is_the_texts_own_and_a_closing_row_ends_it() {
        let mut field = written(Editor::chat(String::new()), "Look:\n```rust~|");
        assert!(field.keeps_return());
        assert_eq!(pressed(&mut field, RETURN, 0), "Look:\n```rust\n~|\n```");
        for letter in "let a;".chars() {
            assert!(field.insert(&letter.to_string()));
        }
        assert!(field.keeps_return());
        assert_eq!(pressed(&mut field, RETURN, 0), "Look:\n```rust\nlet a;\n~|\n```");
        // The row typed takes the place of the one that was made.
        for tick in ["`", "`", "`"] {
            assert!(field.insert(tick));
        }
        assert_eq!(shown(&field), "Look:\n```rust\nlet a;\n```~|");
        assert!(field.keeps_return());
        assert_eq!(pressed(&mut field, RETURN, 0), "Look:\n```rust\nlet a;\n```\n~|");
        assert!(!field.keeps_return());
        // Come back to, or pasted, it is the end of a text that can be sent.
        let mut field = written(Editor::chat(String::new()), "```\na\n```~|");
        assert!(!field.keeps_return());
        // The arrow down goes to a line under it.
        assert_eq!(pressed(&mut field, DOWN, 0), "```\na\n```\n~|");
        assert!(!written(Editor::chat(String::new()), "words~|").keeps_return());
        assert!(!written(Editor::code(String::new()), "```~|").keeps_return());
    }
    /// The arrow that leaves a block does it from wherever it is on the row
    /// that closes it: nothing goes into the code, and the row stays whole.
    #[test]
    fn an_arrow_out_of_a_block_leaves_the_code_and_its_row_as_they_are() {
        for (before, after) in [("```\n\n~|```", "```\n\n```\n~|"), ("```\n}\n`~|``", "```\n}\n```\n~|"), ("```\na\n```~|", "```\na\n```\n~|")] {
            let mut field = written(Editor::chat(String::new()), before);
            assert_eq!(pressed(&mut field, DOWN, 0), after, "{before}");
            // From there it has no rule: it stays, however often it is pressed.
            assert_eq!(field.ruled(&Key { code: DOWN, ..Key::default() }), None, "{before}");
        }
    }
    /// Two empty lines lead out of a block, and are written between two parts
    /// of it as well: a Return in the line they led to is a line still, and
    /// sends no half. It sends once the caret went from there.
    #[test]
    fn a_return_in_the_line_that_two_empty_ones_led_out_to_sends_nothing() {
        let out = || {
            let mut field = written(Editor::chat(String::new()), "```\npass~|\n```");
            for _ in 0..3 {
                pressed(&mut field, RETURN, 0);
            }
            assert_eq!(shown(&field), "```\npass\n```\n~|");
            assert!(field.keeps_return() && !field.in_code() && field.has_code());
            assert!(field.insert("def second():"));
            assert!(field.keeps_return());
            field
        };
        let mut field = out();
        assert_eq!(pressed(&mut field, RETURN, 0), "```\npass\n```\ndef second():\n~|");
        assert!(!field.keeps_return());
        // Gone to another line and back it is a line as any other.
        let mut field = out();
        field.field.set_cursor(5, false);
        assert!(field.insert("x"));
        let end = field.field.value.len();
        field.field.set_cursor(end, false);
        assert!(!field.keeps_return());
        // A step back into the code, and forth again.
        let mut field = out();
        field.undo(false);
        field.undo(false);
        assert!(field.in_code() && field.keeps_return());
        field.undo(true);
        assert!(!field.in_code() && !field.keeps_return());
    }
    #[test]
    fn clicks_take_a_word_or_a_line_and_the_pointer_held_goes_on_by_them() {
        let mut editor = Editor::new("one two\nthree four\nfive six".into());
        let r = Rect { x: 0, y: 0, width: 800, height: 400 };
        let area = editor.area(r, 1.);
        // Over the end of `before` in the line `row`.
        let mut at = |kind, clicks, row: i32, before: &str| {
            let (x, y) = (f64::from(area.r.x) + Style::Entry.wide(before), f64::from(area.r.y + area.line * row + area.line / 2));
            editor.mouse(&Mouse { kind, button: 0, x, y, modifiers: 0, clicks }, r, 1.);
            editor.field.selected_text().unwrap_or_default().to_owned()
        };
        assert_eq!(at(MouseKind::Down, 2, 1, "thr"), "three");
        assert_eq!(at(MouseKind::Dragged, 2, 1, "th"), "three");
        assert_eq!(at(MouseKind::Dragged, 2, 2, "fi"), "three four\nfive");
        assert_eq!(at(MouseKind::Dragged, 2, 0, "one t"), "two\nthree");
        at(MouseKind::Up, 2, 0, "one t");
        assert_eq!(at(MouseKind::Down, 3, 1, "thr"), "three four");
        assert_eq!(at(MouseKind::Dragged, 3, 1, "th"), "three four");
        assert_eq!(at(MouseKind::Dragged, 3, 2, "f"), "three four\nfive six");
        assert_eq!(at(MouseKind::Dragged, 3, 0, "o"), "one two\nthree four");
    }
    /// A press took its line to the top of the field, and so did a letter
    /// written there: asked how high it is to be, the field took itself for
    /// one line high.
    #[test]
    fn a_line_in_sight_stays_where_it_is_pressed_and_written_in() {
        let mut editor = Editor::chat((1..=40).map(|n| format!("line {n}")).collect::<Vec<_>>().join("\n"));
        let line = editor.look.line as i32;
        let r = Rect { x: 0, y: 0, width: 800, height: 10 * line + 2 * editor.look.inset.1 as i32 };
        // As it is painted: its height asked for first, at both widths it may
        // have.
        let top = |editor: &Editor| {
            assert_eq!((editor.rows(800, 1.), editor.rows(760, 1.)), (40, 40));
            editor.layout(editor.area(r, 1.));
            editor.offset.get()
        };
        let press = |editor: &mut Editor, y: f64| {
            for kind in [MouseKind::Down, MouseKind::Up] {
                editor.mouse(&Mouse { kind, button: 0, x: 30., y: f64::from(editor.area(r, 1.).r.y) + y * f64::from(line), modifiers: 0, clicks: 1 }, r, 1.);
            }
        };
        assert_eq!(top(&editor), 30., "it opens where one writes on");
        editor.scroll(1000., true, r, 1.);
        assert_eq!(top(&editor), 0., "and stays where it is scrolled to");
        press(&mut editor, 7.5);
        assert_eq!((top(&editor), &editor.field.value[..editor.field.cursor].lines().count()), (0., &8));
        assert!(editor.insert("x"));
        assert_eq!(top(&editor), 0.);
        // A line cut by the edge is whole once it is written in, and not
        // before: nothing moves under the pointer.
        editor.scroll(-f64::from(line) * 12.5, true, r, 1.);
        press(&mut editor, 0.2);
        assert_eq!(top(&editor), 12.5);
        assert!(editor.insert("x"));
        assert_eq!(top(&editor), 12.);
        // What one writes in comes into sight by as little as it takes.
        editor.scroll(1000., true, r, 1.);
        assert_eq!(top(&editor), 0.);
        assert!(editor.insert("x"));
        assert_eq!(top(&editor), 3.);
    }
    /// The bar beside a long text was drawn and could not be taken, and lay
    /// over the last letters of its lines.
    #[test]
    fn the_bar_beside_the_words_is_taken_by_the_pointer_and_none_of_the_words_with_it() {
        let mut editor = Editor::chat((1..=40).map(|n| format!("line {n}")).collect::<Vec<_>>().join("\n"));
        let r = Rect { x: 100, y: 50, width: 800, height: 210 };
        let does = |editor: &mut Editor, kind: MouseKind, x: f64, y: f64| editor.mouse(&Mouse { kind, button: 0, x, y, modifiers: 0, clicks: 1 }, r, 1.);
        editor.scroll(1000., true, r, 1.);
        let a = editor.area(r, 1.);
        let (bar, ..) = editor.bar(r, a, 40).unwrap();
        assert_eq!((bar.y, bar.height, a.r.x + a.r.width), (50, 53, 892));
        assert!(!editor.on_bar(888., 60., r, 1.) && editor.on_bar(890., 60., r, 1.) && editor.on_bar(899., 250., r, 1.));
        let (caret, wrote) = (editor.field.cursor, editor.field.value.clone());
        // Held in its middle it goes with the pointer, also past the field,
        // and no caret comes with it.
        assert!(does(&mut editor, MouseKind::Down, 894., 70.) && editor.offset.get() == 0.);
        assert!(does(&mut editor, MouseKind::Dragged, 700., 148.5));
        assert_eq!(editor.offset.get(), 15.);
        assert!(does(&mut editor, MouseKind::Dragged, 894., 900.) && editor.offset.get() == 30.);
        assert!(does(&mut editor, MouseKind::Up, 894., 900.) && !editor.field.dragging && !does(&mut editor, MouseKind::Dragged, 894., 60.));
        // Pressed beside it, it comes there; and the words are as they were.
        assert!(does(&mut editor, MouseKind::Down, 894., 60.) && editor.offset.get() == 0.);
        does(&mut editor, MouseKind::Up, 894., 60.);
        assert_eq!((editor.field.cursor, editor.field.selection(), &editor.field.value), (caret, None, &wrote));
        // Where all is in sight there is none, and that place is the words'.
        let mut short = Editor::chat("one".into());
        assert!(!short.on_bar(894., 60., r, 1.) && does(&mut short, MouseKind::Down, 894., 60.) && short.field.cursor == 3);
    }
    /// Held still past the last line, the pointer chose nothing more.
    #[test]
    fn choosing_goes_on_under_a_pointer_that_is_held_past_the_words_and_stops_at_their_end() {
        let mut editor = Editor::chat((1..=40).map(|n| format!("line {n}")).collect::<Vec<_>>().join("\n"));
        let r = Rect { x: 0, y: 100, width: 800, height: 210 };
        let does = |editor: &mut Editor, kind: MouseKind, y: f64| editor.mouse_on(&Mouse { kind, button: 0, x: 400., y, modifiers: 0, clicks: 1 }, r, 1.);
        let lines = |editor: &Editor| editor.field.selection().map_or(0, |(from, to)| editor.field.value[from..to].lines().count());
        editor.scroll(1000., true, r, 1.);
        assert!(does(&mut editor, MouseKind::Down, 110.) && does(&mut editor, MouseKind::Dragged, 300.) && !editor.pulls());
        assert_eq!((lines(&editor), editor.offset.get()), (10, 0.));
        assert!(does(&mut editor, MouseKind::Dragged, 360.) && editor.pulls());
        assert_eq!((lines(&editor), editor.offset.get()), (10, 0.), "the pointer alone moves nothing");
        let late = |editor: &mut Editor| {
            let (x, y, since) = editor.pulled.unwrap();
            editor.pulled = Some((x, y, since - LATE));
            editor.goes_on(r, 1.);
            editor.offset.get()
        };
        // Two and a half lines out: 45 or so a second, and faster further out.
        let one = late(&mut editor);
        assert!((4. ..5.).contains(&one) && lines(&editor) == 11 + one as usize - 1 + usize::from(one.fract() > 0.), "{one} {}", lines(&editor));
        while late(&mut editor) < 30. {}
        assert_eq!(lines(&editor), 40, "no further than the end");
        // Back among them it stands still again, and lets go with the button.
        assert!(does(&mut editor, MouseKind::Dragged, 200.) && !editor.pulls());
        does(&mut editor, MouseKind::Dragged, 40.);
        assert!(late(&mut editor) < 30. && does(&mut editor, MouseKind::Up, 40.) && !editor.pulls() && !editor.field.dragging);
        // Nor does it go on where something else took the pointer from it.
        does(&mut editor, MouseKind::Down, 200.);
        does(&mut editor, MouseKind::Dragged, 400.);
        editor.field.dragging = false;
        editor.goes_on(r, 1.);
        assert!(!editor.pulls());
    }
    /// On a page higher than its window the field, and what stands under it,
    /// ran over the line at the window's foot.
    #[test]
    fn a_field_on_a_page_that_scrolls_is_kept_in_it_with_all_that_is_painted_after() {
        use crate::app::renderer::Mark;
        let editor = Editor::new("one\ntwo\nthree".into());
        let at = Rect { x: 10, y: 0, width: 200, height: 200 };
        let own = editor.area(at, 1.).r;
        let clips = |page: Option<Rect>| {
            let mut marks: Vec<_> = page.map(|page| Mark::Clip(Some(page))).into_iter().collect();
            editor.draw_focused(&mut Paint { marks: &mut marks, scale: 1. }, at, &crate::app::theme::DARK, "", true);
            marks.iter().filter_map(|mark| if let Mark::Clip(clip) = mark { Some(*clip) } else { None }).collect::<Vec<_>>()
        };
        assert_eq!(clips(None), [Some(own), None]);
        let page = Rect { x: 0, y: 20, width: 300, height: 60 };
        assert_eq!(clips(Some(page)), [Some(page), Some(Rect { y: 20, height: 60, ..own }), Some(page)]);
        // Scrolled out of sight, nothing of it shows.
        let above = Rect { y: 400, ..page };
        assert_eq!(clips(Some(above))[1].map(|clip| clip.height), Some(0));
    }
    /// “Message. Left empty, Codex…” said nothing in a panel as wide as it is
    /// at first, over two empty lines.
    #[test]
    fn a_hint_goes_on_in_the_next_line_where_the_field_has_one() {
        use crate::app::renderer::Mark;
        let editor = Editor::new(String::new());
        let hint = "Message. Left empty, Codex writes it.";
        let said = |width: i32, lines: f64| {
            let mut marks = Vec::new();
            let height = (editor.look.line * lines + 2. * editor.look.inset.1).ceil() as i32;
            editor.draw_focused(&mut Paint { marks: &mut marks, scale: 1. }, Rect { x: 10, y: 0, width, height }, &crate::app::theme::DARK, hint, true);
            let words = marks.iter().filter_map(|mark| if let Mark::Label { text, y, .. } = mark { Some((text.to_string(), *y)) } else { None });
            words.collect::<Vec<_>>()
        };
        assert_eq!(said(600, 3.).into_iter().map(|(words, _)| words).collect::<Vec<_>>(), [hint]);
        let narrow = said(180, 3.);
        assert!((2..=3).contains(&narrow.len()) && narrow.windows(2).all(|two| two[0].1 < two[1].1), "{narrow:?}");
        assert_eq!(narrow.iter().map(|(words, _)| words.as_str()).collect::<Vec<_>>().join(" "), hint);
        // A field of one line has it whole: it is cut where it is drawn.
        assert_eq!(said(180, 1.).into_iter().map(|(words, _)| words).collect::<Vec<_>>(), [hint]);
    }
    #[test]
    fn wraps_graphemes_keeps_all_bytes_and_includes_empty_rows() {
        let text = "a🧑🏽‍💻b\n\ne\u{301}a\n";
        let rows = wrap(text, 1., |s| vt::graphemes(s).count() as f64);
        assert_eq!(
            rows.into_iter().map(|r| &text[r]).collect::<Vec<_>>(),
            ["a", "🧑🏽‍💻", "b", "", "e\u{301}", "a", ""]
        );
    }
    #[test]
    fn read_only_messages_keep_every_grapheme_and_blank_row_at_any_width() {
        let text = "İşi seç 🧑🏽‍💻.\n\nملف 🧑🏽‍💻 e\u{301}a\n終わり\n";
        for points in [1., 30., 100., 900.] {
            let rows = display_lines(text, points);
            let strings = rows.iter().map(|r| &text[r.clone()]).collect::<Vec<_>>();
            assert_eq!(strings.concat(), text.replace('\n', ""));
            assert_eq!(strings.iter().filter(|s| s.is_empty()).count(), 2);
            assert_eq!(strings.iter().filter(|s| s.contains("🧑🏽‍💻")).count(), 2);
            assert!(strings.iter().any(|s| s.contains("e\u{301}")));
            if points == 900. {
                assert_eq!(strings.len(), 5);
            }
        }
        assert_eq!(display_lines("", 300.), vec![0..0]);
    }

    #[test]
    fn long_transcripts_rewrap_at_words_even_when_a_sentence_spans_a_buffer() {
        let text = "Ada İstanbul 🌗 Orbit ".repeat(430);
        let pairs = display_lines(&text, width("Ada İstanbul 🌗 Orbit") + 3.);
        let rows = pairs.iter().map(|r| &text[r.clone()]).collect::<Vec<_>>();
        assert_eq!(rows.concat(), text);
        for (i, row) in rows.iter().enumerate() {
            assert_eq!(row.trim_end(), "Ada İstanbul 🌗 Orbit", "row {i} of {}", rows.len());
        }
        assert_eq!(display_lines(&text, width(&text) + 10.), vec![0..text.len()]);
    }

    #[test]
    fn replacing_selection_never_truncates_or_overwrites_on_limit() {
        let mut e = Editor::new("Çöz\n问题".into());
        e.select_all();
        assert!(!e.insert(&"a".repeat(crate::consult::QUESTION + 1)));
        assert_eq!(e.field.selected_text(), Some("Çöz\n问题"));
        assert!(e.insert("one\r\ntwo\rthree"));
        assert_eq!(e.field.value, "one\ntwo\nthree");
    }
}
