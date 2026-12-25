//! The card that connects a phone, alike on every system: the code the phone
//! scans and the steps to it; then the digits that both show, and which of
//! the other computers the phone gets with this one. Once the phone is there
//! the card goes, and the phone stands on the map.
//!
//! It asks nobody and does nothing: whoever opened it tells it how far things
//! are (`Step`), and hears what the person wants (`Act`).

use super::{
    map::glimpse::{Glimpse, Shown, Tie},
    phone, qr, wrap,
};
use crate::app::{
    card::{Paint, tint},
    glyphs::Style,
    look::{self, Kind as Face, State},
    picker,
    renderer::Align,
    sidebar::Rect,
    text_field::visible,
    theme::Theme,
};
use desktop::window::{Key, Mouse, MouseKind, Pointer};
use std::fmt::Write as _;

/// How a phone is let in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Door {
    /// A person sees the same digits on both.
    Digits,
    /// The phone knows the password of the account here.
    Password,
}

/// A code to be scanned.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Code {
    /// What is in it, for one who copies it to the phone.
    pub text: String,
    pub code: qr::Code,
    /// The ways the phone can come by, and the one this code is for.
    pub ways: Vec<String>,
    pub way: usize,
}

impl Code {
    /// The way it is for.
    fn name(&self) -> &str {
        self.ways.get(self.way).map_or("", String::as_str)
    }
}

/// How far it is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    /// The code is being made.
    Making,
    Scan(Box<Code>),
    /// A phone scanned it and shows these digits.
    Compare { digits: String, phone: Shown },
    /// They are the same, and the phone is let in.
    Joining { digits: String, phone: Shown },
    /// It could not be: what it is about, why, and what there is to do about
    /// it here, if anything.
    Failed { title: String, why: String, then: Option<Then> },
}

/// What can be done where no phone could be connected.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Then {
    /// The same once more, with another code.
    Again,
    /// Phones may connect here from now on.
    TurnOn,
}

impl Then {
    fn words(self) -> &'static str {
        match self {
            Self::Again => "Try Again",
            Self::TurnOn => "Turn On",
        }
    }
}

/// What can be pressed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spot {
    Way,
    Copy,
    /// The tick for the other computers, and the button that shows them one
    /// by one, with a tick each.
    Also,
    Choose,
    One(usize),
    Cancel,
    Main,
}

/// What the person wants.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Act {
    Stay,
    Close,
    /// What there is to do about it: once more, or turned on first.
    Then(Then),
    /// Another way: the menu of them hangs under this.
    Ways(Rect),
    Copy(String),
    /// The digits are the same.
    Match,
}

/// Which of the other computers the phone gets.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Also {
    /// Every one, also one that is added later.
    All,
    Some(Vec<String>),
}

#[derive(Debug)]
pub struct Connect {
    pub door: Door,
    pub step: Step,
    /// This computer, as it is shown over the phone.
    here: Shown,
    /// The other computers, and whether the phone gets them.
    others: Vec<(Shown, bool)>,
    /// They are shown one by one.
    choosing: bool,
    copied: bool,
    focus: Option<Spot>,
    hover: Option<Spot>,
    held: Option<Spot>,
}

/// Has the other computers stand there one by one.
const CHOOSE: &str = "Choose…";

/// Sizes, in points.
const PAD: f64 = 22.;
const TOP: f64 = 56.;
const FOOT: f64 = 18.;
const BUTTON: f64 = 28.;
/// The code, and in its place the two that are to be connected.
const PLATE: f64 = 200.;
const LINE: f64 = 18.;
/// The round number before a step.
const NUMBER: f64 = 22.;
/// A digit's tile, what parts it from the next, and the three from the
/// three.
const DIGIT: (f64, f64) = (36., 46.);
const DIGIT_GAP: f64 = 5.;
const DIGITS_GAP: f64 = 16.;
/// A computer to tick, at least so wide.
const ONE: (f64, f64) = (120., 28.);
/// Under the steps, the way the phone comes by: the room over what is said of
/// it, that and the room to the way, and from there to its words.
const WAY: (f64, f64, f64) = (14., 18., 6.);

struct Laid {
    card: Rect,
    title: Rect,
    /// The white plate that has the code in its middle, and how large a
    /// module of that is; none where the window has no room for one that a
    /// camera can read.
    code: Option<(Rect, i32)>,
    /// Where the code will be, or was.
    plate: Option<Rect>,
    glimpse: Option<Rect>,
    /// The steps: a number, and the lines of its words.
    steps: Vec<(Rect, Vec<(String, Rect)>)>,
    /// The words that stand alone: how large, and whether they are quiet.
    says: Vec<(String, Rect, Style, bool)>,
    digits: Vec<(char, Rect)>,
    /// What stands over the choice of the way, and the way alone where there
    /// is only one.
    way: Option<(Rect, Option<Rect>)>,
    spots: Vec<(Spot, Rect)>,
}

impl Laid {
    fn rect(&self, spot: Spot) -> Option<Rect> {
        self.spots.iter().find(|(one, _)| *one == spot).map(|(_, r)| *r)
    }

