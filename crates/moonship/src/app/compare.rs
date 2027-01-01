//! What came of one task that several agents were given (0.53), beside each
//! other: who did it, what each changed, how the tests ended that ran last
//! and what each said last. From there a press leads to the conversation of
//! one or to its changes, or keeps the work of one.
//!
//! As many stand beside each other as can be read, the others under them. A
//! number or a word that did not come yet has its place already, so that
//! nothing moves as they come.
use super::card::Paint;
use super::glyphs::Style;
use super::icons::Icon;
use super::look::{self, Float, Kind, State};
use super::page::cut;
use super::renderer::{Align, Mark};
use super::sidebar::Rect;
use super::tasks_page::lines_of;
use super::theme::Theme;
use desktop::window::{self, Event, KeyKind, MouseKind, Pointer, modifiers};

/// Sizes, in points: the least and the most width of one, the card's air, its
/// head and its foot, and how high one is.
const NARROW: f64 = 232.;
const WIDE: f64 = 330.;
const AIR: f64 = 18.;
const GAP: f64 = 10.;
const HEAD: f64 = 48.;
const FOOT: f64 = 56.;
const TALL: f64 = 380.;
/// The air in one, its lines, and what its buttons take at its foot.
const INSET: f64 = 14.;
const LINE: f64 = 18.;
const BUTTONS: f64 = 28.;

/// What one of them did, as far as it is known.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct One {
    /// Its workspace, and the conversation there, if it is still open.
    pub id: String,
    pub terminal: Option<u32>,
    /// Who did it: "Codex".
    pub who: String,
    pub mark: Option<Icon>,
    /// "Working" or "Asks you", while that is so.
    pub state: &'static str,
    /// Lines that came and went, and the files; none where that cannot be
    /// told, as where another branch is checked out.
    pub changed: Option<Option<(u64, u64, u64)>>,
    /// What its chat told: its tests with whether they passed, and its last
    /// words; or why it told nothing.
    pub said: Option<Result<Said, String>>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Said {
    pub answer: String,
    pub ran: Option<(String, bool)>,
}

/// "3 files · +120 −8", as the list and the panel write it.
pub fn changed_words(changed: Option<(u64, u64, u64)>) -> String {
    match changed {
        None => "What it changed can’t be told here".to_owned(),
        Some((_, _, 0)) => "Nothing changed".to_owned(),
        Some((added, removed, files)) => format!("{} · +{added} −{removed}", crate::chat::ran::many(files, "file")),
    }
}

impl One {
    fn facts(&self) -> [(String, bool); 2] {
        let changed = self.changed.map_or_else(|| "…".to_owned(), changed_words);
        let ran = match &self.said {
            None => ("…".to_owned(), false),
            Some(Ok(Said { ran: Some((words, well)), .. })) => (words.clone(), !*well),
            Some(Ok(_)) => ("No tests ran".to_owned(), false),
            Some(Err(_)) => (String::new(), false),
        };
        [(changed, false), ran]
    }

