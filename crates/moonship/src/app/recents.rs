//! The conversations used last, as a small card in the middle of the window:
//! one is chosen, and each press of its keys chooses the next. It knows how
//! they are gone through and drawn, not how one gets there.
use super::{
    card::{Paint, tint},
    finder::called,
    glyphs::Style,
    look,
    renderer::{Align, Mark},
    sidebar::{Recent, Rect},
    text_field::visible,
    theme::{Theme, scale},
};
use desktop::window::modifiers::{COMMAND, CONTROL, OPTION};
use std::cell::RefCell;
use std::fmt::Write as _;
use std::time::{Duration, Instant};

/// As many as are taken in with one look.
pub const MOST: usize = 8;

/// Keys that are pressed and let go of at once lead back without the card:
/// it would only flash.
pub const SHOWS_AFTER: Duration = Duration::from_millis(120);

/// The keys that hold it open. Shift is none: with it one goes back.
const HOLDS: usize = CONTROL | OPTION | COMMAND;

/// Sizes, in points.
const WIDTH: f64 = 480.;
const ROW: f64 = 36.;
const PAD: f64 = 8.;

/// How many conversations gone to are kept in mind.
const KEPT: usize = 64;

thread_local! {
    /// The conversations the person went to, in whichever window, by their
    /// computers and their Terminals: the last one first.
    static GONE: RefCell<Vec<(String, u32)>> = const { RefCell::new(Vec::new()) };
}

/// A conversation came in front of its person.
pub fn went_to(computer: &str, terminal: u32) {
    GONE.with_borrow_mut(|gone| {
        let is = |one: &(String, u32)| one.1 == terminal && one.0 == computer;
        if gone.first().is_some_and(is) {
            return;
        }
        gone.retain(|one| !is(one));
        gone.insert(0, (computer.to_owned(), terminal));
        gone.truncate(KEPT);
    });
}

/// Those gone to, the last one first.
pub fn gone_to() -> Vec<(String, u32)> {
    GONE.with_borrow(Clone::clone)
}

pub struct Card {
    rows: Vec<Recent>,
    at: usize,
    /// What is held down: letting go of any of it goes there. Nothing where
    /// the card was opened from a menu, and stays.
    held: usize,
    since: Instant,
    /// It is in sight, from then on.
    shown: bool,
    hover: Option<usize>,
}

impl Card {
    /// With the one before the one in front chosen, or the first where the one
    /// in front is no conversation. None where there is none to go to.
    pub fn open(rows: Vec<Recent>, front: Option<&(String, u32)>, held: usize) -> Option<Card> {
        let there = front.is_some_and(|front| rows.first().is_some_and(|row| row.is(front)));
        let at = usize::from(there);
        (at < rows.len()).then(|| Card { rows, at, held: held & HOLDS, since: Instant::now(), shown: held & HOLDS == 0, hover: None })
    }

    pub fn chosen(&self) -> &Recent {
        &self.rows[self.at]
    }

    /// Goes `by` one on or back, round and round. Whoever does wants to see
    /// where.
    pub fn step(&mut self, by: isize) {
        self.at = (self.at as isize + by).rem_euclid(self.rows.len() as isize) as usize;
        self.shown = true;
    }

    /// Whether what was held is, with `held` down now.
    pub fn is_let_go(&self, held: usize) -> bool {
        self.held != 0 && held & self.held != self.held
    }

    /// Whether it stays until one is chosen or it is put away.
    pub fn stays(&self) -> bool {
        self.held == 0
    }

    pub fn in_sight(&self) -> bool {
        self.shown || self.since.elapsed() >= SHOWS_AFTER
    }

    /// Whether it came in sight just now, and is to be drawn.
    pub fn comes_in_sight(&mut self) -> bool {
        let comes = !self.shown && self.in_sight();
        self.shown |= comes;
        comes
    }

    /// What is told of them now, in the order they stand in: nothing moves
    /// under a finger. Whether anything is another.
    pub fn hear(&mut self, now: &[Recent]) -> bool {
        let mut other = false;
        for row in &mut self.rows {
            if let Some(told) = now.iter().find(|told| (&told.computer, told.terminal) == (&row.computer, row.terminal))
                && told != row
            {
                row.clone_from(told);
                other = true;
            }
        }
        other
    }

