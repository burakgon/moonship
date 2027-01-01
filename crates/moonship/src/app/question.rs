//! A question before something happens that cannot be taken back: what it
//! is, what goes with it, and two answers; or what was done, and one. Every
//! question of the window looks and answers alike.
use super::{
    card::{Paint, tint},
    computers::map::glimpse::Glimpse,
    glyphs::Style,
    renderer::{Align, Mark},
    sidebar::Rect,
    theme::Theme,
};
use desktop::window::{self, Event, KeyKind, MouseKind, Pointer, modifiers};
use std::ops::Range;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Plain,
    /// Something goes on there still.
    Busy,
    /// It cannot be had back.
    Lost,
    /// It could not be done.
    Failed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Cancel,
    Accept,
    Check,
    /// A third answer, at the other end: what loses what the first keeps.
    Other,
    /// The × of one that stands at the edge: it is put away with no answer.
    Away,
}

/// Where a question stands that came unasked: by the window's right edge or
/// by the left one of what a person works in, under the tabs. In pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Aside {
    pub x: i32,
    pub y: i32,
    /// Whether `x` is its right edge.
    pub right: bool,
}

/// What its parts are called where tests read them.
#[derive(Clone, Copy)]
pub struct Words {
    pub card: &'static str,
    pub cancel: &'static str,
    pub accept: &'static str,
}

pub struct Question {
    words: Words,
    pub title: String,
    pub lines: Vec<(Tone, String)>,
    /// What it is about, drawn, under the lines: a phone and its computers.
    picture: Option<Glimpse>,
    /// It has no window for itself: it dims nothing, and has a × to put it
    /// away.
    aside: Option<Aside>,
    /// Files or commands as they are typed, in a quiet block under the
    /// lines; and what is said under it.
    pub block: Vec<String>,
    pub after: Vec<(Tone, String)>,
    /// A box to tick, and whether it is.
    pub check: Option<(String, bool)>,
    accept: String,
    /// What the other answer says; none where there is only one.
    cancel: Option<String>,
    /// A third, and what tests call it.
    other: Option<(String, &'static str)>,
    /// What to do is not known yet, or is being done.
    pub waits: bool,
    /// The answer Return gives: none for a question that came unasked.
    focus: Option<Part>,
    hover: Option<Part>,
    held: Option<Part>,
    /// How far its block is scrolled, in points: a block of more lines than
    /// it shows at once scrolls, as nothing of it is left out.
    scrolled: f64,
}

/// The most lines a block shows at once.
const BLOCK_ROWS: usize = 12;

/// A line of a block as it stands in `room` pixels: a file or a folder there,
/// after what it is, is cut at its front, so that it keeps its name. A
/// command stays as it is, and is cut at its end as it is drawn.
fn named(line: &str, room: i32, scale: f64) -> String {
    let (what, place) = line.split_at(line.rfind("  ").map_or(0, |gap| gap + 2));
    if !place.starts_with(['/', '~']) {
        return line.to_owned();
    }
    let room = room - (Style::Code.wide(what) * scale).ceil() as i32;
    format!("{what}{}", super::look::fit_path(place, Style::Code, room, scale))
}

/// A line laid out: its tone, its text, its place, and whether it goes on
/// with what the line before it says.
type Line = (Tone, String, Rect, bool);

struct Layout {
    card: Rect,
    /// The question in as many lines as it takes, so that a long name in it
    /// is read to its end.
    title: Vec<(String, Rect)>,
    lines: Vec<Line>,
    picture: Option<Rect>,
    block: Option<Rect>,
    code: Vec<(String, Rect)>,
    after: Vec<Line>,
    check: Option<Rect>,
    away: Option<Rect>,
    cancel: Option<Rect>,
    other: Option<Rect>,
    accept: Rect,
}

/// The most lines the question itself has.
const TITLE_ROWS: usize = 3;

/// What its lines are measured and drawn in.
const SAID: Style = Style::Quiet;

/// Words of `style` in lines, each with every word that fits in `room`
/// points: a path is never cut. A word wider than the room has a line of
/// its own.
pub fn filled(text: &str, style: Style, room: f64) -> Vec<Range<usize>> {
    let (mut rows, mut start, mut end, mut at) = (Vec::new(), 0, 0, 0);
    for word in text.split(' ') {
        let after = at + word.len();
        if end > start && style.wide(&text[start..after]) > room {
            rows.push(start..end);
            start = at;
        }
        (end, at) = (after, after + 1);
    }
    rows.push(start..end);
    rows
}

/// A paragraph in lines no wider than `room` points, as even as that many
/// lines can be, so that none ends in a word alone.
pub fn even(text: &str, style: Style, room: f64) -> Vec<Range<usize>> {
    let rows = filled(text, style, room);
    if rows.len() < 2 {
        return rows;
    }
    // Never much narrower than the card: a paragraph is not a column.
    let (mut less, mut enough) = (room * 0.8, room);
    while enough - less > 2. {
        let middle = (less + enough) / 2.;
        if filled(text, style, middle).len() == rows.len() { enough = middle } else { less = middle }
    }
    filled(text, style, enough)
}

impl Question {
    pub fn new(words: Words, title: String, lines: Vec<(Tone, String)>, accept: &str) -> Self {
        let mut this = Self {
            words,
            title,
            lines,
            picture: None,
            aside: None,
            block: Vec::new(),
            after: Vec::new(),
            check: None,
            accept: accept.into(),
            cancel: Some("Cancel".into()),
            other: None,
            waits: false,
            focus: None,
            hover: None,
            held: None,
            scrolled: 0.,
        };
        this.settle();
        this
    }

