//! The look every panel of the agent's own has over the chat's field
//! (0.29): its head (its name, which offers the agent's other panels,
//! what it holds, Refresh and Close), then lines that scroll: a
//! heading, a row with what it is and what it holds and its buttons, a
//! line of words, a meter, choices and a field to write in. What it shows
//! is its `Kind`'s; the sheet asks the chat's program for it, says that it
//! asks, and why an answer did not come, with Try Again.

use super::super::panel::{Do, Panel, Reply};
use super::super::text;
use crate::app::{
    card::{Paint, ring, tint},
    glyphs::Style,
    icons::Icon,
    look::{self, Kind as Look, State},
    renderer::{Align, Mark},
    sidebar::Rect,
    text_field::TextField,
    text_keys,
    theme::Theme,
};
use crate::chat::js::J;
use desktop::window::{Key, Mouse, MouseKind, View, modifiers};
use std::fmt::Write as _;
use std::time::{Duration, Instant};

/// How long a change asked of the agent waits before the panel says that
/// no answer came yet. What a panel shows is waited for without a clock
/// (0.30): it says that it asks, and Refresh asks again.
const UNANSWERED: Duration = Duration::from_secs(20);

/// Its title's line, and the room under its lines, in points.
const HEAD: f64 = 38.;
const PAD: f64 = 8.;
const SIDE: f64 = 14.;
/// A line's height by its kind, in points.
const HEADING: f64 = 28.;
const ROW: f64 = 34.;
const ROW_TWO: f64 = 50.;
const SAY: f64 = 19.;
const METER: f64 = 46.;
const CHOICES: f64 = 36.;
const FIELD: f64 = 42.;
/// A button's height and how far its words are from its edges.
const BUTTON: f64 = 24.;
const BUTTON_PAD: f64 = 9.;

const RETURN: u16 = 0x24;
const ENTER: u16 = 0x4c;
const UP: u16 = 0x7e;
const DOWN: u16 = 0x7d;
const ESCAPE: u16 = 0x35;

/// How a dot or a line of words is coloured: by what it says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Good,
    Working,
    Warn,
    Bad,
    Quiet,
    Plain,
}

impl Tone {
    fn ink(self, t: &Theme) -> [u8; 3] {
        let c = &t.chrome;
        match self {
            Tone::Good => c.status[3],
            Tone::Working => c.status[1],
            Tone::Warn => c.status[2],
            Tone::Bad => c.status[4],
            Tone::Quiet => c.tertiary,
            Tone::Plain => c.secondary,
        }
    }
}

/// A button: its words, and what it does, as its kind names it.
#[derive(Debug, Clone)]
pub struct Button {
    pub label: String,
    pub act: String,
}

pub fn button(label: impl Into<String>, act: impl Into<String>) -> Button {
    Button { label: label.into(), act: act.into() }
}

/// A row: what it is, on one or two lines, and what can be done with it.
#[derive(Debug, Clone, Default)]
pub struct Row {
    pub icon: Option<Icon>,
    /// A dot before it, coloured by its state; drawn where there is no icon.
    pub dot: Option<Tone>,
    /// A square before it in one of the theme's sixteen colours, as its
    /// part of a meter is drawn.
    pub swatch: Option<usize>,
    pub title: String,
    /// Its title is a file, a command or a rule, as typed.
    pub code: bool,
    /// Beside the title, quieter.
    pub note: String,
    /// A second line under it.
    pub under: String,
    /// At its right, before its buttons.
    pub value: String,
    pub buttons: Vec<Button>,
    /// What a press on it, or Return while it is chosen, does.
    pub press: Option<String>,
    /// It belongs to the row above: drawn further in.
    pub inner: bool,
}

pub enum Line {
    Heading(String),
    Row(Row),
    /// Words, wrapped, with buttons after them on their own line.
    Say(String, Tone, Vec<Button>),
    /// How full something is: each part's share of the whole and its ink
    /// (a colour of the theme's sixteen), words under it at the left and
    /// at the right.
    Meter(Vec<(f64, usize)>, String, String),
    /// One of a few, as pills: each its words, what it does, and whether
    /// it is the one chosen; a caption before them.
    Choices(String, Vec<(String, String, bool)>),
    /// A line to write in: what it says while empty, and its button.
    Field(String, String),
}

