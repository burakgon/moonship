//! A question before something happens that cannot be taken back: what it
//! is, what goes with it, and two answers. Every question of the window
//! looks and answers alike.
use super::{
    card::{self, Paint, tint},
    glyphs::Style,
    icons::Icon,
    multiline, picker,
    renderer::{Align, Mark},
    sidebar::Rect,
    theme::Theme,
};
use desktop::window::{self, Event, KeyKind, MouseKind, Pointer, modifiers};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Plain,
    /// Something goes on there still.
    Busy,
    /// It cannot be had back.
    Lost,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Cancel,
    Accept,
    Check,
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
    /// A box to tick, and whether it is.
    pub check: Option<(String, bool)>,
    accept: String,
    /// What to do is not known yet, or is being done.
    pub waits: bool,
    focus: Part,
    hover: Option<Part>,
    held: Option<Part>,
}

struct Layout {
    card: Rect,
    lines: Vec<(Tone, String, Rect)>,
    check: Option<Rect>,
    cancel: Rect,
    accept: Rect,
}

impl Question {
    pub fn new(words: Words, title: String, lines: Vec<(Tone, String)>, accept: &str) -> Self {
        let mut this = Self { words, title, lines, check: None, accept: accept.into(), waits: false, focus: Part::Accept, hover: None, held: None };
        this.settle();
        this
    }

    /// Return must not lose anything by itself.
    pub fn settle(&mut self) {
        self.focus = if self.danger() { Part::Cancel } else { Part::Accept };
    }

    /// An answer that is only typed by habit is no.
    pub fn hesitate(&mut self) {
        self.focus = Part::Cancel;
    }

    fn danger(&self) -> bool {
        self.lines.iter().any(|(tone, _)| *tone == Tone::Lost)
    }

    fn lay_out(&self, size: (usize, usize), scale: f64) -> Layout {
        let px = |n: f64| (n * scale).round() as i32;
        let width = px(400.).min(size.0 as i32 - 2 * px(12.)).max(0);
        let wide = width - 2 * px(20.);
        let mut high = px(20. + 24. + 8.);
        let mut lines = Vec::new();
        for (tone, text) in &self.lines {
            for row in multiline::display_lines(text, f64::from(wide) / scale) {
                lines.push((*tone, text[row].trim_end().to_owned(), high));
                high += px(18.);
            }
            high += px(5.);
        }
        let check = self.check.is_some().then_some(high + px(2.));
        if check.is_some() {
            high += px(26.);
        }
        high += px(14.);
        let buttons = high;
        high += px(30. + 18.);
        let most = size.1 as i32 - 2 * px(8.);
        // A very low window gives up lines, never the answers.
        let cut = (high - most).max(0);
        let place = picker::place(size, scale, high.min(most));
        let card = Rect { x: (size.0 as i32 - width) / 2, width, ..place };
        let (x, y) = (card.x + px(20.), card.y);
        let buttons = y + buttons - cut;
        let label = |text: &str| ((Style::Heading.wide(text) * scale).ceil() as i32 + px(28.)).max(px(76.));
        let accept = label(&self.accept).min((wide - px(8.)) / 2);
        let cancel = label("Cancel").min((wide - px(8.)) / 2);
        let accept = Rect { x: card.x + width - px(20.) - accept, y: buttons, width: accept, height: px(30.) };
        Layout {
            card,
            lines: lines
                .into_iter()
                .map(|(tone, text, at)| (tone, text, Rect { x, y: y + at, width: wide, height: px(18.) }))
                .filter(|(.., r)| r.y + r.height <= buttons)
                .collect(),
            check: check.map(|at| Rect { x, y: y + at - cut, width: wide, height: px(22.) }).filter(|r| r.y > y + px(30.)),
            cancel: Rect { x: accept.x - px(8.) - cancel, width: cancel, ..accept },
            accept,
        }
    }

    fn at(&self, layout: &Layout, x: f64, y: f64) -> Option<Part> {
        let check = layout.check.map(|r| (Part::Check, r));
        [(Part::Cancel, layout.cancel), (Part::Accept, layout.accept)].into_iter().chain(check).find(|(_, r)| r.contains(x, y)).map(|(part, _)| part)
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
                let order: &[Part] = if self.check.is_some() { &[Part::Check, Part::Cancel, Part::Accept] } else { &[Part::Cancel, Part::Accept] };
                let at = order.iter().position(|part| *part == self.focus).unwrap_or(0);
                match key.code {
                    0x35 => return Some(Part::Cancel),
                    0x30 | 0x7b | 0x7c => {
                        let by = if back || key.code == 0x7b { order.len() - 1 } else { 1 };
                        self.focus = order[(at + by) % order.len()];
                    }
                    0x24 | 0x4c if key.modifiers & (modifiers::COMMAND | modifiers::CONTROL | modifiers::OPTION) == 0 => return self.press(if self.focus == Part::Check { Part::Accept } else { self.focus }),
                    0x31 => return self.press(self.focus),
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
            Event::Left => (self.hover, self.held) = (None, None),
            Event::Focus(false) | Event::Visible(false) => self.held = None,
            _ => {}
        }
        None
    }