    /// How far its block can scroll, in points.
    fn block_most(&self) -> f64 {
        18. * self.block.len().saturating_sub(BLOCK_ROWS) as f64
    }

    /// What was done, and one answer to put it away.
    pub fn told(words: Words, title: String, lines: Vec<(Tone, String)>, accept: &str) -> Self {
        let mut this = Self::new(words, title, lines, accept);
        this.cancel = None;
        this.settle();
        this
    }

    /// The other answer, in the question's own words.
    pub fn declining(mut self, cancel: &str) -> Self {
        self.cancel = Some(cancel.into());
        self
    }

    /// A third answer at the card's other end, as Don't Save.
    pub fn with_other(mut self, label: &str, name: &'static str) -> Self {
        self.other = Some((label.into(), name));
        self
    }

    /// With what it is about, drawn.
    pub fn drawn(mut self, picture: Glimpse) -> Self {
        self.picture = Some(picture);
        self
    }

    /// At the window's edge, over what goes on there.
    pub fn stand(&mut self, aside: Aside) {
        self.aside = Some(aside);
    }

    /// Whether another says the same: what it asks, its lines and what is
    /// drawn of it.
    pub fn says_as(&self, other: &Self) -> bool {
        (&self.title, &self.lines, &self.picture) == (&other.title, &other.lines, &other.picture)
    }

    /// Return must not lose anything by itself.
    pub fn settle(&mut self) {
        self.focus = Some(if self.danger() && self.cancel.is_some() { Part::Cancel } else { Part::Accept });
    }

    /// An answer that is only typed by habit is no.
    pub fn hesitate(&mut self) {
        self.focus = Some(Part::Cancel);
    }

    /// A question that comes by itself takes no answer typed by habit:
    /// Return gives none until Tab leads to one.
    pub fn unasked(&mut self) {
        self.focus = None;
    }

    /// Whether Return gives an answer now, the one that has the ring.
    pub fn leads(&self) -> bool {
        self.focus.is_some()
    }

    fn danger(&self) -> bool {
        self.lines.iter().any(|(tone, _)| *tone == Tone::Lost)
    }