    fn at(&self, x: f64, y: f64) -> Option<Spot> {
        self.spots.iter().find(|(_, r)| r.contains(x, y)).map(|(spot, _)| *spot)
    }
}

impl Connect {
    /// `others` are the computers a phone can have besides `here`.
    pub fn new(door: Door, here: Shown, others: Vec<Shown>) -> Self {
        let others = others.into_iter().map(|other| (other, true)).collect();
        Self { door, step: Step::Making, here, others, choosing: false, copied: false, focus: None, hover: None, held: None }
    }

    /// The computers as they are known now: a new one is ticked, and the
    /// others stay as they were.
    pub fn knows(&mut self, here: Shown, others: Vec<Shown>) {
        self.here = here;
        let before = std::mem::take(&mut self.others);
        let ticked = |other: &Shown| before.iter().find(|(one, _)| one.name == other.name).is_none_or(|(_, on)| *on);
        self.others = others.into_iter().map(|other| (ticked(&other), other)).map(|(on, other)| (other, on)).collect();
    }

    /// How far it is now, and whether that is another than before. What can
    /// be pressed is another then.
    pub fn comes(&mut self, step: Step) -> bool {
        if step == self.step {
            return false;
        }
        if std::mem::discriminant(&step) != std::mem::discriminant(&self.step) {
            (self.focus, self.held) = (None, None);
        }
        self.copied = false;
        self.step = step;
        true
    }

    /// The ways a phone can come by, and the one the code is for.
    pub fn ways(&self) -> Vec<(String, bool)> {
        let Step::Scan(code) = &self.step else { return Vec::new() };
        code.ways.iter().enumerate().map(|(at, way)| (way.clone(), at == code.way)).collect()
    }

    /// The code was copied: its button says so.
    pub fn copied(&mut self) {
        self.copied = true;
    }

    /// Which other computers the phone gets, as it was left ticked: nothing
    /// is said of them where there are none, or where nobody was asked.
    pub fn also(&self) -> Option<Also> {
        if self.others.is_empty() || self.door == Door::Password {
            return None;
        }
        let ticked = self.others.iter().filter(|(_, on)| *on).map(|(other, _)| other.name.clone());
        Some(if self.ticked() == self.others.len() { Also::All } else { Also::Some(ticked.collect()) })
    }

    fn ticked(&self) -> usize {
        self.others.iter().filter(|(_, on)| *on).count()
    }

    fn title(&self) -> &str {
        match &self.step {
            Step::Failed { title, .. } => title,
            _ => "Connect a Phone",
        }
    }

    fn steps(&self) -> [&'static str; 3] {
        [
            "Open Moonship on your phone.",
            "Choose Scan a Code, and point the phone here.",
            match self.door {
                Door::Digits => "Compare the digits that both show then.",
                Door::Password if cfg!(target_os = "macos") => "Enter your password for this Mac, once.",
                Door::Password => "Enter your password for this computer, once.",
            },
        ]
    }

    /// The tick's words: which of the others are meant with it.
    fn also_words(&self) -> String {
        match (self.others.as_slice(), self.ticked()) {
            ([(only, _)], _) => format!("Also {}", only.name),
            (all, on) if on == 0 || on == all.len() => format!("Also my {} other computers", all.len()),
            (all, on) => format!("Also {on} of my {} other computers", all.len()),
        }
    }

    /// The two that are to be connected, and the others that come along.
    fn glimpse(&self, phone: &Shown) -> Glimpse {
        let others = self.others.iter().filter(|(_, on)| *on).map(|(other, _)| (other.clone(), Tie::New));
        Glimpse { phone: phone.clone(), computers: std::iter::once((self.here.clone(), Tie::New)).chain(others).collect() }
    }