    fn places(&self, size: (usize, usize), scale: f64) -> (Rect, Vec<Rect>) {
        let px = |n: f64| (n * scale).round() as i32;
        let (wide, high) = (size.0 as i32, size.1 as i32);
        let width = px(WIDTH).min(wide - 2 * px(8.)).max(0);
        // On a small window as many as it has room for.
        let room = ((high - 2 * px(8.) - 2 * px(PAD)) / px(ROW)).max(1) as usize;
        let count = self.rows.len().min(room);
        let height = count as i32 * px(ROW) + 2 * px(PAD);
        let card = Rect { x: (wide - width) / 2, y: ((high - height) / 3).max(px(8.)), width, height };
        let row = |at: usize| Rect { x: card.x + px(PAD), y: card.y + px(PAD) + at as i32 * px(ROW), width: width - 2 * px(PAD), height: px(ROW) };
        (card, (0..count).map(row).collect())
    }

    /// The first row in sight: the chosen one is among them.
    fn first(&self, count: usize) -> usize {
        (self.at + 1).saturating_sub(count)
    }

    pub fn row_at(&self, size: (usize, usize), scale: f64, (x, y): (f64, f64)) -> Option<usize> {
        let (_, rows) = self.places(size, scale);
        rows.iter().position(|row| row.contains(x, y)).map(|at| self.first(rows.len()) + at)
    }

    pub fn choose(&mut self, at: usize) {
        self.at = at.min(self.rows.len() - 1);
    }

    /// Whether the pointer rests on another row now.
    pub fn point_at(&mut self, at: Option<usize>) -> bool {
        std::mem::replace(&mut self.hover, at) != at
    }

    /// Its project, and its computer where that is not the one in front.
    fn beside(row: &Recent, here: &str) -> String {
        if row.computer == here { row.project.clone() } else { format!("{} · {}", row.project, called(&row.computer)) }
    }

    pub fn draw(&self, size: (usize, usize), scale: f64, (theme, step): (&Theme, u8), here: &str, marks: &mut Vec<Mark<'_>>) {
        let c = &theme.chrome;
        let (card, places) = self.places(size, scale);
        let first = self.first(places.len());
        let mut p = Paint { marks, scale };
        look::surface(&mut p, card, scale::DIALOG, theme.plane(if theme.is_dark() { 1 } else { 2 }), true, theme);
        for (at, r) in places.into_iter().enumerate().map(|(at, r)| (first + at, r)) {
            let row = &self.rows[at];
            if at == self.at {
                p.fill(r, 8., tint(c.label, if theme.is_dark() { 0x1c } else { 0x14 }));
            } else if self.hover == Some(at) {
                p.fill(r, 8., theme.over());
            }
            let ink = row.hue.map_or(if at == self.at { c.label } else { c.secondary }, |hue| theme.hue(hue).0);
            p.icon(Rect { x: r.x + p.px(10.), width: p.px(20.), ..r }, row.icon, ink);
            let mut right = r.x + r.width - p.px(10.);
            if let Some((icon, ink)) = row.state.icon(row.inferred, step, theme) {
                p.sized(Rect { x: right - p.px(15.), width: p.px(15.), ..r }, icon, 15., ink);
                right -= p.px(23.);
            }
            let wide = |style: Style, text: &str| (style.wide(text) * scale).ceil() as i32 + 1;
            let (x, name, beside) = (r.x + p.px(40.), visible(&row.name), Self::beside(row, here));
            // Of two that do not both fit the name gives way last, and what is
            // beside it is there with enough of it to be read or not at all.
            let keeps = wide(Style::Entry, &beside).min((right - x) / 3);
            let whole = wide(Style::Title, &name);
            let width = whole.min((right - x - keeps - p.px(10.)).max(0));
            p.text(Rect { x, width, ..r }, &name, Style::Title, Align::Start, c.label);
            let from = x + width + p.px(10.);
            if right - from > p.px(30.) {
                p.text(Rect { x: from, width: right - from, ..r }, &beside, Style::Entry, Align::Start, c.secondary);
            }
        }
    }