    fn lay_out(&self, size: (usize, usize), scale: f64) -> Layout {
        let px = |n: f64| (n * scale).round() as i32;
        // Wider for a command that would not fit, as far as is readable.
        let code = self.block.iter().map(|line| Style::Code.wide(line)).fold(0., f64::max);
        let drawn = self.picture.as_ref().map_or(0., Glimpse::wide);
        let width = px((code + 60.).max(drawn + 2. * 18.).clamp(420., 480.)).min(size.0 as i32 - 2 * px(12.)).max(0);
        let wide = width - 2 * px(18.);
        // Its × stands beside its first line.
        let titles = wide - if self.aside.is_some() { px(24.) } else { 0 };
        let mut titled = even(&self.title, Style::Headline, f64::from(titles) / scale);
        if titled.len() > TITLE_ROWS {
            // The last of them holds the rest, cut at its end.
            titled.truncate(TITLE_ROWS);
            titled[TITLE_ROWS - 1].end = self.title.len();
        }
        let mut high = px(18. + 22. * titled.len() as f64 + 6.);
        let said = |lines: &[(Tone, String)], high: &mut i32| {
            let mut laid = Vec::new();
            for (tone, text) in lines {
                for (i, row) in even(text, SAID, f64::from(wide) / scale).into_iter().enumerate() {
                    laid.push((*tone, text[row].trim_end().to_owned(), *high, i > 0));
                    *high += px(18.);
                }
                *high += px(5.);
            }
            laid
        };
        let lines = said(&self.lines, &mut high);
        let most = size.1 as i32 - self.aside.map_or(px(8.), |aside| aside.y) - px(8.);
        // The picture is the first thing a low window goes without: the
        // question says all that it shows. At the edge it leaves nearly half
        // of the window to what a person does there.
        let room = if self.aside.is_some() { size.1 as i32 * 11 / 20 } else { most };
        let picture = self.picture.as_ref().map(|picture| px(picture.high())).filter(|tall| high + tall + px(14. + 53.) <= room).map(|tall| {
            let at = high + px(5.);
            high = at + tall + px(9.);
            (at, tall)
        });
        let shown = self.block.len().min(BLOCK_ROWS);
        let block = (!self.block.is_empty()).then(|| {
            let at = high + px(3.);
            high = at + px(16. + 18. * shown as f64) + px(10.);
            at
        });
        let after = said(&self.after, &mut high);
        let check = self.check.is_some().then_some(high + px(2.));
        if check.is_some() {
            high += px(26.);
        }
        high += px(11.);
        let buttons = high;
        high += px(28. + 14.);
        // A very low window gives up lines, never the answers.
        let cut = (high - most).max(0);
        let card = match self.aside {
            Some(Aside { x, y, right }) => Rect { x: if right { x - width } else { x }, y, width, height: high.min(most).max(0) },
            // In the middle of the window, a little over it, as dialogs stand.
            None => Rect { x: (size.0 as i32 - width) / 2, width, ..super::look::dialog_at(size, high.min(most), scale) },
        };
        let (x, y) = (card.x + px(18.), card.y);
        let buttons = y + buttons - cut;
        let label = |text: &str| super::look::button_wide(text, false, scale).max(px(72.));
        let half = if self.other.is_some() { (wide - 2 * px(8.)) / 3 } else { (wide - px(8.)) / 2 };
        // Of two, a long answer may take what a short one leaves.
        let beside = |text: &str| if self.other.is_some() { half } else { half.max(wide - px(8.) - label(text)) };
        let accept = label(&self.accept).min(self.cancel.as_deref().map_or(wide, beside));
        let accept = Rect { x: card.x + width - px(18.) - accept, y: buttons, width: accept, height: px(28.) };
        let cancel = self.cancel.as_deref().map(|text| {
            let width = label(text).min(beside(&self.accept));
            Rect { x: accept.x - px(8.) - width, width, ..accept }
        });
        let other = self.other.as_ref().map(|(text, _)| Rect { x, width: label(text).min(cancel.map_or(half, |r| r.x - px(8.) - x)), ..accept });
        let fits = |r: &Rect| r.y + r.height <= buttons;
        let place = |laid: Vec<(Tone, String, i32, bool)>| -> Vec<Line> {
            laid.into_iter().map(|(tone, text, at, more)| (tone, text, Rect { x, y: y + at, width: wide, height: px(18.) }, more)).filter(|(_, _, r, _)| fits(r)).collect()
        };
        let block = block.map(|at| Rect { x, y: y + at, width: wide, height: px(16. + 18. * shown as f64) });
        let scrolled = crate::between(self.scrolled, 0., self.block_most());
        let code = block
            .iter()
            .flat_map(|r| {
                let r = *r;
                let room = r.width - px(20.);
                self.block.iter().enumerate().map(move |(i, text)| (named(text, room, scale), Rect { x: r.x + px(10.), y: r.y + px(8. + 18. * i as f64 - scrolled), width: room, height: px(18.) }))
                    // What is scrolled out of the block is not in it.
                    .filter(move |(_, line)| line.y + line.height > r.y && line.y < r.y + r.height)
            })
            .filter(|(_, r)| fits(r))
            .collect();
        let title = titled
            .into_iter()
            .enumerate()
            .map(|(i, row)| (self.title[row].trim_end().to_owned(), Rect { x, y: y + px(18. + 22. * i as f64), width: titles, height: px(22.) }))
            // The first is there however low the window is.
            .filter(|(_, r)| r.y == y + px(18.) || fits(r))
            .collect();
        Layout {
            card,
            title,
            lines: place(lines),
            picture: picture.map(|(at, height)| Rect { x, y: y + at, width: wide, height }).filter(|r| fits(r)),
            // In a low window, as much of it as there is room for.
            block: block.map(|r| Rect { height: r.height.min(buttons - px(6.) - r.y), ..r }).filter(|r| r.height > px(18.)),
            code,
            after: place(after),
            check: check.map(|at| Rect { x, y: y + at - cut, width: wide, height: px(22.) }).filter(|r| r.y > y + px(30.)),
            away: self.aside.map(|_| Rect { x: card.x + width - px(8. + 28.), y: y + px(18. + 11. - 14.), width: px(28.), height: px(28.) }),
            cancel,
            other,
            accept,
        }
    }