    fn lay_out(&self, size: (usize, usize), scale: f64) -> Laid {
        let px = |points: f64| (points * scale).round() as i32;
        let place = picker::place(size, scale, 0);
        let (x, inner) = (place.x + px(PAD), place.width - 2 * px(PAD));
        let beside = inner >= px(440.);
        let most = size.1 as i32 - 2 * px(8.);
        let fixed = px(TOP + 16. + BUTTON + FOOT);
        let column = if beside { inner - px(PLATE + 24.) } else { inner };
        let points = |pixels: i32| f64::from(pixels) / scale;
        let mut laid = Laid { card: Rect::default(), title: Rect::default(), code: None, plate: None, glimpse: None, steps: vec![], says: vec![], digits: vec![], way: None, spots: vec![] };

        // The words' column first, from its own top on; it is moved to its
        // place after. How much of it the computers to tick take.
        let (mut y, mut list) = (0, 0);
        match &self.step {
            Step::Making | Step::Scan(_) => {
                for words in self.steps() {
                    let number = Rect { x: 0, y, width: px(NUMBER), height: px(NUMBER) };
                    let left = px(NUMBER + 10.);
                    let lines = wrap(words, Style::Entry, points(column - left));
                    let top = y + px((NUMBER - LINE) / 2.);
                    let lines: Vec<(String, Rect)> = lines.into_iter().enumerate().map(|(n, line)| (line, Rect { x: left, y: top + px(LINE) * n as i32, width: column - left, height: px(LINE) })).collect();
                    y = (top + px(LINE) * lines.len() as i32).max(y + px(NUMBER)) + px(8.);
                    laid.steps.push((number, lines));
                }
                y -= px(8.);
                let takes = |way: &str| phone::line(way).map(|line| wrap(&line, Style::Message, points(column))).unwrap_or_default();
                if self.step == Step::Making {
                    // It has its place before it is known.
                    y += px(WAY.0) + px(WAY.1) + px(BUTTON) + px(WAY.2) + px(16.) * takes(phone::WAYS[0]).len() as i32;
                } else if let Step::Scan(code) = &self.step
                    && let Some(way) = code.ways.get(code.way)
                {
                    y += px(WAY.0);
                    let caption = Rect { x: 0, y, width: column, height: px(14.) };
                    y += px(WAY.1);
                    let name = if code.ways.len() > 1 {
                        let wide = look::select_wide(way, scale).min(column);
                        laid.spots.push((Spot::Way, Rect { x: 0, y, width: wide, height: px(BUTTON) }));
                        y += px(BUTTON);
                        None
                    } else {
                        y += px(BUTTON);
                        Some(Rect { x: 0, y: y - px(BUTTON), width: column, height: px(BUTTON) })
                    };
                    laid.way = Some((caption, name));
                    y += px(WAY.2);
                    for line in takes(way) {
                        laid.says.push((line, Rect { x: 0, y, width: column, height: px(16.) }, Style::Message, true));
                        y += px(16.);
                    }
                }
            }
            Step::Compare { digits, phone } | Step::Joining { digits, phone } => {
                let name = if phone.name.is_empty() { "your phone" } else { phone.name.as_str() };
                for line in wrap(&format!("Does {name} show the same digits?"), Style::Headline, points(column)) {
                    laid.says.push((line, Rect { x: 0, y, width: column, height: px(20.) }, Style::Headline, false));
                    y += px(20.);
                }
                y += px(12.);
                let (wide, high) = (px(DIGIT.0), px(DIGIT.1));
                let mut at = 0;
                for (n, digit) in digits.chars().filter(|digit| !digit.is_whitespace()).enumerate() {
                    if n > 0 {
                        at += px(if n == 3 { DIGITS_GAP } else { DIGIT_GAP });
                    }
                    laid.digits.push((digit, Rect { x: at, y, width: wide, height: high }));
                    at += wide;
                }
                y += high + px(10.);
                for line in wrap("Only a phone of your own: it works here as you do.", Style::Message, points(column)) {
                    laid.says.push((line, Rect { x: 0, y, width: column, height: px(16.) }, Style::Message, true));
                    y += px(16.);
                }
                if !self.others.is_empty() {
                    y += px(12.);
                    // Once they stand there one by one, nothing is left to ask for.
                    let choose = if self.others.len() > 1 && !self.choosing { look::small_wide(CHOOSE, scale) + px(8.) } else { 0 };
                    let words = px(24.) + (Style::Quiet.wide(&self.also_words()) * scale).ceil() as i32 + px(4.);
                    let words = words.min(column - choose);
                    laid.spots.push((Spot::Also, Rect { x: 0, y, width: words, height: px(24.) }));
                    if choose > 0 {
                        laid.spots.push((Spot::Choose, Rect { x: words + px(8.), y, width: choose - px(8.), height: px(24.) }));
                    }
                    y += px(24.);
                    if self.choosing {
                        // Under the tick that is for all of them, a step in.
                        // A name is cut only where the window is too low for
                        // the whole ones.
                        let (left, high, count) = (px(24.), px(ONE.1), self.others.len() as i32);
                        let longest = self.others.iter().map(|(other, _)| Style::Quiet.wide(&visible(&other.name)) + 36.).fold(ONE.0, f64::max);
                        let across = |wide: f64| ((column - left) / px(wide)).max(1);
                        let takes = |across: i32| px(4.) + (count + across - 1) / across * high;
                        let across = if y + takes(across(longest)) <= most - fixed { across(longest) } else { across(ONE.0) };
                        let wide = (column - left) / across;
                        let cell = |n: i32| Rect { x: left + n % across * wide, y: y + px(4.) + n / across * high, width: wide - px(8.), height: high };
                        laid.spots.extend((0..count).map(|n| (Spot::One(n as usize), cell(n))));
                        list = takes(across);
                        y += list;
                    }
                }
            }
            Step::Failed { why, .. } => {
                for line in wrap(why, Style::Entry, points(inner)) {
                    laid.says.push((line, Rect { x: 0, y, width: inner, height: px(LINE) }, Style::Entry, true));
                    y += px(LINE);
                }
            }
        }
        let words = y;

        // The code, as large as a camera wants it and the window has room
        // for; and in its place the two that are to be connected.
        let picture = !matches!(self.step, Step::Failed { .. });
        let compares = matches!(self.step, Step::Compare { .. } | Step::Joining { .. });
        let room = most - fixed - if beside { 0 } else { words + px(16.) };
        let side = px(PLATE).min(room).min(inner);
        let code = match &self.step {
            Step::Scan(code) => {
                let unit = (side / (code.code.side as i32 + 8)).min(px(4.));
                (unit >= 2.max(px(1.5))).then_some(unit)
            }
            _ => None,
        };
        // What is known only as it is scanned has its place from the start.
        let shows = picture && side >= px(120.) && (beside || !compares) && (code.is_some() || !matches!(self.step, Step::Scan(_)));
        let plate = shows.then_some(side);
        let body = |words: i32| match plate {
            Some(side) if beside => side.max(words),
            Some(side) => side + px(16.) + words,
            None => words,
        };
        let height = (fixed + body(words)).min(most);
        // The card stands where it would without the list: it grows down.
        let without = picker::place(size, scale, (fixed + body(words - list)).min(most));
        let card = Rect { y: without.y.min(size.1 as i32 - px(8.) - height).max(px(8.)), height, ..without };
        laid.card = card;
        laid.title = Rect { x, y: card.y + px(18.), width: inner, height: px(24.) };
        let top = card.y + px(TOP);
        let (left, from) = match plate {
            Some(side) => {
                let r = Rect { x: if beside { x } else { x + (inner - side) / 2 }, y: top, width: side, height: side };
                match (code, compares) {
                    (Some(unit), _) => laid.code = Some((r, unit)),
                    (None, true) => laid.glimpse = Some(r),
                    (None, false) => laid.plate = Some(r),
                }
                if beside { (x + px(PLATE + 24.), top) } else { (x, top + side + px(16.)) }
            }
            None => (if beside && picture { x + px(PLATE + 24.) } else { x }, top),
        };
        let place = |r: &mut Rect| (r.x, r.y) = (r.x + left, r.y + from);
        for (number, lines) in &mut laid.steps {
            place(number);
            lines.iter_mut().for_each(|(_, r)| place(r));
        }
        laid.says.iter_mut().for_each(|(_, r, ..)| place(r));
        laid.digits.iter_mut().for_each(|(_, r)| place(r));
        laid.spots.iter_mut().for_each(|(_, r)| place(r));
        if let Some((caption, name)) = &mut laid.way {
            place(caption);
            name.iter_mut().for_each(place);
        }

        // The answers at the card's end, the one it is for last.
        let bottom = card.y + card.height - px(FOOT + BUTTON);
        let button = |words: &str, right: i32| {
            let wide = look::button_wide(words, false, scale).max(px(72.));
            Rect { x: right - wide, y: bottom, width: wide, height: px(BUTTON) }
        };
        let mut right = x + inner;
        if let Some((words, _)) = self.main() {
            let r = button(words, right);
            laid.spots.push((Spot::Main, r));
            right = r.x - px(8.);
        }
        if let Some(words) = self.leaves() {
            laid.spots.push((Spot::Cancel, button(words, right)));
        }
        if matches!(self.step, Step::Scan(_)) {
            let wide = look::button_wide(self.copy_words(), false, scale);
            laid.spots.push((Spot::Copy, Rect { x, y: bottom, width: wide, height: px(BUTTON) }));
        }
        laid
    }