    /// Its last words, or why there are none.
    fn words(&self) -> (&str, bool) {
        match &self.said {
            None => ("", true),
            Some(Err(why)) => (why, true),
            Some(Ok(said)) if said.answer.is_empty() => (if self.state.is_empty() { "It has not answered yet." } else { "" }, true),
            Some(Ok(said)) => (&said.answer, false),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spot {
    /// The conversation of one, by its place.
    Chat(usize),
    Changes(usize),
    Keep(usize),
    /// All of them stay, each as work of its own.
    All,
    Close,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Stay,
    Do(Spot),
}

pub struct Compare {
    /// What they were given, as their names begin.
    pub title: String,
    pub ones: Vec<One>,
    /// Why nothing is known of them.
    pub failed: Option<String>,
    hover: Option<Spot>,
    focus: Option<Spot>,
    held: Option<Spot>,
}

struct Cell {
    whole: Rect,
    name: Rect,
    facts: [Rect; 2],
    answer: Rect,
    changes: Rect,
    keep: Rect,
}

struct Layout {
    card: Rect,
    head: Rect,
    cells: Vec<Cell>,
    all: Rect,
    close: Rect,
}

const CHANGES: &str = "Changes";
const KEEP: &str = "Keep This One";
const ALL: &str = "Keep All";
const CLOSE: &str = "Close";

impl Compare {
    pub fn new(title: String, ones: Vec<One>) -> Self {
        Compare { title, ones, failed: None, hover: None, focus: None, held: None }
    }

    fn lay_out(&self, size: (usize, usize), scale: f64) -> Layout {
        let px = |n: f64| (n * scale).round() as i32;
        let (w, h) = (size.0 as i32, size.1 as i32);
        let count = self.ones.len().max(1) as i32;
        let room = (w - 2 * px(24.) - 2 * px(AIR)).max(px(120.));
        let across = crate::between((room + px(GAP)) / (px(NARROW) + px(GAP)), 1, count);
        // Three over one read worse than two over two.
        let across = if count == 4 && across == 3 { 2 } else { across };
        let down = (count + across - 1) / across;
        let wide = ((room - (across - 1) * px(GAP)) / across).min(px(WIDE));
        let width = across * wide + (across - 1) * px(GAP) + 2 * px(AIR);
        let least = px(2. * INSET + 24. + 2. * LINE + BUTTONS + 10.);
        let most = (h - 2 * px(16.) - px(HEAD + FOOT) - (down - 1) * px(GAP)) / down;
        let tall = px(TALL).min(most).max(least);
        let height = px(HEAD + FOOT) + down * tall + (down - 1) * px(GAP);
        let card = Rect { x: (w - width) / 2, width, ..look::dialog_at(size, height, scale) };
        let cells = (0..count)
            .take(self.ones.len())
            .map(|n| {
                let whole = Rect { x: card.x + px(AIR) + n % across * (wide + px(GAP)), y: card.y + px(HEAD) + n / across * (tall + px(GAP)), width: wide, height: tall };
                let inside = Rect { x: whole.x + px(INSET), width: whole.width - 2 * px(INSET), ..whole };
                let name = Rect { y: whole.y + px(INSET), height: px(24.), ..inside };
                let line = |n: i32| Rect { y: name.y + name.height + n * px(LINE), height: px(LINE), ..inside };
                let foot = Rect { y: whole.y + whole.height - px(INSET + BUTTONS), height: px(BUTTONS), ..inside };
                let top = line(2).y + px(8.);
                let keep = look::button_wide(KEEP, false, scale).min(inside.width);
                let changes = look::button_wide(CHANGES, false, scale).min((inside.width - keep - px(8.)).max(0));
                Cell {
                    whole,
                    name,
                    facts: [line(0), line(1)],
                    answer: Rect { y: top, height: (foot.y - px(10.) - top).max(0), ..inside },
                    changes: Rect { width: changes, ..foot },
                    keep: Rect { x: foot.x + foot.width - keep, width: keep, ..foot },
                }
            })
            .collect();
        let foot = card.y + card.height - px(AIR + BUTTONS);
        let button = |words: &str| look::button_wide(words, false, scale).max(px(72.));
        let close = Rect { x: card.x + card.width - px(AIR) - button(CLOSE), y: foot, width: button(CLOSE), height: px(BUTTONS) };
        Layout { card, head: Rect { x: card.x + px(AIR), y: card.y, width: card.width - 2 * px(AIR), height: px(HEAD) }, cells, all: Rect { x: card.x + px(AIR), width: button(ALL), ..close }, close }
    }

    /// Whether one can be kept: there is another beside it.
    fn choice(&self) -> bool {
        self.ones.len() > 1
    }

    fn spots(&self, l: &Layout) -> Vec<(Spot, Rect)> {
        let mut spots = Vec::new();
        for (n, cell) in l.cells.iter().enumerate() {
            if self.ones[n].terminal.is_some() {
                spots.push((Spot::Chat(n), Rect { height: cell.answer.y + cell.answer.height - cell.name.y, ..cell.name }));
            }
            spots.push((Spot::Changes(n), cell.changes));
            if self.choice() {
                spots.push((Spot::Keep(n), cell.keep));
            }
        }
        if self.choice() {
            spots.push((Spot::All, l.all));
        }
        spots.push((Spot::Close, l.close));
        spots
    }

    pub fn input(&mut self, event: &Event, size: (usize, usize), scale: f64) -> Outcome {
        let l = self.lay_out(size, scale);
        let spots = self.spots(&l);
        let at = |x: f64, y: f64| spots.iter().find(|(_, r)| r.contains(x, y)).map(|(spot, _)| *spot);
        match event {
            Event::Mouse(m) => match m.kind {
                MouseKind::Moved => {
                    self.hover = at(m.x, m.y);
                    window::set_pointer(if matches!(self.hover, Some(Spot::Chat(_))) { Pointer::Link } else { Pointer::Arrow });
                }
                MouseKind::Down if m.button == 0 => self.held = at(m.x, m.y),
                // It counts where it began: the press that opened this ends
                // over it.
                MouseKind::Up if m.button == 0 => {
                    if let Some(spot) = self.held.take().filter(|held| at(m.x, m.y) == Some(*held)) {
                        return Outcome::Do(spot);
                    }
                }
                _ => {}
            },
            Event::Key(key) if key.kind == Some(KeyKind::Down) && !key.composing => {
                let back = key.modifiers & modifiers::SHIFT != 0;
                let now = self.focus.and_then(|focus| spots.iter().position(|(spot, _)| *spot == focus));
                let step = |by: usize| spots[now.map_or(if by == 1 { 0 } else { spots.len() - 1 }, |at| (at + by) % spots.len())].0;
                match key.code {
                    0x35 => return Outcome::Do(Spot::Close),
                    0x30 if back => self.focus = Some(step(spots.len() - 1)),
                    0x30 | 0x7c | 0x7d => self.focus = Some(step(1)),
                    0x7b | 0x7e => self.focus = Some(step(spots.len() - 1)),
                    0x24 | 0x4c | 0x31 if !key.repeat => return self.focus.map_or(Outcome::Stay, Outcome::Do),
                    _ => {}
                }
            }
            Event::Left => self.hover = None,
            _ => {}
        }
        Outcome::Stay
    }

    pub fn draw(&self, size: (usize, usize), scale: f64, theme: &Theme, marks: &mut Vec<Mark<'_>>) {
        let l = self.lay_out(size, scale);
        let c = &theme.chrome;
        let mut p = Paint { marks, scale };
        look::scrim(&mut p, size, theme);
        look::float(&mut p, l.card, Float::Dialog, theme);
        p.text(l.head, &cut(Style::Headline, &self.title, l.head.width, scale), Style::Headline, Align::Start, c.label);
        let state = |spot: Spot| State::hover(self.hover == Some(spot)).focused(self.focus == Some(spot));
        for (n, (one, cell)) in self.ones.iter().zip(&l.cells).enumerate() {
            look::group(&mut p, cell.whole, theme);
            if self.focus == Some(Spot::Chat(n)) {
                look::ring(&mut p, cell.whole, 8., theme);
                look::group(&mut p, cell.whole, theme);
            }
            let mut name = cell.name;
            if let Some(mark) = one.mark {
                p.sized(Rect { width: p.px(16.), ..name }, mark, 15., c.secondary);
                (name.x, name.width) = (name.x + p.px(22.), name.width - p.px(22.));
            }
            let state_wide = (Style::Note.wide(one.state) * scale).ceil() as i32;
            if !one.state.is_empty() {
                p.text(name, one.state, Style::Note, Align::End, c.secondary);
                name.width -= state_wide + p.px(8.);
            }
            let lit = self.hover == Some(Spot::Chat(n));
            p.text(name, &cut(Style::Title, &one.who, name.width, scale), Style::Title, Align::Start, if lit { look::link_ink(theme) } else { c.label });
            for ((words, bad), r) in one.facts().into_iter().zip(cell.facts) {
                p.text(r, &cut(Style::Note, &words, r.width, scale), Style::Note, Align::Start, if bad { theme.status_label("error") } else { c.secondary });
            }
            let (words, quiet) = one.words();
            let fits = cell.answer.height / p.px(LINE).max(1);
            if fits > 0 {
                for (k, line) in lines_of(words, Style::Quiet, cell.answer.width, fits as usize, scale).into_iter().enumerate() {
                    let r = Rect { y: cell.answer.y + p.px(LINE) * k as i32, height: p.px(LINE), ..cell.answer };
                    p.text(r, &line, Style::Quiet, Align::Start, if quiet { c.tertiary } else { c.label });
                }
            }
            look::button(&mut p, cell.changes, CHANGES, None, Kind::Plain, state(Spot::Changes(n)), theme);
            if self.choice() {
                look::button(&mut p, cell.keep, KEEP, None, Kind::Plain, state(Spot::Keep(n)), theme);
            }
        }
        if let Some(why) = &self.failed {
            let r = Rect { x: l.all.x + l.all.width + p.px(12.), width: (l.close.x - l.all.x - l.all.width - p.px(24.)).max(0), ..l.all };
            p.text(r, &cut(Style::Note, why, r.width, scale), Style::Note, Align::Start, theme.status_label("blocked"));
        }
        if self.choice() {
            look::button(&mut p, l.all, ALL, None, Kind::Plain, state(Spot::All), theme);
        }
        look::button(&mut p, l.close, CLOSE, None, Kind::Plain, state(Spot::Close), theme);
    }

    /// The card in lines for the window's seam.
    pub fn describe(&self, size: (usize, usize), scale: f64) -> String {
        use std::fmt::Write as _;
        let l = self.lay_out(size, scale);
        let mut out = format!("compare {} {}\n", l.card, self.title);
        for (spot, r) in self.spots(&l) {
            let (name, says) = match spot {
                Spot::Chat(n) => (format!("chat-{n}"), {
                    let one = &self.ones[n];
                    let [(changed, _), (ran, _)] = one.facts();
                    format!("{} | {} | {changed} | {ran} | {}", one.who, one.state, one.words().0.replace('\n', " "))
                }),
                Spot::Changes(n) => (format!("changes-{n}"), String::new()),
                Spot::Keep(n) => (format!("keep-{n}"), String::new()),
                Spot::All => ("all".to_owned(), String::new()),
                Spot::Close => ("close".to_owned(), String::new()),
            };
            let _ = writeln!(out, "compare-{name} {r} {says}");
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use desktop::window::{Key, Mouse};

    fn card(count: usize) -> Compare {
        Compare::new("Login fix".into(), (0..count).map(|n| One { id: format!("w{n}"), terminal: Some(n as u32 + 1), who: format!("Agent {n}"), ..One::default() }).collect())
    }

    #[test]
    fn as_many_stand_beside_each_other_as_can_be_read_and_none_leaves_the_window() {
        for scale in [1., 2.] {
            for (count, width, across) in [(2, 1280., 2), (3, 1280., 3), (4, 1280., 4), (4, 900., 2), (3, 600., 2), (2, 420., 1)] {
                let size = ((width * scale) as usize, (900. * scale) as usize);
                let l = card(count).lay_out(size, scale);
                let first = l.cells[0].whole.y;
                assert_eq!(l.cells.iter().filter(|cell| cell.whole.y == first).count(), across, "{count} in {width}");
                assert!(l.card.x >= 0 && l.card.x + l.card.width <= size.0 as i32 && l.card.y >= 0 && l.card.y + l.card.height <= size.1 as i32);
                for cell in &l.cells {
                    assert!(cell.changes.x + cell.changes.width < cell.keep.x && cell.keep.x + cell.keep.width <= cell.whole.x + cell.whole.width);
                    assert!(cell.answer.height > 0 && cell.answer.y + cell.answer.height < cell.changes.y);
                    assert!(cell.whole.y + cell.whole.height < l.close.y);
                }
            }
        }
    }

    #[test]
    fn what_is_known_of_each_is_said_and_what_is_not_yet_has_its_place() {
        let mut one = One::default();
        assert_eq!(one.facts().map(|(words, _)| words), ["…", "…"]);
        one.changed = Some(Some((120, 8, 1)));
        one.said = Some(Ok(Said { answer: "Done.".into(), ran: Some(("2 of 14 tests failed".into(), false)) }));
        assert_eq!(one.facts(), [("1 file · +120 −8".into(), false), ("2 of 14 tests failed".into(), true)]);
        assert_eq!(one.words(), ("Done.", false));
        (one.changed, one.said) = (Some(Some((0, 0, 0))), Some(Ok(Said::default())));
        assert_eq!(one.facts().map(|(words, _)| words), ["Nothing changed", "No tests ran"]);
        assert_eq!(one.words(), ("It has not answered yet.", true));
        (one.changed, one.said) = (Some(None), Some(Err("Its chat did not answer.".into())));
        assert_eq!((one.facts()[0].0.as_str(), one.words()), ("What it changed can’t be told here", ("Its chat did not answer.", true)));
    }

    #[test]
    fn a_press_counts_where_it_began_and_return_does_nothing_before_a_key_led_somewhere() {
        let (mut card, size) = (card(2), (1280, 900));
        let spots = card.spots(&card.lay_out(size, 1.));
        let r = spots.iter().find(|(spot, _)| *spot == Spot::Keep(1)).unwrap().1;
        let mouse = |kind| Event::Mouse(Mouse { kind, x: f64::from(r.x + 3), y: f64::from(r.y + 3), button: 0, modifiers: 0, clicks: 1 });
        assert_eq!(card.input(&mouse(MouseKind::Up), size, 1.), Outcome::Stay);
        card.input(&mouse(MouseKind::Down), size, 1.);
        assert_eq!(card.input(&mouse(MouseKind::Up), size, 1.), Outcome::Do(Spot::Keep(1)));
        let key = |code| Event::Key(Key { kind: Some(KeyKind::Down), code, ..Key::default() });
        assert_eq!(card.input(&key(0x24), size, 1.), Outcome::Stay);
        card.input(&key(0x30), size, 1.);
        assert_eq!(card.input(&key(0x24), size, 1.), Outcome::Do(Spot::Chat(0)));
        card.input(&key(0x7b), size, 1.);
        assert_eq!(card.input(&key(0x24), size, 1.), Outcome::Do(Spot::Close));
        assert_eq!(card.input(&key(0x35), size, 1.), Outcome::Do(Spot::Close));
    }

    /// One that is alone by now is not chosen among others.
    #[test]
    fn where_only_one_is_left_there_is_nothing_to_keep() {
        let card = card(1);
        let spots: Vec<Spot> = card.spots(&card.lay_out((900, 700), 1.)).into_iter().map(|(spot, _)| spot).collect();
        assert_eq!(spots, [Spot::Chat(0), Spot::Changes(0), Spot::Close]);
    }
}