    fn at(&self, layout: &Layout, x: f64, y: f64) -> Option<Part> {
        let check = layout.check.map(|r| (Part::Check, r));
        let cancel = layout.cancel.map(|r| (Part::Cancel, r));
        let other = layout.other.map(|r| (Part::Other, r));
        let away = layout.away.map(|r| (Part::Away, r));
        cancel.into_iter().chain(other).chain([(Part::Accept, layout.accept)]).chain(check).chain(away).find(|(_, r)| r.contains(x, y)).map(|(part, _)| part)
    }

    /// Whether a pixel of the window is the card's.
    pub fn inside(&self, x: f64, y: f64, size: (usize, usize), scale: f64) -> bool {
        self.place(size, scale).contains(x, y)
    }

    /// Where the card stands.
    pub fn place(&self, size: (usize, usize), scale: f64) -> Rect {
        self.lay_out(size, scale).card
    }

    fn press(&mut self, part: Part) -> Option<Part> {
        match part {
            Part::Accept if self.waits => None,
            Part::Check => {
                if let Some((_, ticked)) = &mut self.check {
                    *ticked = !*ticked;
                }
                None
            }
            part => Some(part),
        }
    }

    /// The answer, once there is one: `Cancel` or `Accept`.
    pub fn input(&mut self, event: &Event, size: (usize, usize), scale: f64) -> Option<Part> {
        match event {
            Event::Key(key) if key.kind == Some(KeyKind::Down) && !key.repeat && !key.composing => {
                self.held = None;
                let back = key.modifiers & modifiers::SHIFT != 0;
                let mut order = vec![Part::Accept];
                if self.cancel.is_some() {
                    order.insert(0, Part::Cancel);
                }
                if self.other.is_some() {
                    order.insert(0, Part::Other);
                }
                if self.check.is_some() {
                    order.insert(0, Part::Check);
                }
                let at = self.focus.and_then(|focus| order.iter().position(|part| *part == focus));
                match key.code {
                    0x35 => return Some(if self.aside.is_some() { Part::Away } else { Part::Cancel }),
                    0x30 | 0x7b | 0x7c => {
                        let next = match at {
                            Some(at) if back || key.code == 0x7b => (at + order.len() - 1) % order.len(),
                            Some(at) => (at + 1) % order.len(),
                            None => 0,
                        };
                        self.focus = Some(order[next]);
                    }
                    0x24 | 0x4c if key.modifiers & (modifiers::COMMAND | modifiers::CONTROL | modifiers::OPTION) == 0 => {
                        return self.focus.and_then(|focus| self.press(if focus == Part::Check { Part::Accept } else { focus }));
                    }
                    0x31 => return self.focus.and_then(|focus| self.press(focus)),
                    _ => {}
                }
            }
            Event::Mouse(mouse) => {
                let layout = self.lay_out(size, scale);
                let part = self.at(&layout, mouse.x, mouse.y);
                match mouse.kind {
                    MouseKind::Moved => {
                        window::set_pointer(if part.is_some() { Pointer::Link } else { Pointer::Arrow });
                        self.hover = part;
                    }
                    MouseKind::Down if mouse.button == 0 => self.held = part,
                    MouseKind::Up if mouse.button == 0 => {
                        if let Some(held) = self.held.take().filter(|held| Some(*held) == part) {
                            return self.press(held);
                        }
                    }
                    _ => {}
                }
            }
            Event::Scroll(scroll) => {
                let over = self.lay_out(size, scale).block.is_some_and(|block| block.contains(scroll.x, scroll.y));
                if over {
                    let by = if scroll.precise { scroll.dy } else { scroll.dy * 30. };
                    self.scrolled = crate::between(self.scrolled - by, 0., self.block_most());
                }
            }
            Event::Left => (self.hover, self.held) = (None, None),
            Event::Focus(false) | Event::Visible(false) => self.held = None,
            _ => {}
        }
        None
    }