    /// The card and the rows in sight, as the window's tests read them.
    pub fn describe(&self, size: (usize, usize), scale: f64, here: &str) -> String {
        let (card, places) = self.places(size, scale);
        let first = self.first(places.len());
        let mut out = format!("recents card {card}{}\n", if self.stays() { " stays" } else { "" });
        for (at, r) in places.into_iter().enumerate().map(|(at, r)| (first + at, r)) {
            let row = &self.rows[at];
            let chosen = if at == self.at { " chosen" } else { "" };
            let _ = writeln!(out, "recent {at} {r}{chosen} {} | {}", visible(&row.name), Self::beside(row, here));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{icons::Icon, sidebar::State};

    fn recent(computer: &str, terminal: u32, name: &str) -> Recent {
        Recent { computer: computer.into(), terminal, icon: Icon::Agent, hue: None, name: name.into(), project: "orbit".into(), state: State::Quiet, inferred: false }
    }

    fn one(computer: &str, terminal: u32) -> (String, u32) {
        (computer.into(), terminal)
    }

    fn rows(count: u32) -> Vec<Recent> {
        (1..=count).map(|id| recent("local", id, &format!("Chat {id}"))).collect()
    }

    #[test]
    fn the_one_before_the_one_in_front_is_chosen_first_and_each_step_goes_one_on_round_and_round() {
        let mut card = Card::open(rows(3), Some(&one("local", 1)), CONTROL).unwrap();
        assert_eq!(card.chosen().terminal, 2);
        card.step(1);
        card.step(1);
        assert_eq!(card.chosen().terminal, 1);
        card.step(-1);
        assert_eq!(card.chosen().terminal, 3);
        // From a shell or a page the last conversation is the first of them.
        assert_eq!(Card::open(rows(3), None, CONTROL).unwrap().chosen().terminal, 1);
        // None but the one in front is none to go to.
        assert!(Card::open(rows(1), Some(&one("local", 1)), CONTROL).is_none());
        assert!(Card::open(vec![], None, 0).is_none());
        assert_eq!(Card::open(rows(1), None, 0).unwrap().chosen().terminal, 1);
    }

    #[test]
    fn letting_go_of_what_was_held_goes_there_and_shift_only_goes_back() {
        use desktop::window::modifiers::SHIFT;
        let card = Card::open(rows(3), None, CONTROL | OPTION | SHIFT).unwrap();
        assert!(!card.is_let_go(CONTROL | OPTION) && !card.is_let_go(CONTROL | OPTION | SHIFT));
        assert!(card.is_let_go(CONTROL) && card.is_let_go(SHIFT) && card.is_let_go(0));
        assert!(!card.stays() && !card.in_sight());
        // From a menu nothing is held, and nothing let go of: it stays.
        let mut card = Card::open(rows(3), None, 0).unwrap();
        assert!(card.stays() && card.in_sight() && !card.is_let_go(0) && !card.comes_in_sight());
        // A second press wants to see where it leads.
        card = Card::open(rows(3), None, CONTROL).unwrap();
        card.step(1);
        assert!(card.in_sight());
    }

    #[test]
    fn what_is_told_of_one_meanwhile_is_told_in_its_place() {
        let mut card = Card::open(rows(3), None, 0).unwrap();
        let mut now: Vec<Recent> = rows(3).into_iter().rev().collect();
        assert!(!card.hear(&now));
        now[2].state = State::Waiting;
        now.remove(0);
        assert!(card.hear(&now));
        assert_eq!(card.rows.iter().map(|row| (row.terminal, row.state)).collect::<Vec<_>>(), [(1, State::Waiting), (2, State::Quiet), (3, State::Quiet)]);
    }

    #[test]
    fn the_card_is_within_the_window_with_the_chosen_row_in_sight_and_tells_another_computer() {
        let mut all = rows(8);
        all[1] = recent("workbench", 7, "Mend the parser");
        let mut card = Card::open(all, None, 0).unwrap();
        let told = card.describe((1280, 800), 1., "local");
        assert!(told.starts_with("recents card 400 ") && told.contains(" chosen Chat 1 | orbit\n") && told.contains(" Mend the parser | orbit · workbench\n"), "{told}");
        assert_eq!(told.lines().count(), 9);
        card.step(-1);
        for size in [(300, 220), (300, 40), (2000, 1200)] {
            let (place, places) = card.places(size, 1.);
            assert!(place.x >= 0 && place.x + place.width <= size.0 as i32, "{place:?}");
            assert!(size.1 < 60 || place.y >= 0 && place.y + place.height <= size.1 as i32, "{place:?}");
            let last = *places.last().unwrap();
            let middle = (f64::from(last.x + last.width / 2), f64::from(last.y + last.height / 2));
            assert_eq!(card.row_at(size, 1., middle), Some(7), "{size:?}");
        }
    }

    #[test]
    fn those_gone_to_are_kept_once_each_the_last_one_first() {
        for (computer, id) in [("local", 1), ("workbench", 1), ("local", 2), ("local", 1), ("local", 1)] {
            went_to(computer, id);
        }
        assert_eq!(gone_to(), [one("local", 1), one("local", 2), one("workbench", 1)]);
        (10..200).for_each(|id| went_to("local", id));
        assert_eq!((gone_to().len(), gone_to()[0].1), (KEPT, 199));
    }
}