    pub fn draw(&self, size: (usize, usize), scale: f64, theme: &Theme, marks: &mut Vec<Mark<'_>>) {
        let c = &theme.chrome;
        let layout = self.lay_out(size, scale);
        picker::behind(size, theme, marks);
        card::frame(layout.card, scale, theme, marks);
        let mut p = Paint { marks, scale };
        let title = Rect { x: layout.card.x + p.px(20.), y: layout.card.y + p.px(18.), width: layout.card.width - p.px(40.), height: p.px(24.) };
        p.text(title, &self.title, Style::Dialog, Align::Start, c.label);
        for (tone, text, r) in &layout.lines {
            let ink = match tone {
                Tone::Plain => c.secondary,
                Tone::Busy => theme.status_label("blocked"),
                Tone::Lost => theme.status_label("error"),
            };
            p.text(*r, text, Style::Entry, Align::Start, ink);
        }
        if let (Some(r), Some((label, ticked))) = (layout.check, &self.check) {
            let side = p.px(16.);
            let square = Rect { x: r.x, y: r.y + (r.height - side) / 2, width: side, height: side };
            if self.focus == Part::Check {
                let edge = p.px(2.);
                p.fill(Rect { x: square.x - edge, y: square.y - edge, width: side + 2 * edge, height: side + 2 * edge }, 6.5, tint(theme.accent(), 0x70));
            }
            p.fill(square, 4.5, if *ticked { tint(theme.accent(), 255) } else { tint(c.label, 0x30) });
            if *ticked {
                p.sized(square, Icon::Check, 14., [0xff; 3]);
            }
            p.text(Rect { x: r.x + p.px(24.), width: r.width - p.px(24.), ..r }, label, Style::Entry, Align::Start, c.label);
        }
        for (part, r, label) in [(Part::Cancel, layout.cancel, "Cancel"), (Part::Accept, layout.accept, self.accept.as_str())] {
            let over = self.hover == Some(part);
            if self.focus == part {
                let edge = p.px(2.);
                p.fill(Rect { x: r.x - edge, y: r.y - edge, width: r.width + 2 * edge, height: r.height + 2 * edge }, 11., tint(theme.accent(), 0xa0));
                p.fill(r, 9., tint(c.card, 255));
            }
            let (under, ink) = match part {
                Part::Accept if self.waits => (tint(c.label, 0x30), c.card),
                // White on the red of every theme.
                Part::Accept if self.danger() => (tint([0xd7, 0x2f, 0x27], if over { 0xdd } else { 0xff }), [0xff; 3]),
                Part::Accept => (tint(c.label, if over { 0xdd } else { 0xff }), c.card),
                _ => (tint(c.label, if over { 0x20 } else { 0x12 }), c.label),
            };
            p.fill(r, 9., under);
            p.text(r, label, Style::Heading, Align::Center, ink);
        }
    }

    pub fn describe(&self, size: (usize, usize), scale: f64) -> String {
        let layout = self.lay_out(size, scale);
        let Words { card, cancel, accept } = self.words;
        let focus = match self.focus {
            Part::Cancel => cancel,
            Part::Accept => accept,
            Part::Check => "check",
        };
        let name = card.split(' ').next().unwrap_or(card);
        let mut out = format!("{card} {} {focus} {}\n", layout.card, self.title);
        for (tone, text) in &self.lines {
            out.push_str(&format!("{name}-says {tone:?} {text}\n"));
        }
        out.push_str(&format!("{name} {cancel} {}\n", layout.cancel));
        out.push_str(&format!("{name} {accept} {}{}\n", layout.accept, if self.waits { " off" } else { "" }));
        if let (Some(r), Some((_, ticked))) = (layout.check, &self.check) {
            out.push_str(&format!("{name} helpers-{} {r}\n", if *ticked { "on" } else { "off" }));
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
    }

    #[test]
    fn the_answers_stay_in_sight_however_small_the_window_is() {
        let long = "Lost for good: ".to_owned() + &"a-file-that-git-ignores.txt, ".repeat(12);
        let mut question = asked(&[(Tone::Plain, "The folder goes."), (Tone::Lost, &long)]);
        question.check = Some(("Close its 2 helpers too".into(), true));
        for scale in [1., 1.5, 2.] {
            for (w, h) in [(230., 150.), (320., 220.), (1280., 800.)] {
                let size = ((w * scale) as usize, (h * scale) as usize);
                let layout = question.lay_out(size, scale);
                let card = layout.card;
                assert!(card.x >= 0 && card.y >= 0 && card.x + card.width <= size.0 as i32 && card.y + card.height <= size.1 as i32, "{w}x{h}");
                for r in [layout.cancel, layout.accept] {
                    assert!(r.x >= card.x && r.x + r.width <= card.x + card.width && r.y + r.height <= card.y + card.height, "{w}x{h}");
                }
                assert!(layout.cancel.x + layout.cancel.width <= layout.accept.x);
                assert!(layout.lines.iter().all(|(.., r)| r.y + r.height <= layout.cancel.y));
            }
        }
    }
}