    fn copy_words(&self) -> &'static str {
        if self.copied { "Copied" } else { "Copy Code" }
    }

    /// The answer the card is for now, and whether it can be given.
    fn main(&self) -> Option<(&'static str, bool)> {
        match (&self.step, self.door) {
            (Step::Making | Step::Scan(_), Door::Password) => Some(("Done", true)),
            (Step::Making | Step::Scan(_), Door::Digits) => None,
            (Step::Compare { .. }, _) => Some(("They Match", true)),
            (Step::Joining { .. }, _) => Some(("Connecting…", false)),
            (Step::Failed { then, .. }, _) => then.map(|then| (then.words(), true)),
        }
    }

    /// What leaves the card: nothing beside a Done that does.
    fn leaves(&self) -> Option<&'static str> {
        match (&self.step, self.door) {
            (Step::Failed { then: None, .. }, _) => Some("Close"),
            (Step::Making | Step::Scan(_), Door::Password) => None,
            _ => Some("Cancel"),
        }
    }

    fn press(&mut self, spot: Spot, laid: &Laid) -> Act {
        match spot {
            Spot::Way => laid.rect(spot).map_or(Act::Stay, Act::Ways),
            Spot::Copy => match &self.step {
                Step::Scan(code) => Act::Copy(code.text.clone()),
                _ => Act::Stay,
            },
            Spot::Also | Spot::Choose | Spot::One(_) if !matches!(self.step, Step::Compare { .. }) => Act::Stay,
            Spot::Also => {
                // Some of them ticked: all of them, as the tick says.
                let on = self.ticked() < self.others.len();
                self.others.iter_mut().for_each(|(_, ticked)| *ticked = on);
                Act::Stay
            }
            Spot::Choose => {
                self.choosing = true;
                // Who came with the keys goes on with the first of them.
                self.focus = self.focus.map(|_| Spot::One(0));
                Act::Stay
            }
            Spot::One(n) => {
                if let Some((_, ticked)) = self.others.get_mut(n) {
                    *ticked = !*ticked;
                }
                Act::Stay
            }
            Spot::Cancel => Act::Close,
            Spot::Main => match (&self.step, self.door) {
                (Step::Compare { .. }, _) => Act::Match,
                (Step::Joining { .. }, _) => Act::Stay,
                (Step::Failed { then, .. }, _) => then.map_or(Act::Stay, Act::Then),
                (_, Door::Password) => Act::Close,
                (_, Door::Digits) => Act::Stay,
            },
        }
    }

    /// The parts Tab goes through, as they stand.
    fn order(&self, laid: &Laid) -> Vec<Spot> {
        let mut spots: Vec<(Spot, Rect)> = laid.spots.clone();
        // From the top to the foot, and along a line.
        spots.sort_by_key(|(spot, r)| (matches!(spot, Spot::Copy | Spot::Cancel | Spot::Main), r.y, r.x));
        spots.into_iter().map(|(spot, _)| spot).collect()
    }

    pub fn mouse(&mut self, mouse: &Mouse, size: (usize, usize), scale: f64) -> Act {
        let laid = self.lay_out(size, scale);
        let spot = laid.at(mouse.x, mouse.y);
        match mouse.kind {
            MouseKind::Moved => {
                desktop::window::set_pointer(if spot.is_some() { Pointer::Link } else { Pointer::Arrow });
                self.hover = spot;
                Act::Stay
            }
            MouseKind::Down if mouse.button == 0 => {
                if !laid.card.contains(mouse.x, mouse.y) {
                    // A press beside the card gives no phone up that is
                    // waiting for an answer.
                    return if matches!(self.step, Step::Compare { .. } | Step::Joining { .. }) { Act::Stay } else { Act::Close };
                }
                self.focus = None;
                // A menu opens on the press, as everywhere.
                if spot == Some(Spot::Way) {
                    return self.press(Spot::Way, &laid);
                }
                self.held = spot;
                Act::Stay
            }
            MouseKind::Up if mouse.button == 0 => match self.held.take().filter(|held| Some(*held) == spot) {
                Some(spot) => self.press(spot, &laid),
                None => Act::Stay,
            },
            _ => Act::Stay,
        }
    }

    pub fn leave(&mut self) {
        self.hover = None;
    }

    /// A key while the card is open.
    pub fn key(&mut self, key: &Key, size: (usize, usize), scale: f64) -> Act {
        let laid = self.lay_out(size, scale);
        match key.code {
            0x35 => Act::Close,
            0x30 => {
                let order = self.order(&laid);
                let back = key.modifiers & desktop::window::modifiers::SHIFT != 0;
                let at = self.focus.and_then(|spot| order.iter().position(|one| *one == spot));
                self.focus = match (at, back) {
                    (None, false) => order.first(),
                    (None, true) => order.last(),
                    (Some(at), false) => order.get(at + 1).or(order.first()),
                    (Some(at), true) => order.get(at.wrapping_sub(1)).or(order.last()),
                }
                .copied();
                Act::Stay
            }
            0x31 | 0x24 | 0x4c if key.repeat => Act::Stay,
            0x31 => self.focus.map_or(Act::Stay, |spot| self.press(spot, &laid)),
            0x24 | 0x4c => match (self.focus, &self.step) {
                (Some(spot), _) => self.press(spot, &laid),
                // The question comes by itself: a Return that was meant for
                // something else lets no phone in.
                (None, Step::Compare { .. }) => Act::Stay,
                (None, _) if laid.rect(Spot::Main).is_some() => self.press(Spot::Main, &laid),
                (None, _) => Act::Stay,
            },
            _ => Act::Stay,
        }
    }

    /// What is in the code, for the shortcut that copies.
    pub fn text(&self) -> Option<&str> {
        if let Step::Scan(code) = &self.step { Some(&code.text) } else { None }
    }

    pub fn draw(&self, size: (usize, usize), scale: f64, theme: &Theme, p: &mut Paint<'_, '_>) {
        let c = &theme.chrome;
        let laid = self.lay_out(size, scale);
        p.text(laid.title, self.title(), Style::Dialog, Align::Start, c.label);
        if let (Some((square, unit)), Step::Scan(code)) = (laid.code, &self.step) {
            draw_code(p, &code.code, square, unit);
        }
        if let Some(r) = laid.plate {
            p.fill(r, 6., tint(c.label, 0x0c));
        }
        if let (Some(r), Step::Compare { phone, .. } | Step::Joining { phone, .. }) = (laid.glimpse, &self.step) {
            self.glimpse(phone).draw(p, r, theme);
        }
        for (n, (number, lines)) in laid.steps.iter().enumerate() {
            p.fill(*number, NUMBER / 2., tint(c.label, 0x14));
            p.text(*number, &(n + 1).to_string(), Style::Section, Align::Center, c.label);
            for (line, r) in lines {
                p.text(*r, line, Style::Entry, Align::Start, c.label);
            }
        }
        for (line, r, style, quiet) in &laid.says {
            p.text(*r, line, *style, Align::Start, if *quiet { c.secondary } else { c.label });
        }
        for (digit, r) in &laid.digits {
            p.fill(*r, 8., tint(c.label, 0x10));
            p.text(*r, &digit.to_string(), Style::Display, Align::Center, c.label);
        }
        let state = |spot: Spot, off: bool| State { hover: self.hover == Some(spot), pressed: self.held == Some(spot), off, focus: self.focus == Some(spot) };
        if let (Some((caption, name)), Step::Scan(code)) = (&laid.way, &self.step) {
            p.text(*caption, &way_caption(), Style::Caption, Align::Start, c.secondary);
            let way = code.name();
            if let Some(r) = name {
                p.text(*r, way, Style::Tab, Align::Start, c.label);
            }
            if let Some(r) = laid.rect(Spot::Way) {
                look::select(p, r, way, state(Spot::Way, false), theme);
            }
        }
        let joining = matches!(self.step, Step::Joining { .. });
        let tick = |p: &mut Paint<'_, '_>, r: Rect, words: &str, on: bool, part: bool, spot: Spot| {
            let side = p.px(16.);
            let square = Rect { x: r.x, y: r.y + (r.height - side) / 2, width: side, height: side };
            if part {
                look::check_part(p, square, state(spot, joining), theme);
            } else {
                look::check(p, square, on, state(spot, joining), theme);
            }
            p.text(Rect { x: r.x + p.px(24.), width: r.width - p.px(24.), ..r }, words, Style::Quiet, Align::Start, look::ink(c.label, joining, theme));
        };
        for (spot, r) in &laid.spots {
            match spot {
                Spot::Way => {}
                Spot::Also => tick(p, *r, &self.also_words(), self.ticked() > 0, (1..self.others.len()).contains(&self.ticked()), *spot),
                Spot::One(n) => tick(p, *r, &visible(&self.others[*n].0.name), self.others[*n].1, false, *spot),
                Spot::Choose => look::small(p, *r, CHOOSE, state(*spot, joining), theme),
                Spot::Copy => look::button(p, *r, self.copy_words(), None, Face::Plain, state(*spot, false), theme),
                Spot::Cancel => look::button(p, *r, self.leaves().unwrap_or_default(), None, Face::Plain, state(*spot, false), theme),
                Spot::Main => {
                    if let Some((words, on)) = self.main() {
                        look::button(p, *r, words, None, Face::Main, state(*spot, !on), theme);
                    }
                }
            }
        }
    }

    /// Where the card is, for what lies under it.
    pub fn card(&self, size: (usize, usize), scale: f64) -> Rect {
        self.lay_out(size, scale).card
    }

    /// The card as the window's tests read it, and whoever cannot see it.
    pub fn describe(&self, size: (usize, usize), scale: f64) -> String {
        let laid = self.lay_out(size, scale);
        let word = match self.step {
            Step::Making => "phone making",
            Step::Scan(_) => "phone",
            Step::Compare { .. } => "phone compare",
            Step::Joining { .. } => "phone joining",
            Step::Failed { .. } => "phone-help",
        };
        let mut text = format!("computers card {} {word}\n", laid.card);
        let said: Vec<&str> = laid.steps.iter().flat_map(|(_, lines)| lines).map(|(line, _)| line.as_str()).chain(laid.says.iter().map(|(line, ..)| line.as_str())).collect();
        let _ = writeln!(text, "computers-says {} {} | {}", laid.card, self.title(), said.join(" "));
        if let Some((r, _)) = laid.code {
            let _ = writeln!(text, "computers-code {r}");
        }
        if let (Some(r), Step::Compare { phone, .. } | Step::Joining { phone, .. }) = (laid.glimpse, &self.step) {
            text.push_str(&self.glimpse(phone).describe(r, scale));
        }
        if let (Some((_, first)), Some((_, last))) = (laid.digits.first(), laid.digits.last()) {
            let r = Rect { width: last.x + last.width - first.x, ..*first };
            let _ = writeln!(text, "computers-digits {r} {}", laid.digits.iter().map(|(digit, _)| *digit).collect::<String>());
        }
        if let (Some((_, Some(r))), Step::Scan(code)) = (&laid.way, &self.step) {
            let _ = writeln!(text, "computers-way network {r} {}", code.name());
        }
        for (spot, r) in &laid.spots {
            let focus = if self.focus == Some(*spot) { " focus" } else { "" };
            let _ = match spot {
                Spot::Way => writeln!(text, "computers-network {r}{focus} {}", if let Step::Scan(code) = &self.step { code.name() } else { "" }),
                Spot::Copy => writeln!(text, "computers-copy {r}{focus} {}", self.copy_words()),
                Spot::Also => writeln!(text, "computers-also {r}{focus} {} | {}", self.ticked(), self.also_words()),
                Spot::Choose => writeln!(text, "computers-choose {r}{focus} {CHOOSE}"),
                Spot::One(n) => writeln!(text, "computers-one {r}{focus} {} {}", if self.others[*n].1 { "on" } else { "off" }, visible(&self.others[*n].0.name)),
                Spot::Cancel => writeln!(text, "computers-cancel {r}{focus} {}", self.leaves().unwrap_or_default()),
                Spot::Main => writeln!(text, "computers-main {r}{focus}{} {}", if self.main().is_some_and(|(_, on)| on) { "" } else { " off" }, self.main().map_or("", |(words, _)| words)),
            };
        }
        text
    }
}