    pub fn draw(&self, size: (usize, usize), scale: f64, theme: &Theme, marks: &mut Vec<Mark<'_>>) {
        use super::look::{self, Float, Kind, State};
        let c = &theme.chrome;
        let layout = self.lay_out(size, scale);
        let mut p = Paint { marks, scale };
        if self.aside.is_none() {
            look::scrim(&mut p, size, theme);
        }
        look::float(&mut p, layout.card, Float::Dialog, theme);
        for (text, r) in &layout.title {
            p.text(*r, text, Style::Headline, Align::Start, c.label);
        }
        if let Some(r) = layout.away {
            look::cross(&mut p, r, self.hover == Some(Part::Away), theme);
        }
        if let (Some(r), Some(picture)) = (layout.picture, &self.picture) {
            picture.draw(&mut p, r, theme);
        }
        if let Some(block) = layout.block {
            p.fill(block, 8., tint(c.label, 0x0c));
            p.marks.push(Mark::Clip(Some(block)));
        }
        for (text, r) in &layout.code {
            p.text(*r, text, Style::Code, Align::Start, c.secondary);
        }
        if let Some(block) = layout.block {
            p.marks.push(Mark::Clip(None));
            // A block that scrolls shows how far, at its edge.
            let most = self.block_most();
            if most > 0. {
                let whole = f64::from(block.height) + most * scale;
                let height = (f64::from(block.height) * f64::from(block.height) / whole).max(f64::from(p.px(20.))) as i32;
                let at = block.y + (f64::from(block.height - height) * (self.scrolled / most).clamp(0., 1.)) as i32;
                p.fill(Rect { x: block.x + block.width - p.px(5.), y: at, width: p.px(3.), height }, 1.5, tint(c.secondary, 0x6e));
            }
        }
        for (tone, text, r, _) in layout.lines.iter().chain(&layout.after) {
            let ink = match tone {
                Tone::Plain => c.secondary,
                Tone::Busy => theme.status_label("blocked"),
                Tone::Lost | Tone::Failed => theme.status_label("error"),
            };
            p.text(*r, text, SAID, Align::Start, ink);
        }
        if let (Some(r), Some((label, ticked))) = (layout.check, &self.check) {
            let side = p.px(16.);
            let square = Rect { x: r.x, y: r.y + (r.height - side) / 2, width: side, height: side };
            let state = State::hover(self.hover == Some(Part::Check)).focused(self.focus == Some(Part::Check));
            look::check(&mut p, square, *ticked, state, theme);
            p.text(Rect { x: r.x + p.px(24.), width: r.width - p.px(24.), ..r }, label, Style::Quiet, Align::Start, c.label);
        }
        let answers = layout.cancel.zip(self.cancel.as_deref()).map(|(r, label)| (Part::Cancel, r, label));
        let other = layout.other.zip(self.other.as_ref()).map(|(r, (label, _))| (Part::Other, r, label.as_str()));
        for (part, r, label) in answers.into_iter().chain(other).chain([(Part::Accept, layout.accept, self.accept.as_str())]) {
            let state = State { hover: self.hover == Some(part), pressed: self.held == Some(part), off: part == Part::Accept && self.waits, focus: self.focus == Some(part) };
            // What the dialog is for is its one filled answer: blue, or red
            // where it destroys. One that waits is not that yet.
            let kind = match (part, self.danger()) {
                (Part::Accept, true) if self.waits => Kind::Danger,
                (Part::Accept, false) if self.waits => Kind::Plain,
                (Part::Accept, true) => Kind::DangerMain,
                (Part::Accept, false) => Kind::Main,
                _ => Kind::Plain,
            };
            look::button(&mut p, r, label, None, kind, state, theme);
        }
    }

    /// Where its card and its answers are, as the window's tests read them.
    pub fn places(&self, size: (usize, usize), scale: f64) -> String {
        let layout = self.lay_out(size, scale);
        let Words { card, cancel, accept } = self.words;
        let focus = match self.focus {
            Some(Part::Cancel) => cancel,
            Some(Part::Accept) => accept,
            Some(Part::Check) => "check",
            Some(Part::Other) => self.other.as_ref().map_or("other", |(_, name)| name),
            Some(Part::Away) | None => "none",
        };
        let name = card.split(' ').next().unwrap_or(card);
        let mut out = format!("{card} {} {focus} {}\n", layout.card, self.title);
        if let Some(r) = layout.cancel {
            out.push_str(&format!("{name} {cancel} {r}\n"));
        }
        if let (Some(r), Some((_, other))) = (layout.other, &self.other) {
            out.push_str(&format!("{name} {other} {r}\n"));
        }
        out.push_str(&format!("{name} {accept} {}{}\n", layout.accept, if self.waits { " off" } else { "" }));
        if let Some(r) = layout.away {
            out.push_str(&format!("{name} away {r}\n"));
        }
        if let (Some(r), Some((words, ticked))) = (layout.check, &self.check) {
            out.push_str(&format!("{name} helpers-{} {r} {words}\n", if *ticked { "on" } else { "off" }));
        }
        out
    }

    pub fn describe(&self, size: (usize, usize), scale: f64) -> String {
        let name = self.words.card.split(' ').next().unwrap_or(self.words.card);
        let mut out = self.places(size, scale);
        for (tone, text) in &self.lines {
            out.push_str(&format!("{name}-says {tone:?} {text}\n"));
        }
        if let (Some(r), Some(picture)) = (self.lay_out(size, scale).picture, &self.picture) {
            out.push_str(&picture.describe(r, scale));
        }
        for line in &self.block {
            out.push_str(&format!("{name}-file {line}\n"));
        }
        for (tone, text) in &self.after {
            out.push_str(&format!("{name}-note {tone:?} {text}\n"));
        }
        out
    }