/// What a panel shows, and what it does with a press.
pub trait Kind {
    fn title(&self) -> String;
    /// What it asks the chat's program for, at once and on Refresh.
    fn look(&self) -> Option<J>;
    /// What it asks for beside that, and the answer: nothing waits for it, and
    /// where it does not come nothing is said (0.53).
    fn also(&self) -> Option<J> {
        None
    }
    fn also_took(&mut self, _answer: &J) {}
    /// The answer to `look`.
    fn took(&mut self, answer: &J);
    /// Whether it has been told what to show.
    fn told(&self) -> bool;
    fn lines(&self) -> Vec<Line>;
    /// A button, a row or the field's Return (as "field", with what was
    /// typed) was used.
    fn act(&mut self, act: &str, typed: &str) -> Vec<Do>;
    /// The answer to a request one of its acts asked, which holds what
    /// it shows as it is now: words that say what was done.
    fn done(&mut self, _request: &J, answer: &J) -> Option<String> {
        self.took(answer);
        None
    }
    fn state(&mut self, _state: &J) {}
    /// What the conversation holds now.
    fn follows(&mut self, _conv: &crate::app::talk::model::Conversation) {}
    /// One of its acts was refused.
    fn refused(&mut self, _request: &J) {}
    /// What it holds now, in a few words beside its name ("2 of 3
    /// connected"); none where it has nothing to count.
    fn said(&self) -> Option<String> {
        None
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Spot {
    /// Its name: the agent's other panels.
    Name,
    Close,
    Refresh,
    Row(usize),
    Act(String),
    Field,
}

pub struct Sheet {
    of: &'static str,
    kind: Box<dyn Kind>,
    /// The agent by its name, for what is said while it is asked.
    agent: String,
    asking: bool,
    /// Opened before the conversation was read: it says so, and asks once
    /// it is (0.30).
    reading: bool,
    failed: Option<String>,
    /// What the last change did, or why it did not.
    notice: Option<(String, Tone)>,
    /// The line chosen with the arrows, by its place among the lines.
    chosen: Option<usize>,
    top: f64,
    /// How high its lines were, and how high their room, last drawn.
    tall: f64,
    room: f64,
    hits: Vec<(Spot, Rect)>,
    pressed: Option<Spot>,
    /// How many pixels a point was, last drawn.
    scale: f64,
    field: TextField,
    /// The keys go to the field.
    writing: bool,
    /// Whether it is waiting for what one of its acts asked.
    busy: bool,
    /// Since when it asks for a change, while it does.
    changing: Option<Instant>,
}

impl Sheet {
    pub fn new(of: &'static str, agent: &str, kind: Box<dyn Kind>, reading: bool) -> Sheet {
        let asking = kind.look().is_some() && !reading;
        Sheet { of, kind, agent: agent.to_owned(), asking, reading, failed: None, notice: None, chosen: None, top: 0., tall: 0., room: 0., hits: vec![], pressed: None, scale: 1., field: TextField::default(), writing: false, busy: false, changing: None }
    }

    /// The lines as they are now: what it says while it asks, or why it
    /// has nothing, first.
    fn all(&self) -> Vec<Line> {
        let mut lines = vec![];
        if let Some((words, tone)) = &self.notice {
            lines.push(Line::Say(words.clone(), *tone, vec![]));
        }
        if self.reading {
            lines.push(Line::Say("Reading the conversation…".into(), Tone::Quiet, vec![]));
            return lines;
        }
        if let Some(why) = &self.failed {
            lines.push(Line::Say(why.clone(), Tone::Bad, vec![button("Try Again", "\u{1}again")]));
        } else if (self.asking && !self.kind.told()) || (self.busy && self.notice.is_none()) {
            lines.push(Line::Say(format!("Asking {}…", self.agent), Tone::Quiet, vec![]));
        }
        if self.kind.told() || self.kind.look().is_none() {
            lines.extend(self.kind.lines());
        }
        lines
    }

    fn line_height(line: &Line, width: f64) -> f64 {
        match line {
            Line::Heading(_) => HEADING,
            Line::Row(row) if row.under.is_empty() => ROW,
            Line::Row(_) => ROW_TWO,
            Line::Say(words, _, buttons) => {
                let lines = if words.is_empty() { 0. } else { text::wrap_words(words, Style::Message, (width - 2. * SIDE).max(40.)).len().max(1) as f64 };
                lines * SAY + 12. + if buttons.is_empty() { 0. } else { BUTTON + 8. }
            }
            Line::Meter(..) => METER,
            Line::Choices(caption, choices) => {
                let rows = Self::choice_places(caption, choices, width - 2. * SIDE).last().map_or(0, |(_, row)| *row);
                CHOICES + rows as f64 * (BUTTON + 6.)
            }
            Line::Field(..) => FIELD,
        }
    }

    /// Where each choice goes, in points from the line's start, and on
    /// which row: a choice that does not fit goes on the next, under the
    /// first.
    fn choice_places(caption: &str, choices: &[(String, String, bool)], width: f64) -> Vec<(f64, usize)> {
        let start = if caption.is_empty() { 0. } else { text::wide(Style::Note, caption) + 10. };
        let (mut x, mut row) = (start, 0);
        let mut places = Vec::with_capacity(choices.len());
        for (label, ..) in choices {
            let w = Self::button_width(label);
            if x > start && x + w > width {
                (x, row) = (start, row + 1);
            }
            places.push((x, row));
            x += w + 6.;
        }
        places
    }

    fn again(&mut self) -> Reply {
        self.failed = None;
        match self.kind.look() {
            Some(look) => {
                self.asking = true;
                let mut reply = Reply::taken().and(Do::Ask(look));
                reply.does.extend(self.kind.also().map(Do::Ask));
                reply
            }
            None => Reply::taken(),
        }
    }

    /// Does what an act asks: one of the sheet's own, or its kind's.
    fn act(&mut self, act: &str) -> Reply {
        if act == "\u{1}again" {
            return self.again();
        }
        // One change at a time: a press while one is asked is no other.
        if self.busy {
            return Reply::taken();
        }
        let typed = self.field.value.trim().to_owned();
        let does = self.kind.act(act, &typed);
        // A look asked is waited for as a look, a change as a change.
        for asked in does.iter().filter_map(|d| if let Do::Ask(asked) = d { Some(asked) } else { None }) {
            if asked.str("do") == Some("look") {
                self.asking = true;
            } else {
                self.busy = true;
                self.notice = None;
                self.changing = Some(Instant::now());
            }
        }
        let mut reply = Reply::taken();
        reply.does = does;
        reply
    }

    /// The lines that can be chosen with the arrows: rows that do
    /// something when pressed.
    fn choosable(lines: &[Line]) -> Vec<usize> {
        lines.iter().enumerate().filter(|(_, l)| matches!(l, Line::Row(row) if row.press.is_some())).map(|(n, _)| n).collect()
    }

    fn has_field(lines: &[Line]) -> bool {
        lines.iter().any(|l| matches!(l, Line::Field(..)))
    }

    fn keep_chosen_in_sight(&mut self, lines: &[Line], width: f64) {
        let Some(chosen) = self.chosen else { return };
        let mut y = 0.;
        for (n, line) in lines.iter().enumerate() {
            let h = Self::line_height(line, width);
            if n == chosen {
                if y < self.top {
                    self.top = y;
                } else if y + h > self.top + self.room {
                    self.top = y + h - self.room;
                }
                return;
            }
            y += h;
        }
    }

    fn paint_button(p: &mut Paint<'_, '_>, t: &Theme, b: Rect, label: &str, lit: bool) {
        let c = &t.chrome;
        p.fill(b, 7., tint(c.label, if lit { 0x1c } else { 0x0f }));
        p.text(b, label, Style::Quiet, Align::Center, c.label);
    }

    fn button_width(label: &str) -> f64 {
        text::wide(Style::Quiet, label) + 2. * BUTTON_PAD
    }

    /// The caret goes where the pointer is in the field, and a drag chooses
    /// what it went over.
    fn point_in_field(&mut self, m: &Mouse) {
        let Some(field) = self.hits.iter().find(|(spot, _)| *spot == Spot::Field).map(|(_, r)| *r) else { return };
        self.field.pointer_in(Style::Quiet, m, inside(field, self.scale), self.scale);
    }
}

/// Where the words of the field stand in it.
fn inside(field: Rect, scale: f64) -> Rect {
    let side = (9. * scale).round() as i32;
    Rect { x: field.x + side, width: field.width - 2 * side, ..field }
}

impl Panel for Sheet {
    fn height(&self, width: f64, room: f64) -> f64 {
        let lines = self.all();
        let tall: f64 = lines.iter().map(|l| Self::line_height(l, width)).sum();
        (HEAD + tall + PAD).min(room.max(HEAD + 60.))
    }

    fn paint(&mut self, p: &mut Paint<'_, '_>, t: &Theme, r: Rect, pointer: Option<(f64, f64)>) {
        let scale = p.scale;
        self.scale = scale;
        let px = |v: f64| (v * scale).round() as i32;
        let c = &t.chrome;
        let width = f64::from(r.width) / scale;
        crate::app::card::small(r, 12., scale, t, p.marks);
        self.hits.clear();
        let over = |b: Rect| pointer.is_some_and(|(x, y)| b.contains(x, y));
        // The title's line: its name, which offers the agent's other
        // panels, what it holds, Refresh and Close.
        let head = Rect { x: r.x, y: r.y, width: r.width, height: px(HEAD) };
        let control = px(26.);
        let close = Rect { x: r.x + r.width - px(8.) - control, y: head.y + (head.height - control) / 2, width: control, height: control };
        look::cross(p, close, over(close), t);
        self.hits.push((Spot::Close, close));
        let mut right = close.x - px(2.);
        if self.kind.look().is_some() {
            let w = look::button_wide("Refresh", false, scale) - px(8.);
            let refresh = Rect { x: right - w, width: w, ..close };
            look::button(p, refresh, "Refresh", None, Look::Quiet, State::hover(over(refresh)).off(self.asking), t);
            self.hits.push((Spot::Refresh, refresh));
            right = refresh.x - px(4.);
        }
        let title = self.kind.title();
        let tw = px(text::wide(Style::Section, &title)).min(right - r.x - px(2. * SIDE + 18.)).max(0);
        let name = Rect { x: r.x + px(SIDE - 6.), y: close.y, width: px(6.) + tw + px(4. + 12. + 6.), height: close.height };
        // Lit under the pointer, and while the menu of the panels is open.
        if look::lit(name, over(name)) {
            p.fill(name, 7., t.over());
        }
        p.text(Rect { x: r.x + px(SIDE), width: tw + 2, ..head }, &title, Style::Section, Align::Start, c.label);
        p.sized(Rect { x: r.x + px(SIDE) + tw + px(4.), width: px(12.), ..head }, Icon::Down, 10., c.tertiary);
        self.hits.push((Spot::Name, name));
        // What it holds, or what it is where it counts nothing.
        let said = self.kind.said().unwrap_or_else(|| super::line::about(self.of).to_owned());
        let sx = name.x + name.width + px(6.);
        let sw = px(text::wide(Style::Note, &said));
        if !said.is_empty() && sx + sw <= right - px(6.) {
            p.text(Rect { x: sx, width: sw + 2, ..head }, &said, Style::Note, Align::Start, c.tertiary);
        }
        p.fill(Rect { x: r.x + px(1.), y: head.y + head.height, width: r.width - px(2.), height: px(1.).max(1) }, 0., tint(c.label, 0x14));
        // The lines, scrolled within the room under it.
        let body = Rect { x: r.x, y: head.y + head.height + px(1.), width: r.width, height: (r.y + r.height - head.y - head.height - px(1.) - px(PAD / 2.)).max(0) };
        let lines = self.all();
        let tall: f64 = lines.iter().map(|l| Self::line_height(l, width)).sum();
        self.tall = tall;
        self.room = f64::from(body.height) / scale;
        self.top = crate::between(self.top, 0., (tall - self.room).max(0.));
        if !Self::has_field(&lines) {
            self.writing = false;
        }
        p.marks.push(Mark::Clip(Some(body)));
        let mut y = body.y - px(self.top);
        let inner_x = r.x + px(SIDE);
        let inner_w = r.width - px(2. * SIDE);
        for (n, line) in lines.iter().enumerate() {
            let h = px(Self::line_height(line, width));
            let place = Rect { x: r.x, y, width: r.width, height: h };
            y += h;
            if place.y + place.height < body.y || place.y > body.y + body.height {
                continue;
            }
            let seen = |b: Rect| b.y + b.height > body.y && b.y < body.y + body.height;
            match line {
                Line::Heading(words) => {
                    let at = Rect { x: inner_x, y: place.y + px(8.), width: inner_w, height: place.height - px(8.) };
                    p.text(at, words, Style::Caption, Align::Start, c.tertiary);
                }
                Line::Row(row) => {
                    let lit = row.press.is_some() && over(place) && seen(place);
                    let band = Rect { x: r.x + px(6.), y: place.y + px(1.), width: r.width - px(12.), height: place.height - px(2.) };
                    if self.chosen == Some(n) {
                        p.fill(band, 7., c.focus_on_card());
                    } else if lit {
                        p.fill(band, 7., tint(c.label, 0x0c));
                    }
                    let mut x = inner_x + if row.inner { px(22.) } else { 0 };
                    let first = Rect { x, y: place.y, width: inner_w, height: if row.under.is_empty() { place.height } else { px(30.) } };
                    if let Some(icon) = row.icon {
                        let ink = row.dot.map_or(c.secondary, |tone| tone.ink(t));
                        p.sized(Rect { x, width: px(16.), ..first }, icon, 14., ink);
                        x += px(24.);
                    } else if let Some(ink) = row.swatch {
                        let d = px(9.);
                        let color = t.palette.get(ink).copied().unwrap_or(c.secondary);
                        p.fill(Rect { x: x + px(3.), y: first.y + (first.height - d) / 2, width: d, height: d }, 2.5, tint(color, 0xff));
                        x += px(20.);
                    } else if let Some(tone) = row.dot {
                        let d = px(7.);
                        p.fill(Rect { x: x + px(4.), y: first.y + (first.height - d) / 2, width: d, height: d }, 3.5, tint(tone.ink(t), 0xff));
                        x += px(20.);
                    }
                    // At the right: its buttons, then what it holds.
                    let mut end = r.x + r.width - px(SIDE);
                    for b in row.buttons.iter().rev() {
                        let bw = px(Self::button_width(&b.label));
                        let at = Rect { x: end - bw, y: first.y + (first.height - px(BUTTON)) / 2, width: bw, height: px(BUTTON) };
                        Self::paint_button(p, t, at, &b.label, over(at));
                        if seen(at) {
                            self.hits.push((Spot::Act(b.act.clone()), at));
                        }
                        end = at.x - px(6.);
                    }
                    if !row.value.is_empty() {
                        let vw = px(text::wide(Style::Note, &row.value));
                        let vx = (end - px(4.) - vw).max(x + px(60.));
                        p.text(Rect { x: vx, width: vw + 2, ..first }, &row.value, Style::Note, Align::Start, c.secondary);
                        end = vx - px(10.);
                    }
                    let style = if row.code { Style::Code } else { Style::Quiet };
                    let room = (end - x).max(px(20.));
                    let tw = px(text::wide(style, &row.title)).min(room);
                    p.text(Rect { x, width: tw + 1, ..first }, &row.title, style, Align::Start, c.label);
                    if !row.note.is_empty() && x + tw + px(30.) < end {
                        let nx = x + tw + px(8.);
                        p.text(Rect { x: nx, width: end - nx, ..first }, &row.note, Style::Note, Align::Start, c.tertiary);
                    }
                    if !row.under.is_empty() {
                        let second = Rect { x, y: first.y + px(24.), width: (r.x + r.width - px(SIDE) - x).max(0), height: px(20.) };
                        p.text(second, &row.under, Style::Note, Align::Start, c.secondary);
                    }
                    if row.press.is_some() && seen(place) {
                        self.hits.push((Spot::Row(n), band));
                    }
                }
                Line::Say(words, tone, buttons) => {
                    let wrapped = if words.is_empty() { vec![] } else { text::wrap_words(words, Style::Message, (width - 2. * SIDE).max(40.)) };
                    let mut ly = place.y + px(6.);
                    for one in &wrapped {
                        p.text(Rect { x: inner_x, y: ly, width: inner_w, height: px(SAY) }, one, Style::Message, Align::Start, tone.ink(t));
                        ly += px(SAY);
                    }
                    let mut bx = inner_x;
                    for b in buttons {
                        let bw = px(Self::button_width(&b.label));
                        let at = Rect { x: bx, y: ly + px(4.), width: bw, height: px(BUTTON) };
                        Self::paint_button(p, t, at, &b.label, over(at));
                        if seen(at) {
                            self.hits.push((Spot::Act(b.act.clone()), at));
                        }
                        bx += bw + px(8.);
                    }
                }
                Line::Meter(parts, left, right_words) => {
                    let bar = Rect { x: inner_x, y: place.y + px(8.), width: inner_w, height: px(10.) };
                    p.fill(bar, 5., tint(c.label, 0x12));
                    let mut x = bar.x;
                    for (share, ink) in parts {
                        let w = (f64::from(bar.width) * share.clamp(0., 1.)).round() as i32;
                        let w = w.min(bar.x + bar.width - x);
                        if w > 0 {
                            let color = t.palette.get(*ink).copied().unwrap_or(c.secondary);
                            p.fill(Rect { x, width: w, ..bar }, 2., tint(color, 0xff));
                        }
                        x += w;
                    }
                    let words = Rect { x: inner_x, y: bar.y + bar.height + px(4.), width: inner_w, height: px(22.) };
                    p.text(words, left, Style::Note, Align::Start, c.secondary);
                    p.text(words, right_words, Style::Note, Align::End, c.tertiary);
                }
                Line::Choices(caption, choices) => {
                    let row = Rect { y: place.y + (px(CHOICES) - px(BUTTON)) / 2, height: px(BUTTON), ..place };
                    if !caption.is_empty() {
                        let cw = px(text::wide(Style::Note, caption));
                        p.text(Rect { x: inner_x, width: cw + 2, ..row }, caption, Style::Note, Align::Start, c.secondary);
                    }
                    let places = Self::choice_places(caption, choices, f64::from(inner_w) / scale);
                    for ((label, act, chosen), (from, line)) in choices.iter().zip(places) {
                        let bw = px(Self::button_width(label));
                        let at = Rect { x: inner_x + px(from), y: row.y + line as i32 * px(BUTTON + 6.), width: bw, ..row };
                        if *chosen {
                            p.fill(at, 7., tint(t.accent(), 0x40));
                            p.text(at, label, Style::Quiet, Align::Center, c.label);
                        } else {
                            Self::paint_button(p, t, at, label, over(at));
                        }
                        if seen(at) {
                            self.hits.push((Spot::Act(act.clone()), at));
                        }
                    }
                }
                Line::Field(hint, label) => {
                    let bw = px(Self::button_width(label));
                    let go = Rect { x: r.x + r.width - px(SIDE) - bw, y: place.y + (place.height - px(28.)) / 2, width: bw, height: px(28.) };
                    let field = Rect { x: inner_x, y: go.y, width: go.x - px(8.) - inner_x, height: px(28.) };
                    if self.writing {
                        ring(p, field, 7., t);
                    } else {
                        p.fill(field, 7., tint(c.label, if over(field) { 0x12 } else { 0x0a }));
                    }
                    let inside = inside(field, scale);
                    self.field.paint_in(Style::Quiet, p, t, inside, self.writing, hint);
                    Self::paint_button(p, t, go, label, over(go));
                    if seen(field) {
                        self.hits.push((Spot::Field, field));
                        self.hits.push((Spot::Act("field".into()), go));
                    }
                }
            }
        }
        p.marks.push(Mark::Clip(None));
    }

    fn tip(&self, x: f64, y: f64) -> Option<String> {
        match self.hits.iter().find(|(_, r)| r.contains(x, y)).map(|(spot, _)| spot)? {
            Spot::Name => Some("The agent's other panels".to_owned()),
            Spot::Refresh => Some("Ask the agent again".to_owned()),
            Spot::Close => Some(look::CLOSE_TIP.to_owned()),
            _ => None,
        }
    }

    fn mouse(&mut self, m: &Mouse, _r: Rect) -> Reply {
        let spot = self.hits.iter().find(|(_, b)| b.contains(m.x, m.y)).map(|(s, _)| s.clone());
        match m.kind {
            MouseKind::Down if m.button == 0 => {
                self.pressed = spot.clone();
                match spot {
                    Some(Spot::Row(n)) => self.chosen = Some(n),
                    Some(Spot::Field) => {
                        self.writing = true;
                        self.point_in_field(m);
                    }
                    Some(Spot::Act(ref a)) if a == "field" => {}
                    _ => self.writing = false,
                }
                Reply::taken()
            }
            MouseKind::Dragged if self.pressed == Some(Spot::Field) => {
                self.point_in_field(m);
                Reply::taken()
            }
            MouseKind::Up if m.button == 0 => {
                self.point_in_field(m);
                let pressed = self.pressed.take();
                // The second press of a double click does nothing more: what
                // stands under it may have moved since the first.
                if m.clicks > 1 && matches!(pressed, Some(Spot::Row(_) | Spot::Act(_))) {
                    return Reply::taken();
                }
                match spot.filter(|s| Some(s) == pressed.as_ref()) {
                    Some(Spot::Name) => {
                        let under = self.hits.iter().find(|(s, _)| *s == Spot::Name).map(|(_, r)| *r).unwrap_or_default();
                        Reply::taken().and(Do::Then(Box::new(move |talk| talk.offer_panels(under))))
                    }
                    Some(Spot::Close) => Reply::taken().and(Do::Close),
                    Some(Spot::Refresh) => self.again(),
                    Some(Spot::Row(n)) => {
                        let lines = self.all();
                        match lines.get(n) {
                            Some(Line::Row(Row { press: Some(act), .. })) => {
                                let act = act.clone();
                                self.act(&act)
                            }
                            _ => Reply::taken(),
                        }
                    }
                    Some(Spot::Act(act)) => self.act(&act),
                    Some(Spot::Field) | None => Reply::taken(),
                }
            }
            _ => Reply::taken(),
        }
    }

    fn has_return(&self) -> bool {
        self.writing || self.chosen.is_some()
    }

    fn key(&mut self, view: View, key: &Key) -> Reply {
        if self.writing {
            match key.code {
                _ if key.composing => {
                    self.field.edit_key(view, key);
                }
                RETURN | ENTER => return self.act("field"),
                // Tab leaves it too.
                ESCAPE | 0x30 => self.writing = false,
                UP => self.field.set_cursor(0, key.modifiers & modifiers::SHIFT != 0),
                DOWN => self.field.set_cursor(self.field.value.len(), key.modifiers & modifiers::SHIFT != 0),
                _ => {
                    self.field.edit_key(view, key);
                }
            }
            return Reply::taken();
        }
        // What is written in the chat's field from here on has Return: a row
        // chosen before is let go.
        if text_keys::types(key) {
            self.chosen = None;
        }
        let held = key.modifiers & (modifiers::COMMAND | modifiers::CONTROL | modifiers::OPTION | modifiers::SHIFT);
        if key.composing || held != 0 {
            return Reply::passed();
        }
        let lines = self.all();
        let rows = Self::choosable(&lines);
        let width = 600.;
        match key.code {
            UP | DOWN if !rows.is_empty() => {
                let at = self.chosen.and_then(|c| rows.iter().position(|&r| r == c));
                let next = match (at, key.code == UP) {
                    (None, true) => rows.len() - 1,
                    (None, false) => 0,
                    (Some(at), true) => at.saturating_sub(1),
                    (Some(at), false) => (at + 1).min(rows.len() - 1),
                };
                self.chosen = rows.get(next).copied();
                self.keep_chosen_in_sight(&lines, width);
                Reply::taken()
            }
            RETURN | ENTER => match self.chosen.and_then(|n| lines.get(n)) {
                Some(Line::Row(Row { press: Some(act), .. })) => {
                    let act = act.clone();
                    self.act(&act)
                }
                _ if Self::has_field(&lines) => {
                    self.writing = true;
                    Reply::taken()
                }
                _ => Reply::passed(),
            },
            // Tab goes to the field, where there is one.
            0x30 if Self::has_field(&lines) => {
                self.writing = true;
                Reply::taken()
            }
            _ => Reply::passed(),
        }
    }

    fn text(&mut self, text: &str) -> Reply {
        if !self.writing {
            self.chosen = None;
            return Reply::passed();
        }
        // One line: what is pasted with its breaks is put on it.
        let line: String = text.chars().map(|c| if c == '\n' || c == '\r' { ' ' } else { c }).collect();
        self.field.insert(&line, text.len() > 1);
        Reply::taken()
    }

    fn field(&mut self) -> Option<&mut TextField> {
        self.writing.then_some(&mut self.field)
    }

    fn leave(&mut self) {
        self.writing = false;
    }

    fn scroll(&mut self, dy: f64) -> bool {
        let before = self.top;
        self.top = crate::between(self.top + dy, 0., (self.tall - self.room).max(0.));
        self.top != before
    }

    fn heard(&mut self, request: &J, answer: &J) -> bool {
        let error = answer.str("error").map(str::to_owned);
        // An answer ends the wait for what it answers, and nothing else.
        if request.str("do") == Some("look") {
            self.asking = false;
            match error {
                Some(why) => self.failed = Some(why),
                None => {
                    self.failed = None;
                    self.kind.took(answer);
                    let lines = self.all();
                    let rows = Self::choosable(&lines);
                    if self.chosen.is_some_and(|c| !rows.contains(&c)) {
                        self.chosen = None;
                    }
                }
            }
            return true;
        }
        if self.kind.also().is_some_and(|also| also.str("do") == request.str("do")) {
            if error.is_none() {
                self.kind.also_took(answer);
            }
            return true;
        }
        self.busy = false;
        self.changing = None;
        match error {
            Some(why) => {
                self.kind.refused(request);
                self.notice = Some((why, Tone::Bad));
            }
            None => {
                if let Some(said) = self.kind.done(request, answer) {
                    self.notice = Some((said, Tone::Good));
                    self.field = TextField::default();
                    self.writing = false;
                }
            }
        }
        true
    }

    fn state(&mut self, state: &J) {
        self.kind.state(state);
    }

    fn follows(&mut self, conv: &crate::app::talk::model::Conversation) {
        self.kind.follows(conv);
    }

    fn tick(&mut self) -> (bool, Option<Instant>) {
        let now = Instant::now();
        let late = |since: Option<Instant>, waits: bool| waits && since.is_some_and(|since| now >= since + UNANSWERED);
        let mut changed = false;
        // A change with no answer may still be made: a second is not sent
        // for it, and the person is told.
        if late(self.changing, self.busy) {
            (self.busy, self.changing) = (false, None);
            self.notice = Some(("No answer came yet: it may still be made.".into(), Tone::Warn));
            changed = true;
        }
        let next = self.changing.filter(|_| self.busy).map(|since| since + UNANSWERED);
        (changed, next)
    }

    fn describe(&self, _r: Rect, out: &mut String) {
        let phase = if self.reading {
            "reading"
        } else if self.failed.is_some() {
            "failed"
        } else if self.asking {
            "asking"
        } else {
            "ready"
        };
        let _ = writeln!(out, "parity-panel-{} {phase} lines {} writing {}", self.of, self.all().len(), self.writing);
        if let Some((words, _)) = &self.notice {
            let _ = writeln!(out, "parity-notice {words}");
        }
        for (n, line) in self.all().iter().enumerate() {
            let (words, buttons) = match line {
                Line::Heading(words) | Line::Meter(_, words, _) | Line::Choices(words, _) | Line::Field(words, _) => (words.clone(), &[][..]),
                Line::Say(words, _, buttons) => (words.clone(), &buttons[..]),
                Line::Row(row) => ([&row.title, &row.note, &row.under, &row.value].into_iter().filter(|words| !words.is_empty()).cloned().collect::<Vec<_>>().join(" | "), &row.buttons[..]),
            };
            let buttons: String = buttons.iter().map(|b| format!(" [{}]", b.label)).collect();
            let _ = writeln!(out, "parity-line {n} {}{buttons}", words.replace('\n', " "));
        }
        for (spot, b) in &self.hits {
            let name = match spot {
                Spot::Name => "parity-name".to_owned(),
                Spot::Close => "parity-close".to_owned(),
                Spot::Refresh => "parity-refresh".to_owned(),
                Spot::Row(n) => format!("parity-row-{n}"),
                Spot::Act(act) => format!("parity-act-{}", act.replace(char::is_whitespace, "_").trim_start_matches('\u{1}')),
                Spot::Field => "parity-field".to_owned(),
            };
            let said = match spot {
                Spot::Field => format!(" text {}", self.field.value),
                Spot::Name => format!(" {}", self.kind.title()),
                _ => String::new(),
            };
            let _ = writeln!(out, "{name} {} {} {} {}{said}", b.x, b.y, b.width, b.height);
        }
    }
}