/// What stands over the way a phone reaches this computer.
fn way_caption() -> String {
    // Nothing is in capitals but a key cap.
    format!("The phone reaches {} over", crate::network::picture::this())
}

/// Dark runs of modules on white, whatever the theme: as a phone's camera
/// reads them best.
fn draw_code(p: &mut Paint<'_, '_>, code: &qr::Code, square: Rect, unit: i32) {
    p.fill(square, 6., [255; 4]);
    let edge = (square.width - code.side as i32 * unit) / 2;
    for (y, row) in code.modules.chunks_exact(code.side).enumerate() {
        let mut x = 0;
        while x < row.len() {
            if !row[x] {
                x += 1;
                continue;
            }
            let start = x;
            while x < row.len() && row[x] {
                x += 1;
            }
            let run = Rect { x: square.x + edge + start as i32 * unit, y: square.y + edge + y as i32 * unit, width: (x - start) as i32 * unit, height: unit };
            p.fill(run, 0., [0, 0, 0, 255]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::network::picture::Kind;

    fn phone() -> Shown {
        Shown { kind: Kind::Phone, name: "iPhone 17 Pro".into() }
    }

    fn card(door: Door, others: usize) -> Connect {
        let names = ["studio", "mac-mini", "pc", "build-01", "thinkpad", "render-farm-frankfurt", "nas", "atölye"];
        Connect::new(door, Shown { kind: Kind::Laptop, name: "MacBook Pro".into() }, names[..others].iter().map(|name| Shown { kind: Kind::Desktop, name: (*name).into() }).collect())
    }

    fn scan(ways: usize) -> Step {
        let text = "x".repeat(240);
        Step::Scan(Box::new(Code { code: qr::Code::encode(text.as_bytes()).unwrap(), text, ways: phone::WAYS[..ways].iter().map(|way| (*way).to_owned()).collect(), way: 0 }))
    }

    fn failed(then: Option<Then>) -> Step {
        Step::Failed { title: "Connect to a network".into(), why: "Join the network your phone is on, or Tailscale, then try again.".into(), then }
    }

    fn compare() -> Step {
        Step::Compare { digits: "482913".into(), phone: phone() }
    }

    fn key(code: u16) -> Key {
        Key { kind: Some(desktop::window::KeyKind::Down), code, ..Key::default() }
    }

    const WINDOW: (usize, usize) = (2560, 1720);

    #[test]
    fn everything_is_in_the_card_and_nothing_lies_on_another() {
        for (size, scale) in [((1280, 860), 1.), ((1856, 1247), 1.45), (WINDOW, 2.), ((960, 1720), 2.), ((720, 1400), 2.), ((1520, 900), 2.)] {
            for step in [Step::Making, scan(1), scan(3), compare(), Step::Joining { digits: "482913".into(), phone: phone() }, failed(Some(Then::Again)), failed(None)] {
                for (door, others) in [(Door::Digits, 0), (Door::Digits, 1), (Door::Digits, 8), (Door::Password, 3)] {
                    let mut card = card(door, others);
                    card.choosing = others > 4;
                    card.comes(step.clone());
                    let laid = card.lay_out(size, scale);
                    let within = |r: Rect| r.x >= laid.card.x && r.y >= laid.card.y && r.x + r.width <= laid.card.x + laid.card.width && r.y + r.height <= laid.card.y + laid.card.height;
                    let mut all: Vec<Rect> = laid.spots.iter().map(|(_, r)| *r).collect();
                    all.extend(laid.digits.iter().map(|(_, r)| *r));
                    all.extend(laid.says.iter().map(|(_, r, ..)| *r));
                    all.extend(laid.steps.iter().flat_map(|(number, lines)| [*number].into_iter().chain(lines.iter().map(|(_, r)| *r))));
                    all.extend(laid.code.map(|(r, _)| r).into_iter().chain(laid.plate).chain(laid.glimpse));
                    assert!(laid.card.y >= 0 && laid.card.y + laid.card.height <= size.1 as i32);
                    // A very low window has the answers for all that.
                    if laid.card.height < size.1 as i32 - (17. * scale) as i32 {
                        for (n, r) in all.iter().enumerate() {
                            assert!(within(*r), "{:?} {others} at {size:?}: {r:?} in {:?}", card.step, laid.card);
                            for other in &all[n + 1..] {
                                let apart = r.x + r.width <= other.x || other.x + other.width <= r.x || r.y + r.height <= other.y || other.y + other.height <= r.y;
                                assert!(apart, "{:?} {others} at {size:?}: {r:?} {other:?}", card.step);
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn nothing_of_the_card_moves_as_it_goes_on() {
        // The code comes to where its plate is, also in a narrow window.
        for size in [WINDOW, (960, 1720)] {
            for ways in [1, 3] {
                let mut card = card(Door::Digits, 3);
                let making = card.lay_out(size, 2.);
                card.comes(scan(ways));
                let shows = card.lay_out(size, 2.);
                assert_eq!((shows.card, shows.code.map(|(r, _)| r)), (making.card, making.plate), "{ways} at {size:?}");
            }
        }
        let mut card = card(Door::Digits, 8);
        let making = card.card(WINDOW, 2.);
        card.comes(compare());
        assert_eq!(card.card(WINDOW, 2.), making);
        // Many to choose from make it longer, and nothing else.
        let before = card.lay_out(WINDOW, 2.);
        card.press(Spot::Choose, &before);
        let after = card.lay_out(WINDOW, 2.);
        assert!(after.card.height > before.card.height && after.card.y == before.card.y);
        assert_eq!((after.rect(Spot::Also), after.rect(Spot::Choose)), (before.rect(Spot::Also), None));
        // They stand under the tick that is for all of them.
        let also = after.rect(Spot::Also).unwrap();
        assert!((0..8).all(|n| after.rect(Spot::One(n)).is_some_and(|r| r.x > also.x && r.y >= also.y + also.height)));
    }

    #[test]
    fn a_return_that_was_meant_for_something_else_lets_no_phone_in() {
        let mut card = card(Door::Digits, 3);
        card.comes(compare());
        assert_eq!(card.key(&key(0x24), WINDOW, 2.), Act::Stay);
        // One who goes to the answer means it.
        for _ in 0..8 {
            if card.focus == Some(Spot::Main) {
                break;
            }
            assert_eq!(card.key(&key(0x30), WINDOW, 2.), Act::Stay);
        }
        assert_eq!(card.focus, Some(Spot::Main));
        assert_eq!(card.key(&key(0x24), WINDOW, 2.), Act::Match);
        // While the phone is let in there is nothing to press but Cancel.
        card.comes(Step::Joining { digits: "482913".into(), phone: phone() });
        assert_eq!((card.focus, card.key(&key(0x24), WINDOW, 2.)), (None, Act::Stay));
        assert_eq!(card.key(&key(0x35), WINDOW, 2.), Act::Close);
    }

    #[test]
    fn the_tick_is_for_all_and_each_can_be_chosen() {
        let mut card = card(Door::Digits, 3);
        card.comes(compare());
        assert_eq!((card.also(), card.also_words()), (Some(Also::All), "Also my 3 other computers".into()));
        let laid = card.lay_out(WINDOW, 2.);
        card.press(Spot::One(1), &laid);
        assert_eq!((card.also(), card.also_words()), (Some(Also::Some(vec!["studio".into(), "pc".into()])), "Also 2 of my 3 other computers".into()));
        card.press(Spot::Also, &laid);
        assert_eq!(card.also(), Some(Also::All), "one press on the tick of some has all");
        card.press(Spot::Also, &laid);
        assert_eq!((card.also(), card.also_words()), (Some(Also::Some(vec![])), "Also my 3 other computers".into()));
        // Of one other there is nothing to choose.
        let mut card = self::card(Door::Digits, 1);
        card.comes(compare());
        let laid = card.lay_out(WINDOW, 2.);
        assert_eq!((laid.rect(Spot::Choose), card.also_words()), (None, "Also studio".into()));
        // One that was added meanwhile comes ticked, the others stay as left.
        card.press(Spot::Also, &laid);
        let shown = |name: &str| Shown { kind: Kind::Desktop, name: name.into() };
        card.knows(shown("MacBook Pro"), vec![shown("studio"), shown("pc")]);
        assert_eq!(card.also(), Some(Also::Some(vec!["pc".into()])));
        // Nothing is said of others where there are none.
        assert_eq!(self::card(Door::Digits, 0).also(), None);
    }

    #[test]
    fn a_press_beside_the_card_gives_no_waiting_phone_up() {
        let beside = Mouse { kind: MouseKind::Down, button: 0, x: 4., y: 4., modifiers: 0, clicks: 1 };
        let mut card = card(Door::Digits, 3);
        card.comes(scan(1));
        assert_eq!(card.mouse(&beside, WINDOW, 2.), Act::Close);
        card.comes(compare());
        assert_eq!(card.mouse(&beside, WINDOW, 2.), Act::Stay);
    }

    #[test]
    fn what_failed_offers_what_can_be_done_about_it_and_no_more() {
        let mut card = card(Door::Digits, 3);
        card.comes(failed(Some(Then::TurnOn)));
        assert_eq!((card.main(), card.leaves()), (Some(("Turn On", true)), Some("Cancel")));
        assert_eq!(card.key(&key(0x24), WINDOW, 2.), Act::Then(Then::TurnOn));
        card.comes(failed(None));
        assert_eq!((card.main(), card.leaves()), (None, Some("Close")));
        assert_eq!(card.key(&key(0x24), WINDOW, 2.), Act::Stay);
        assert_eq!(card.key(&key(0x35), WINDOW, 2.), Act::Close);
    }

    #[test]
    fn a_phone_that_signs_in_with_the_password_is_done_by_hand() {
        let mut card = card(Door::Password, 3);
        card.comes(scan(3));
        let laid = card.lay_out(WINDOW, 2.);
        assert!(laid.rect(Spot::Cancel).is_none() && card.main() == Some(("Done", true)));
        assert!(matches!(card.press(Spot::Way, &laid), Act::Ways(_)));
        assert_eq!(card.key(&key(0x24), WINDOW, 2.), Act::Close);
        let said = card.describe(WINDOW, 2.);
        assert!(said.contains("once.") && !said.contains("SSH") && !said.contains("digits"), "{said}");
    }
}