    /// Every line it shows, from its title to its answers: what each says
    /// first after `says`, `failed` or `note`, and after a plus where it goes
    /// on from the line before; its block's lines after `file`.
    #[cfg(test)]
    fn read(&self, size: (usize, usize), scale: f64) -> String {
        let layout = self.lay_out(size, scale);
        let mut out = format!("title {}", self.title);
        let line = |(tone, text, _, more): &Line, quiet: &str| {
            let kind = match (more, tone) {
                (true, _) => "+",
                (false, Tone::Failed | Tone::Lost) => "failed",
                (false, _) => quiet,
            };
            format!("\n{kind} {text}")
        };
        out.extend(layout.lines.iter().map(|laid| line(laid, "says")));
        out.extend(layout.code.iter().map(|(text, _)| format!("\nfile {text}")));
        out.extend(layout.after.iter().map(|laid| line(laid, "note")));
        out.push_str(&format!("\nbutton {}", self.accept));
        if let Some(cancel) = &self.cancel {
            out.push_str(&format!("\nbutton {cancel}"));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WORDS: Words = Words { card: "close card", cancel: "cancel", accept: "confirm" };

    fn key(code: u16) -> Event {
        Event::Key(desktop::window::Key { kind: Some(KeyKind::Down), code, ..Default::default() })
    }

    fn asked(lines: &[(Tone, &str)]) -> Question {
        Question::new(WORDS, "Close it?".into(), lines.iter().map(|(tone, text)| (*tone, text.to_string())).collect(), "Close")
    }

    #[test]
    fn return_goes_on_only_where_nothing_is_lost() {
        let size = (1280, 800);
        let mut plain = asked(&[(Tone::Plain, "Two terminals close."), (Tone::Busy, "Codex still works there.")]);
        assert_eq!(plain.input(&key(0x24), size, 1.), Some(Part::Accept));
        assert_eq!(plain.input(&key(0x35), size, 1.), Some(Part::Cancel));
        let mut lossy = asked(&[(Tone::Lost, "Lost for good: .env")]);
        assert_eq!(lossy.input(&key(0x24), size, 1.), Some(Part::Cancel));
        // Tab leads to the other answer.
        assert_eq!(lossy.input(&key(0x30), size, 1.), None);
        assert_eq!(lossy.input(&key(0x24), size, 1.), Some(Part::Accept));
        // Not before it is known what goes.
        let mut waiting = asked(&[]);
        waiting.waits = true;
        assert_eq!(waiting.input(&key(0x24), size, 1.), None);
        // What could not be done is red, and loses nothing: Return puts it
        // away.
        let mut told = Question::told(WORDS, "Not done".into(), vec![(Tone::Failed, "Cannot change it".into())], "OK");
        assert_eq!(told.input(&key(0x24), size, 1.), Some(Part::Accept));
        // One that came by itself takes no Return, until Tab leads to an
        // answer.
        let mut unasked = asked(&[(Tone::Plain, "Add the hook?")]);
        unasked.unasked();
        assert_eq!(unasked.input(&key(0x24), size, 1.), None);
        assert_eq!(unasked.input(&key(0x31), size, 1.), None);
        unasked.input(&key(0x30), size, 1.);
        assert_eq!(unasked.input(&key(0x24), size, 1.), Some(Part::Cancel));
    }

    #[test]
    fn the_answers_stay_in_sight_however_small_the_window_is() {
        let long = "Lost for good: ".to_owned() + &"a-file-that-git-ignores.txt, ".repeat(12);
        let mut question = asked(&[(Tone::Plain, "The folder goes."), (Tone::Lost, &long)]);
        question.check = Some(("Close its 2 helpers too".into(), true));
        question.block = vec!["~/.claude/settings.json".into(); 3];
        question.after = vec![(Tone::Plain, "To take it away later: moonship hooks remove".into())];
        for scale in [1., 1.5, 2.] {
            for (w, h) in [(230., 150.), (320., 220.), (1280., 800.)] {
                let size = ((w * scale) as usize, (h * scale) as usize);
                let layout = question.lay_out(size, scale);
                let card = layout.card;
                assert!(card.x >= 0 && card.y >= 0 && card.x + card.width <= size.0 as i32 && card.y + card.height <= size.1 as i32, "{w}x{h}");
                let cancel = layout.cancel.unwrap();
                for r in [cancel, layout.accept] {
                    assert!(r.x >= card.x && r.x + r.width <= card.x + card.width && r.y + r.height <= card.y + card.height, "{w}x{h}");
                }
                assert!(cancel.x + cancel.width <= layout.accept.x);
                // A long answer is whole beside a short one, where there is room.
                let long = Question::new(WORDS, "Not done yet.".into(), vec![], "Stop and Show Terminal").lay_out(size, scale);
                let between = long.cancel.unwrap();
                assert!(between.x >= long.card.x && between.x + between.width <= long.accept.x, "{w}x{h}");
                if w > 400. {
                    // Its words and 11 points either side, as the drawing's buttons have.
                    assert!(long.accept.width >= ((Style::Heading.wide("Stop and Show Terminal") + 22.) * scale) as i32, "{w}x{h}");
                }
                // A third answer keeps its distance too.
                let three = asked(&[(Tone::Plain, "In Orbit.")]).with_other("Don't Save", "discard").lay_out(size, scale);
                let (other, between) = (three.other.unwrap(), three.cancel.unwrap());
                assert!(other.x >= three.card.x && other.x + other.width < between.x && between.x + between.width < three.accept.x, "{w}x{h}");
                let above = layout.lines.iter().chain(&layout.after).map(|(_, _, r, _)| *r).chain(layout.code.iter().map(|(_, r)| *r)).chain(layout.block);
                assert!(above.into_iter().all(|r| r.y + r.height <= cancel.y), "{w}x{h}");
            }
        }
    }

    #[test]
    fn a_picture_stands_over_the_answers_and_goes_where_there_is_no_room_for_both() {
        use crate::app::computers::map::glimpse::{Shown, Tie};
        use crate::network::picture::Kind;
        let shown = |kind, name: &str| Shown { kind, name: name.into() };
        let picture = Glimpse { phone: shown(Kind::Phone, "iPhone 17 Pro"), computers: vec![(shown(Kind::Laptop, "MacBook Pro"), Tie::Kept), (shown(Kind::Desktop, "studio"), Tie::New)] };
        let question = asked(&[(Tone::Plain, "Claude Code asks for it, in moonship.")]).drawn(picture);
        for scale in [1., 1.5, 2.] {
            let laid = |w: f64, h: f64| question.lay_out(((w * scale) as usize, (h * scale) as usize), scale);
            let tall = laid(1280., 800.);
            let r = tall.picture.unwrap();
            let last = tall.lines.last().unwrap().2;
            assert!(r.y >= last.y + last.height && r.y + r.height <= tall.accept.y && r.x > tall.card.x);
            let low = laid(480., 300.);
            assert!(low.picture.is_none() && low.lines.len() == 1);
            assert!(low.accept.y + low.accept.height <= low.card.y + low.card.height);
        }
    }

    #[test]
    fn one_at_the_edge_keeps_its_cross_beside_its_words_and_the_window_for_who_works_there() {
        use crate::app::computers::map::glimpse::{Shown, Tie};
        use crate::network::picture::Kind;
        let shown = |kind, name: &str| Shown { kind, name: name.into() };
        let picture = Glimpse { phone: shown(Kind::Phone, "iPhone 17 Pro"), computers: vec![(shown(Kind::Laptop, "MacBook Pro"), Tie::Kept), (shown(Kind::Desktop, "studio"), Tie::New)] };
        let mut question = asked(&[(Tone::Plain, "Claude Code asks for it, in moonship.")]).drawn(picture);
        question.title = "Connect iPhone 17 Pro with studio, mac-mini, build-01, atölye and render-farm-frankfurt?".into();
        question.unasked();
        for scale in [1., 1.5, 2.] {
            let px = |n: f64| (n * scale) as i32;
            for (w, h, picture) in [(1280., 860., true), (480., 860., true), (1280., 420., false), (320., 230., false)] {
                for right in [true, false] {
                    let (size, x) = ((px(w) as usize, px(h) as usize), if right { px(w) - px(12.) } else { px(12.) });
                    question.stand(Aside { x, y: px(60.), right });
                    let laid = question.lay_out(size, scale);
                    let (card, away) = (laid.card, laid.away.unwrap());
                    assert_eq!((if right { card.x + card.width } else { card.x }, card.y), (x, px(60.)), "{w}x{h}");
                    assert!(card.x >= 0 && card.x + card.width <= size.0 as i32 && card.y + card.height <= size.1 as i32, "{w}x{h}: {card:?}");
                    assert!(laid.title.iter().all(|(_, r)| r.x + r.width <= away.x), "{w}x{h}");
                    assert!(away.x + away.width <= card.x + card.width && away.y >= card.y && laid.accept.y + laid.accept.height <= card.y + card.height, "{w}x{h}");
                    assert_eq!(laid.picture.is_some(), picture, "{w}x{h}");
                    // With its picture it leaves nearly half of the window.
                    assert!(!picture || card.height <= size.1 as i32 * 11 / 20, "{w}x{h}: {card:?}");
                    // It dims nothing: all it draws is its own.
                    let mut marks = Vec::new();
                    question.draw(size, scale, &crate::app::theme::DARK, &mut marks);
                    assert!(!marks.iter().any(|mark| matches!(mark, Mark::Rect { width, height, .. } if (usize::from(*width), usize::from(*height)) == size)), "{w}x{h}");
                    // Its cross and Esc say neither yes nor no.
                    let at = |kind| Event::Mouse(desktop::window::Mouse { kind, button: 0, x: f64::from(away.x + away.width / 2), y: f64::from(away.y + away.height / 2), modifiers: 0, clicks: 1 });
                    assert_eq!((question.input(&at(MouseKind::Down), size, scale), question.input(&at(MouseKind::Up), size, scale)), (None, Some(Part::Away)));
                    assert_eq!(question.input(&key(0x35), size, scale), Some(Part::Away));
                    assert_eq!(question.input(&key(0x24), size, scale), None);
                }
            }
        }
    }

    /// However long a sentence is, its lines are broken where they are full
    /// in the letters they are drawn in, so that none is cut at its end.
    #[test]
    fn no_line_of_what_is_said_is_cut_whatever_its_length() {
        let words = "Each line may run as a command, in the terminal of this workspace, on a computer that is named here to the very end of what it is called.";
        for (end, _) in words.char_indices().skip(20) {
            let question = asked(&[(Tone::Plain, &words[..end])]);
            let mut marks = Vec::new();
            question.draw((1280, 800), 2., &crate::app::theme::DARK, &mut marks);
            for mark in &marks {
                if let Mark::Label { text, style, width, .. } = mark {
                    assert!(style.wide(text) * 2. <= f64::from(*width), "{text:?} in {width}");
                }
            }
        }
    }

    #[test]
    fn what_is_said_is_read_in_even_lines_and_the_block_in_its_own() {
        let words = "Claude Code's hook also tells Moonship how to bring each conversation back after a restart of this computer.";
        let mut question = Question::told(WORDS, "Set up".into(), vec![(Tone::Plain, words.into()), (Tone::Failed, "Cannot change ~/.codex/hooks.json".into())], "OK");
        question.block = vec!["hook   ~/.claude/settings.json".into()];
        question.after = vec![(Tone::Plain, "To take them away later: moonship skill remove".into())];
        let read = question.read((1280, 800), 2.);
        let lines: Vec<&str> = read.lines().collect();
        assert_eq!(lines[0], "title Set up");
        assert!(lines[1].starts_with("says Claude Code's hook") && lines[2].starts_with("+ "), "{lines:#?}");
        let (first, second) = (lines[1].len() - 5, lines[2].len() - 2);
        assert!(first.max(second) < 2 * first.min(second), "{lines:#?}");
        assert_eq!(lines[3..], ["failed Cannot change ~/.codex/hooks.json", "file hook   ~/.claude/settings.json", "note To take them away later: moonship skill remove", "button OK"]);
        assert!(!question.places((1280, 800), 2.).contains("close cancel"), "one answer");
    }

    #[test]
    fn a_file_too_long_for_its_block_keeps_its_name_and_what_it_is() {
        let folder = "/a/place/the/person/chose/for/what/programs/keep/of/their/own/there/moonship/claude-mod";
        let command = "      git push --force-with-lease --set-upstream origin a-branch/with-a-name-as-long-as-this-one";
        let mut question = Question::told(WORDS, "Set up".into(), Vec::new(), "OK");
        question.block = vec!["hook  ~/.claude/settings.json".into(), format!("mod   {folder}"), folder.into(), command.into()];
        for (size, scale) in [((1280, 800), 1.), ((2560, 1600), 2.), ((620, 640), 2.)] {
            let read = question.read(size, scale);
            let files: Vec<&str> = read.lines().filter_map(|line| line.strip_prefix("file ")).collect();
            assert_eq!(files[3], command, "a command is no file: {read}");
            assert!(files[1].starts_with("mod   \u{2026}/") && files[1].ends_with("/claude-mod"), "{read}");
            assert!(files[2].starts_with("\u{2026}/") && files[2].ends_with("/claude-mod"), "{read}");
            let room = question.lay_out(size, scale).code[1].1.width;
            assert!(files[..3].iter().all(|line| Style::Code.wide(line) * scale <= f64::from(room)), "wider than {room}: {read}");
        }
        assert_eq!(question.read((1280, 800), 1.).lines().nth(1), Some("file hook  ~/.claude/settings.json"));
    }
}
