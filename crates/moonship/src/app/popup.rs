//! The one menu every menu of the window is drawn as: rows 28 points high
//! with a rounded highlight inside four points of padding, a column for the
//! tick of the one that holds, the name in words only, and at the right
//! its key or a value in dim type, then a chevron to a sub-menu; captions
//! in small dim type; separators that stop short of the edges; rows of two
//! lines for choices that need saying, a command under its name in the
//! type commands are written in.
//! Arrow keys, typing to jump, Return, Esc; a sub-menu opens after a short
//! rest and with the right arrow; a menu never leaves the window.
//!
//! It knows how a menu is laid out, moved in and drawn, not what its rows
//! do: a row chosen is told back as what it was made with.
use super::{
    card::Paint,
    glyphs::Style,
    icons::Icon,
    look::{self, Float},
    renderer::{Align, Mark},
    sidebar::{Rect, page_profile::Sign},
    text_keys,
    theme::{Rgb, Theme, scale},
};
use desktop::window::{Event, KeyKind, MouseKind, modifiers};
use std::time::{Duration, Instant};

/// What choosing a row does, as the window is told it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum What {
    /// A command by its number, as a menu item tells it.
    Command(isize),
    /// The system's Copy and Paste, as the Edit menu's.
    Copy,
    Paste,
}

/// A row of a menu.
#[derive(Clone, Debug, Default)]
pub struct Row {
    pub icon: Option<Icon>,
    /// The icon's own colour, as an agent's mark has.
    pub tint: Option<Rgb>,
    /// The tile of the project it stands for: its letters and its hue.
    pub tile: Option<(String, usize)>,
    /// The mark of the browser's profile it stands for.
    pub sign: Option<Sign>,
    pub title: String,
    /// What it does, under the name, for a choice that needs saying.
    pub line: String,
    /// `line` is a command it runs: written as commands are.
    pub code: bool,
    /// At the right in dim type: its key, or a value.
    pub key: String,
    /// The command of the menu bar whose key that is: the key pressed while
    /// the menu is open is this row's.
    pub command: Option<isize>,
    /// The one of several that holds now.
    pub tick: bool,
    /// What destroys: in red.
    pub danger: bool,
    /// Shown, and not to be chosen now.
    pub off: bool,
    /// The rows of its sub-menu; none for a row that does something.
    pub sub: Vec<Line>,
    pub what: Option<What>,
    /// A second thing the row does, written as a link at its right, as a
    /// note's "Resolve" in the list of notes (0.31).
    pub aside: Option<(String, What)>,
}

impl Row {
    /// Whether its tick stands at its end: a tile or a profile's mark has the
    /// place before its words.
    fn ticks_at_end(&self) -> bool {
        self.tick && (self.tile.is_some() || self.sign.is_some())
    }
}

/// A line of a menu.
#[derive(Clone, Debug)]
pub enum Line {
    Row(Row),
    /// What the rows under it have in common.
    Caption(String),
    Rule,
}

/// The rows of a menu stand `by` numbers on, in another one, and those of its
/// own sub-menus with them.
pub fn moved(lines: &mut [Line], by: isize) {
    for line in lines {
        let Line::Row(row) = line else { continue };
        for what in row.what.iter_mut().chain(row.aside.as_mut().map(|(_, what)| what)) {
            if let What::Command(number) = what {
                *number += by;
            }
        }
        moved(&mut row.sub, by);
    }
}

/// Where a menu opens: under a button, its left edge at the button's; or
/// at the pointer, its top left there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Anchor {
    Under(Rect),
    /// Under a select or a button at the end of its row: the menu's end
    /// under its end, reaching back over the row, so that it stays over the
    /// page the select or button is of.
    UnderEnd(Rect),
    At(i32, i32),
    /// Beside a row of the menu it belongs to.
    Beside(Rect),
    /// Beside a row of a menu that opened at the end of its row: before
    /// it, over the page, where there is room.
    BesideStart(Rect),
    /// Over what stands at the foot of a list, its left edge at that
    /// rectangle's: under it only where there is no room above.
    Over(Rect),
}

/// What an event did to the menu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Took {
    /// Nothing that matters to anyone else, or only how it looks.
    Stay,
    /// It is to go, nothing chosen.
    Close,
    Choose(What),
    /// The event was not for the menu: let it through.
    Pass,
}

/// How long the pointer rests on a row before its sub-menu opens.
const REST: Duration = Duration::from_millis(220);
/// Typed letters jump together for this long.
const TYPING: Duration = Duration::from_millis(900);

pub struct Popup {
    pub lines: Vec<Line>,
    pub anchor: Anchor,
    /// The row the keys or the pointer are on.
    pub on: Option<usize>,
    /// Its sub-menu, open, the row it is of, and whether the keys are in
    /// it.
    sub: Option<Box<Popup>>,
    sub_of: usize,
    keys_in_sub: bool,
    /// A row that is gone to once the pointer rests there: its sub-menu
    /// opens, and the one of another row closes.
    resting: Option<(usize, Instant)>,
    /// Where the pointer is, and where it came from: two places, each some
    /// way from the next, as one step of it alone tells no direction.
    pointer: Option<(f64, f64)>,
    way: Vec<(f64, f64)>,
    typed: (String, Option<Instant>),
    /// How far it is scrolled, in pixels, where it is taller than the
    /// window.
    top: i32,
    /// Whether a row's sentence too long for one line goes on to a second
    /// rather than being cut: a setting's choices each say what they do.
    pub two_lines: bool,
    pub opened: Instant,
    /// A press came inside it since it opened: a release then chooses.
    pressed: bool,
}

/// The room a menu keeps beyond its longest row: one only as wide as that
/// reads cramped.
const AIR: f64 = 40.;
/// The least a menu is wide, and a sub-menu beside one.
const LEAST: f64 = 232.;
const LEAST_SUB: f64 = 200.;
/// The most a caption widens a menu to: a longer name is cut at its end.
const CAPTION_MOST: f64 = 272.;
/// Where a row's words start: after its padding, and after the column of
/// ticks where a row of the menu has one.
const PAD_X: f64 = 8.;
const TICK: f64 = 14.;
const TICK_GAP: f64 = 9.;
/// The tile of a project, over that column.
const TILE: f64 = 18.;

fn words_x(lead: bool) -> f64 {
    if lead { PAD_X + TICK + TICK_GAP } else { PAD_X }
}

/// Where a menu and each of its lines lie.
pub struct Layout {
    pub rect: Rect,
    pub lines: Vec<Rect>,
    /// What can be seen of the lines: all but what scrolls out.
    pub view: Rect,
    pub most: i32,
    /// Whether its rows leave a column for an icon or a tick.
    lead: bool,
}

fn px(n: f64, scale_: f64) -> i32 {
    (n * scale_).round() as i32
}

/// The widest a row's sentence stands on one line in a menu whose
/// sentences go on to a second line, and the most lines it takes there.
const LINE_MOST: f64 = 320.;
const LINES_MOST: usize = 4;

/// What a row's second line is written in: a command as commands are.
fn under_style(row: &Row) -> Style {
    if row.code { Style::Code } else { Style::Message }
}

/// A row's sentence in lines no wider than `room`, as many as it needs: the
/// last is cut where it is longer still.
fn wrapped(row: &Row, room: i32, scale_: f64) -> Vec<String> {
    let fits = |words: &str| (under_style(row).wide(words) * scale_).ceil() as i32 <= room;
    let (mut lines, mut rest) = (Vec::new(), row.line.as_str());
    while lines.len() + 1 < LINES_MOST && !fits(rest) {
        let Some(at) = rest.match_indices(' ').map(|(at, _)| at).rev().find(|&at| fits(&rest[..at])) else { break };
        lines.push(rest[..at].to_owned());
        rest = &rest[at + 1..];
    }
    lines.push(rest.to_owned());
    lines
}

/// Where a row's sentence stands in a menu `width` wide.
fn line_room(width: i32, lead: bool, scale_: f64) -> i32 {
    width - 2 * px(scale::MENU_PAD, scale_) - px(words_x(lead), scale_) - px(PAD_X, scale_)
}

/// The height of a line: in a menu whose sentences go on to a second line,
/// as many as its sentence needs in `room`.
fn high(line: &Line, room: Option<i32>, scale_: f64) -> i32 {
    match line {
        Line::Row(row) if !row.line.is_empty() => {
            let lines = room.map_or(1, |room| wrapped(row, room, scale_).len());
            px(7. + 17. + 7. + 16. * lines as f64, scale_)
        }
        Line::Row(_) => px(scale::MENU_ROW, scale_),
        Line::Caption(_) => px(24., scale_),
        Line::Rule => px(9., scale_),
    }
}

/// How wide the lines want the menu: its longest row with air beyond it,
/// and never narrower than a menu is. A setting's choices, whose sentences
/// go on to a second line, are as wide as those sentences let them be.
fn wide(lines: &[Line], lead: bool, two_lines: bool, sub: bool, scale_: f64) -> i32 {
    let text = |style: Style, words: &str| (style.wide(words) * scale_).ceil() as i32;
    let mut most = px(if sub { LEAST_SUB } else { LEAST }, scale_);
    let air = if two_lines { 0 } else { px(AIR, scale_) };
    for line in lines {
        let need = match line {
            Line::Row(row) => {
                let title = text(Style::Quiet, &row.title);
                let line = if row.line.is_empty() { 0 } else { text(under_style(row), &row.line).min(px(if two_lines { LINE_MOST } else { 420. }, scale_)) };
                let value = if row.key.is_empty() { 0 } else { text(Style::Message, &row.key) + px(22., scale_) };
                let end = value + if row.sub.is_empty() { 0 } else { px(22. + 12., scale_) };
                let end = end + if row.ticks_at_end() { px(22. + TICK, scale_) } else { 0 };
                let end = end + row.aside.as_ref().map_or(0, |(words, _)| text(Style::Message, words) + px(24., scale_));
                title.max(line) + end + air + px(words_x(lead) + PAD_X, scale_) + 2 * px(scale::MENU_PAD, scale_)
            }
            Line::Caption(words) => (text(Style::Age, words) + 1 + px(2. * PAD_X, scale_)).min(px(CAPTION_MOST, scale_)) + 2 * px(scale::MENU_PAD, scale_),
            Line::Rule => 0,
        };
        most = most.max(need);
    }
    most.min(px(480., scale_))
}

impl Popup {
    pub fn new(lines: Vec<Line>, anchor: Anchor) -> Self {
        Self { lines, anchor, on: None, sub: None, sub_of: 0, keys_in_sub: false, resting: None, pointer: None, way: Vec::new(), typed: (String::new(), None), top: 0, two_lines: false, opened: Instant::now(), pressed: false }
    }

    /// Where it lies in a window of `size` pixels: under its button and
    /// flipped over it where there is no room below; moved in from the
    /// window's edges; as tall as the window lets it be, then scrolled.
    pub fn lay_out(&self, size: (usize, usize), scale_: f64) -> Layout {
        let (w, h) = (size.0 as i32, size.1 as i32);
        let margin = px(8., scale_);
        let lead = self.lines.iter().any(|line| matches!(line, Line::Row(row) if row.icon.is_some() || row.tile.is_some() || row.sign.is_some() || row.tick));
        let sub = matches!(self.anchor, Anchor::Beside(_) | Anchor::BesideStart(_));
        let width = wide(&self.lines, lead, self.two_lines, sub, scale_).min(w - 2 * margin).max(0);
        let pad = px(scale::MENU_PAD, scale_);
        let room = self.two_lines.then(|| line_room(width, lead, scale_));
        let natural = self.lines.iter().map(|line| high(line, room, scale_)).sum::<i32>() + 2 * pad;
        let height = natural.min(h - 2 * margin).max(0);
        let gap = px(4., scale_);
        let (x, y) = match self.anchor {
            Anchor::Under(r) | Anchor::UnderEnd(r) => {
                let below = r.y + r.height + gap;
                let y = if below + height <= h - margin || r.y - gap - height < margin { below } else { r.y - gap - height };
                let x = if matches!(self.anchor, Anchor::UnderEnd(_)) { r.x + r.width - width } else { r.x };
                (x, y)
            }
            Anchor::Over(r) => {
                let above = r.y - gap - height;
                (r.x, if above >= margin { above } else { r.y + r.height + gap })
            }
            Anchor::At(x, y) => {
                let x = if x + width > w - margin && x - width >= margin { x - width } else { x };
                let y = if y + height > h - margin && y - height >= margin { y - height } else { y };
                (x, y)
            }
            Anchor::Beside(r) | Anchor::BesideStart(r) => {
                let right = r.x + r.width + px(2., scale_);
                let left = r.x - width - px(2., scale_);
                let x = match self.anchor {
                    Anchor::BesideStart(_) if left >= margin => left,
                    Anchor::BesideStart(_) => right,
                    _ if right + width <= w - margin => right,
                    _ => left,
                };
                (x, r.y - pad)
            }
        };
        let x = crate::between(x, margin, (w - margin - width).max(margin));
        let y = crate::between(y, margin, (h - margin - height).max(margin));
        let rect = Rect { x, y, width, height };
        let view = Rect { x, y: y + pad, width, height: (height - 2 * pad).max(0) };
        let most = (natural - height).max(0);
        let top = crate::between(self.top, 0, most);
        let mut at = view.y - top;
        let lines = self
            .lines
            .iter()
            .map(|line| {
                let r = Rect { x: x + pad, y: at, width: width - 2 * pad, height: high(line, room, scale_) };
                at += r.height;
                r
            })
            .collect();
        Layout { rect, lines, view, most, lead }
    }

    /// What it opened from: the button it stands under or over, which
    /// shows lit while it is open. None for a menu at the pointer.
    pub fn opener(&self) -> Option<Rect> {
        match self.anchor {
            Anchor::Under(r) | Anchor::UnderEnd(r) | Anchor::Over(r) => Some(r),
            Anchor::At(..) | Anchor::Beside(_) | Anchor::BesideStart(_) => None,
        }
    }

    fn row(&self, at: usize) -> Option<&Row> {
        match self.lines.get(at)? {
            Line::Row(row) => Some(row),
            _ => None,
        }
    }

    /// The row that shows the key of a command of the menu bar, by the
    /// command's number: of the sub-menu open first.
    pub fn keyed(&self, command: isize) -> Option<&Row> {
        let here = || {
            self.lines.iter().find_map(|line| match line {
                Line::Row(row) if row.command == Some(command) => Some(row),
                _ => None,
            })
        };
        self.sub.as_ref().and_then(|sub| sub.keyed(command)).or_else(here)
    }

    fn usable(&self, at: usize) -> bool {
        self.row(at).is_some_and(|row| !row.off)
    }

    /// The next row that can be chosen from `from`, `by` one way.
    fn step_from(&self, from: Option<usize>, by: isize) -> Option<usize> {
        let count = self.lines.len();
        if count == 0 {
            return None;
        }
        let mut at = match from {
            Some(at) => at as isize,
            None if by > 0 => -1,
            None => count as isize,
        };
        for _ in 0..count {
            at = (at + by).rem_euclid(count as isize);
            if self.usable(at as usize) {
                return Some(at as usize);
            }
        }
        None
    }

    /// The row at a pixel, of those in sight.
    fn row_at(&self, layout: &Layout, x: f64, y: f64) -> Option<usize> {
        if !layout.view.contains(x, y) {
            return None;
        }
        layout.lines.iter().position(|r| r.contains(x, y)).filter(|&at| self.row(at).is_some())
    }

    /// Keeps the row the keys are on in sight.
    fn reveal(&mut self, size: (usize, usize), scale_: f64) {
        let layout = self.lay_out(size, scale_);
        let Some(r) = self.on.and_then(|at| layout.lines.get(at)) else { return };
        if r.y < layout.view.y {
            self.top -= layout.view.y - r.y;
        } else if r.y + r.height > layout.view.y + layout.view.height {
            self.top += r.y + r.height - (layout.view.y + layout.view.height);
        }
        self.top = crate::between(self.top, 0, layout.most);
    }

    fn open_sub(&mut self, at: usize, layout: &Layout, keys: bool) {
        let (Some(row), Some(&r)) = (self.row(at), layout.lines.get(at)) else { return };
        if row.sub.is_empty() || row.off {
            return;
        }
        let beside = Rect { x: layout.rect.x, width: layout.rect.width, ..r };
        // A menu that opened toward the page goes on toward it.
        let anchor = if matches!(self.anchor, Anchor::UnderEnd(_) | Anchor::BesideStart(_)) { Anchor::BesideStart(beside) } else { Anchor::Beside(beside) };
        let mut sub = Popup::new(row.sub.clone(), anchor);
        if keys {
            sub.on = sub.step_from(None, 1);
        }
        self.sub = Some(Box::new(sub));
        (self.on, self.sub_of) = (Some(at), at);
        self.keys_in_sub = keys;
        self.resting = None;
        self.way = self.pointer.into_iter().collect();
    }

    /// Whether the pointer, now at `x`, `y`, is on its way to the sub-menu:
    /// the rows it crosses are not what it is for.
    fn heads_for_sub(&mut self, x: f64, y: f64, size: (usize, usize), scale_: f64) -> bool {
        let apart = |from: &(f64, f64)| (x - from.0).hypot(y - from.1) >= 4. * scale_;
        let from = self.way.iter().rev().copied().find(apart);
        if self.way.last().is_none_or(apart) {
            self.way.drain(..self.way.len().saturating_sub(1));
            self.way.push((x, y));
        }
        self.pointer = Some((x, y));
        let Some(sub) = &self.sub else { return false };
        // This near to where it was as that opened, it may be.
        let Some(from) = from else { return true };
        let r = sub.lay_out(size, scale_).rect;
        // Its near edge, and where the pointer is once it is there, a row
        // more or less: a hand draws no straight line.
        let near = f64::from(if f64::from(r.x) > from.0 { r.x } else { r.x + r.width });
        let (by, far) = (x - from.0, near - from.0);
        let arrives = from.1 + (y - from.1) * far / by;
        let slack = px(scale::MENU_ROW, scale_);
        by * far > 0. && f64::from(r.y - slack) <= arrives && arrives <= f64::from(r.y + r.height + slack)
    }

    /// Whether a sub-menu is waiting to open: the window wakes for it.
    pub fn waits(&self) -> Option<Duration> {
        // A rest on another row with a sub-menu goes before the one open.
        if let Some((_, since)) = self.resting {
            return Some(REST.saturating_sub(since.elapsed()));
        }
        self.sub.as_ref().and_then(|sub| sub.waits())
    }

    /// What its moment of rest did: the row the pointer is on opened its
    /// sub-menu, also in the place of another row's that was open.
    pub fn tick(&mut self, size: (usize, usize), scale_: f64) -> bool {
        match self.resting {
            Some((at, since)) if since.elapsed() >= REST => {
                let layout = self.lay_out(size, scale_);
                (self.on, self.sub, self.keys_in_sub, self.resting) = (Some(at), None, false, None);
                self.open_sub(at, &layout, false);
                true
            }
            _ => self.sub.as_mut().is_some_and(|sub| sub.tick(size, scale_)),
        }
    }

    pub fn input(&mut self, event: &Event, size: (usize, usize), scale_: f64) -> Took {
        match &*text_keys::made(event) {
            Event::Key(key) if key.kind == Some(KeyKind::Down) => self.key(key, size, scale_),
            Event::Key(_) => Took::Stay,
            Event::Text(words) => self.typed(words, size, scale_),
            Event::Mouse(mouse) => self.mouse(mouse, size, scale_),
            Event::Scroll(scroll) => {
                let layout = self.lay_out(size, scale_);
                if let Some(sub) = &mut self.sub
                    && sub.lay_out(size, scale_).rect.contains(scroll.x, scroll.y)
                {
                    return sub.input(event, size, scale_);
                }
                if layout.rect.contains(scroll.x, scroll.y) {
                    let by = if scroll.precise { scroll.dy * scale_ } else { scroll.dy * f64::from(px(scale::MENU_ROW, scale_)) };
                    self.top = crate::between(self.top - by.round() as i32, 0, layout.most);
                }
                Took::Stay
            }
            Event::Paste(_) | Event::Marked { .. } | Event::Drop { .. } => Took::Stay,
            Event::Left => {
                self.resting = None;
                if self.sub.is_none() {
                    self.on = None;
                }
                Took::Stay
            }
            _ => Took::Pass,
        }
    }

    fn key(&mut self, key: &desktop::window::Key, size: (usize, usize), scale_: f64) -> Took {
        if key.composing {
            return Took::Stay;
        }
        if self.keys_in_sub
            && let Some(sub) = &mut self.sub
        {
            // Left and Escape go back to this menu.
            if matches!(key.code, 0x7b | 0x35) {
                (self.sub, self.keys_in_sub) = (None, false);
                return Took::Stay;
            }
            return sub.key(key, size, scale_);
        }
        let layout = self.lay_out(size, scale_);
        let took = match key.code {
            0x35 => return Took::Close,
            0x7e => {
                self.on = self.step_from(self.on, -1);
                Took::Stay
            }
            0x7d => {
                self.on = self.step_from(self.on, 1);
                Took::Stay
            }
            0x73 => {
                self.on = self.step_from(None, 1);
                Took::Stay
            }
            0x77 => {
                self.on = self.step_from(None, -1);
                Took::Stay
            }
            0x7c => {
                if let Some(at) = self.on {
                    self.open_sub(at, &layout, true);
                }
                Took::Stay
            }
            0x7b => Took::Stay,
            0x24 | 0x4c | 0x31 if key.repeat => Took::Stay,
            0x24 | 0x4c | 0x31 => match self.on.and_then(|at| self.row(at).cloned().map(|row| (at, row))) {
                Some((at, row)) if !row.sub.is_empty() => {
                    self.open_sub(at, &layout, true);
                    Took::Stay
                }
                Some((_, row)) => row.what.map_or(Took::Stay, Took::Choose),
                None => Took::Stay,
            },
            // A key held with Command goes to the menu bar's.
            _ if key.modifiers & (modifiers::COMMAND | modifiers::CONTROL) != 0 => Took::Pass,
            // What a key types comes with it.
            _ if key.text.chars().any(|c| !c.is_control()) => return self.typed(&key.text, size, scale_),
            _ => Took::Stay,
        };
        self.reveal(size, scale_);
        took
    }

    /// Letters typed jump to the next row whose name begins so.
    fn typed(&mut self, words: &str, size: (usize, usize), scale_: f64) -> Took {
        if self.keys_in_sub
            && let Some(sub) = &mut self.sub
        {
            return sub.typed(words, size, scale_);
        }
        let fresh = self.typed.1.is_none_or(|at| at.elapsed() > TYPING);
        if fresh {
            self.typed.0.clear();
        }
        self.typed = (format!("{}{words}", self.typed.0), Some(Instant::now()));
        let wanted = self.typed.0.trim_start().to_owned();
        let count = self.lines.len();
        let start = self.on.map_or(0, |at| if fresh { at + 1 } else { at });
        let found = (0..count).map(|i| (start + i) % count).find(|&at| self.usable(at) && self.row(at).is_some_and(|row| crate::letters::begins(&row.title, &wanted)));
        if found.is_some() {
            self.on = found;
            self.reveal(size, scale_);
        }
        Took::Stay
    }

    fn mouse(&mut self, mouse: &desktop::window::Mouse, size: (usize, usize), scale_: f64) -> Took {
        let layout = self.lay_out(size, scale_);
        let heads_for_sub = self.heads_for_sub(mouse.x, mouse.y, size, scale_);
        // Its sub-menu first, where the pointer is over it.
        if let Some(sub) = &mut self.sub {
            let inside = sub.lay_out(size, scale_).rect.contains(mouse.x, mouse.y);
            if inside || sub.sub.is_some() {
                let took = sub.input(&Event::Mouse(*mouse), size, scale_);
                if inside {
                    // The rows it crossed on its way here are done with.
                    (self.on, self.keys_in_sub, self.resting) = (Some(self.sub_of), true, None);
                }
                if took != Took::Pass && (inside || took != Took::Close) {
                    return took;
                }
            }
        }
        let row = self.row_at(&layout, mouse.x, mouse.y);
        match mouse.kind {
            MouseKind::Moved | MouseKind::Dragged => {
                if let Some(at) = row {
                    if self.on == Some(at) {
                        // Back from a row it only crossed.
                        self.resting = self.resting.filter(|&(rests, _)| rests == at);
                    } else if heads_for_sub {
                        self.resting = Some((at, Instant::now()));
                    } else {
                        self.on = Some(at);
                        let opens = self.usable(at) && self.row(at).is_some_and(|row| !row.sub.is_empty());
                        // Another row: the sub-menu of the one before goes,
                        // where this one has its own after the same rest.
                        if self.sub.is_some() && !opens {
                            (self.sub, self.keys_in_sub) = (None, false);
                        }
                        self.resting = opens.then(|| (at, Instant::now()));
                    }
                    if self.sub.is_none() {
                        self.keys_in_sub = false;
                    }
                } else if self.sub.is_some() {
                    self.resting = None;
                } else if layout.rect.contains(mouse.x, mouse.y) {
                    (self.on, self.resting) = (None, None);
                }
                Took::Stay
            }
            MouseKind::Down => {
                if !layout.rect.contains(mouse.x, mouse.y) {
                    return Took::Close;
                }
                self.pressed = true;
                Took::Stay
            }
            MouseKind::Up => {
                // The release of the press that opened it chooses only once
                // the pointer was held a moment: press, drag and let go.
                let held = self.opened.elapsed() >= Duration::from_millis(300);
                let Some(at) = row.filter(|_| self.pressed || held) else {
                    self.pressed = false;
                    return Took::Stay;
                };
                self.pressed = false;
                match self.row(at).cloned() {
                    Some(row) if row.off => Took::Stay,
                    Some(row) if !row.sub.is_empty() => {
                        self.open_sub(at, &layout, false);
                        Took::Stay
                    }
                    Some(Row { aside: Some((words, what)), .. }) if layout.lines.get(at).is_some_and(|r| aside_at(*r, &words, scale_).contains(mouse.x, mouse.y)) => Took::Choose(what),
                    Some(row) => row.what.map_or(Took::Stay, Took::Choose),
                    None => Took::Stay,
                }
            }
        }
    }


    /// Draws it and its sub-menu.
    pub fn draw(&self, size: (usize, usize), scale_: f64, theme: &Theme, marks: &mut Vec<Mark<'_>>) {
        let layout = self.lay_out(size, scale_);
        let mut p = Paint { marks, scale: scale_ };
        draw_lines(&mut p, &layout, &self.lines, self.on, theme);
        if let Some(sub) = &self.sub {
            sub.draw(size, scale_, theme, p.marks);
        }
    }

    /// What it shows, as the window's tests read it: each line a kind, a
    /// name and a rectangle, then what it says (a row's name is its place).
    pub fn describe(&self, size: (usize, usize), scale_: f64) -> String {
        let layout = self.lay_out(size, scale_);
        let mut out = format!("menu shown {}{}\n", layout.rect, if layout.most > 0 { " scrolls" } else { "" });
        // The button it came from, and whether it is drawn lit.
        if let Some(r) = self.opener() {
            out.push_str(&format!("menu-from {r}{}\n", if look::opener_lit() { " lit" } else { "" }));
        }
        for (at, (line, r)) in self.lines.iter().zip(&layout.lines).enumerate() {
            if r.y + r.height <= layout.view.y || r.y >= layout.view.y + layout.view.height {
                continue;
            }
            match line {
                Line::Row(row) => {
                    let mut flags = String::new();
                    for (holds, word) in [(self.on == Some(at), " on"), (row.tick, " ticked"), (row.off, " off"), (row.danger, " danger"), (!row.sub.is_empty(), " sub")] {
                        if holds {
                            flags.push_str(word);
                        }
                    }
                    let key = if row.key.is_empty() { String::new() } else { format!(" | {}", row.key) };
                    out.push_str(&format!("menu-row {at} {r}{flags} {}{key}\n", row.title));
                    // What a row says under its name: why it is off (0.31).
                    if !row.line.is_empty() {
                        out.push_str(&format!("menu-line {at} {}\n", row.line));
                    }
                    if let Some((words, _)) = &row.aside {
                        out.push_str(&format!("menu-aside {at} {} {words}\n", aside_at(*r, words, scale_)));
                    }
                }
                Line::Caption(words) => out.push_str(&format!("menu-caption {at} {r} {words}\n")),
                Line::Rule => {}
            }
        }
        if let Some(sub) = &self.sub {
            out.push_str(&sub.describe(size, scale_).lines().map(|line| format!("sub-{line}\n")).collect::<String>());
        }
        out
    }
}

/// Draws a menu's face and its lines; `on` the row lit.
pub fn draw_lines(p: &mut Paint<'_, '_>, layout: &Layout, lines: &[Line], on: Option<usize>, theme: &Theme) {
    let c = &theme.chrome;
    look::float(p, layout.rect, Float::Menu, theme);
    p.marks.push(Mark::Clip(Some(layout.view)));
    for (at, (line, &r)) in lines.iter().zip(&layout.lines).enumerate() {
        if r.y + r.height <= layout.view.y || r.y >= layout.view.y + layout.view.height {
            continue;
        }
        match line {
            // Small, plain and dim: a name over the rows, not one of them.
            Line::Caption(words) => {
                let words_at = Rect { x: r.x + p.px(PAD_X), y: r.y + p.px(3.), width: r.width - p.px(2. * PAD_X), height: r.height - p.px(2.) };
                p.text(words_at, words, Style::Age, Align::Start, c.tertiary);
            }
            Line::Rule => {
                let y = r.y + r.height / 2;
                p.fill(Rect { x: r.x + p.px(8.), y, width: r.width - p.px(16.), height: p.px(1.).max(1) }, 0., theme.edge());
            }
            Line::Row(row) => draw_row(p, r, row, on == Some(at) && !row.off, layout.lead, theme),
        }
    }
    p.marks.push(Mark::Clip(None));
}

/// A row of a menu at `r`: lit, its tick in the leading column.
pub fn draw_row(p: &mut Paint<'_, '_>, r: Rect, row: &Row, lit: bool, lead: bool, theme: &Theme) {
    let c = &theme.chrome;
    if lit {
        p.fill(r, scale::HIGHLIGHT, theme.over());
    }
    let ink = if row.off {
        c.tertiary
    } else if row.danger {
        theme.danger()
    } else {
        c.label
    };
    let two = !row.line.is_empty();
    // A row of two lines has its name and its tick at the top.
    let top = if two { Rect { y: r.y + p.px(7.), height: p.px(17.), ..r } } else { r };
    let lead_at = Rect { x: r.x + p.px(PAD_X), width: p.px(TICK), ..top };
    // The tick is quieter than the words it stands before: what holds is
    // told by its being there, not by a colour.
    match (row.icon, row.tick) {
        // A project by its tile, as it stands in the list.
        _ if let Some((letters, hue)) = &row.tile => {
            let (ink, under) = theme.hue(*hue);
            let side = p.px(TILE);
            let tile = Rect { x: lead_at.x + (lead_at.width - side) / 2, y: top.y + (top.height - side) / 2, width: side, height: side };
            p.fill(tile, 5., under);
            p.text(tile, letters, Style::Chip, Align::Center, ink);
        }
        _ if let Some(sign) = &row.sign => sign.draw(p, lead_at, 16., if row.off { c.tertiary } else { c.secondary }),
        (Some(icon), _) => {
            let icon_ink = if row.off { c.tertiary } else if row.danger { ink } else { row.tint.unwrap_or(c.secondary) };
            p.sized(lead_at, icon, 15., icon_ink);
        }
        (None, true) => p.sized(lead_at, Icon::Check, 13., if row.off { c.tertiary } else { c.secondary }),
        (None, false) => {}
    }
    let x = r.x + p.px(words_x(lead));
    let mut end = r.x + r.width - p.px(PAD_X);
    if row.ticks_at_end() {
        p.sized(Rect { x: end - p.px(TICK), width: p.px(TICK), ..top }, Icon::Check, 13., look::link_ink(theme));
        end -= p.px(TICK + 10.);
    }
    if let Some((words, _)) = &row.aside {
        let at = aside_at(r, words, p.scale);
        p.text(Rect { y: top.y, height: top.height, ..at }, words, Style::Message, Align::Center, look::link_ink(theme));
        end = at.x - p.px(6.);
    }
    if !row.sub.is_empty() {
        p.sized(Rect { x: end - p.px(12.), width: p.px(12.), ..top }, Icon::Right, 12., c.tertiary);
        end -= p.px(12. + 10.);
    }
    // Its key, or what holds of a sub-menu's choices, before its chevron.
    if !row.key.is_empty() {
        let w = (Style::Message.wide(&row.key) * p.scale).ceil() as i32 + 1;
        p.text(Rect { x: end - w, width: w, ..top }, &row.key, Style::Message, Align::End, c.tertiary);
        end -= w + p.px(14.);
    }
    p.text(Rect { x, width: (end - x).max(0), ..top }, &row.title, Style::Quiet, Align::Start, ink);
    if two {
        let under = Rect { x, y: top.y + top.height, width: r.x + r.width - p.px(PAD_X) - x, height: p.px(16.) };
        // A row the menu gave room for more lines holds its sentence on them.
        let lines = if r.height >= p.px(7. + 17. + 7. + 32.) { wrapped(row, under.width, p.scale) } else { vec![row.line.clone()] };
        for (i, words) in lines.iter().enumerate() {
            p.text(Rect { y: under.y + p.px(16.) * i as i32, ..under }, words, under_style(row), Align::Start, if row.off { c.tertiary } else { c.secondary });
        }
    }
}

/// Where a row's second action is: its words at the row's right, with
/// room to press round them.
fn aside_at(r: Rect, words: &str, scale_: f64) -> Rect {
    let wide = (Style::Message.wide(words) * scale_).ceil() as i32 + px(16., scale_);
    Rect { x: r.x + r.width - px(4., scale_) - wide, width: wide, ..r }
}

/// A key as a menu shows it: ⌃⌥⇧⌘ and the key, as macOS writes them; on
/// Linux, Ctrl+Shift+ and the key.
pub fn key_text(key: &str, held: usize) -> String {
    if key.is_empty() {
        return String::new();
    }
    // On Linux, as the menus there write it: ⌘ is Ctrl+Shift for most.
    if cfg!(target_os = "linux") {
        return super::finder::shortcut(key, held);
    }
    let name = match key {
        "\u{8}" | "\u{7f}" => "⌫".to_owned(),
        "\r" => "↩".to_owned(),
        "\u{1b}" => "⎋".to_owned(),
        "\t" => "⇥".to_owned(),
        " " => "Space".to_owned(),
        "\u{f700}" => "↑".to_owned(),
        "\u{f701}" => "↓".to_owned(),
        "\u{f702}" => "←".to_owned(),
        "\u{f703}" => "→".to_owned(),
        other => other.to_uppercase(),
    };
    let shift = held & modifiers::SHIFT != 0 || key.chars().all(|c| c.is_uppercase());
    let mut out = String::new();
    for (holds, sign) in [(held & modifiers::CONTROL != 0, '⌃'), (held & modifiers::OPTION != 0, '⌥'), (shift, '⇧'), (held & modifiers::COMMAND != 0, '⌘')] {
        if holds {
            out.push(sign);
        }
    }
    out + &name
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(title: &str) -> Line {
        Line::Row(Row { title: title.into(), what: Some(What::Command(1)), ..Row::default() })
    }

    #[test]
    fn a_menu_never_leaves_the_window_and_flips_over_its_button() {
        let lines: Vec<Line> = (0..6).map(|i| row(&format!("Row {i}"))).collect();
        for scale_ in [1., 2.] {
            let size = ((800. * scale_) as usize, (500. * scale_) as usize);
            for anchor in [
                Anchor::Under(Rect { x: (790. * scale_) as i32, y: (480. * scale_) as i32, width: 10, height: 10 }),
                Anchor::UnderEnd(Rect { x: 0, y: (480. * scale_) as i32, width: 10, height: 10 }),
                Anchor::At((799. * scale_) as i32, (499. * scale_) as i32),
                Anchor::At(0, 0),
            ] {
                let r = Popup::new(lines.clone(), anchor).lay_out(size, scale_).rect;
                assert!(r.x >= 0 && r.y >= 0 && r.x + r.width <= size.0 as i32 && r.y + r.height <= size.1 as i32, "{anchor:?} {r}");
            }
            // Under a button low in the window, it opens over it.
            let button = Rect { x: 100, y: (440. * scale_) as i32, width: 40, height: 20 };
            let r = Popup::new(lines.clone(), Anchor::Under(button)).lay_out(size, scale_).rect;
            assert!(r.y + r.height <= button.y, "{r}");
            // Under a button that ends a row, its right edge is the button's.
            let end = Rect { x: (600. * scale_) as i32, y: (40. * scale_) as i32, width: 40, height: 20 };
            let r = Popup::new(lines.clone(), Anchor::UnderEnd(end)).lay_out(size, scale_).rect;
            assert_eq!((r.x + r.width, r.y > end.y), (end.x + end.width, true), "{r}");
            // And what opens beside one of its rows opens before it.
            let sub = Popup::new(lines.clone(), Anchor::BesideStart(Rect { y: r.y, height: 20, ..r })).lay_out(size, scale_).rect;
            assert!(sub.x + sub.width <= r.x, "{sub} {r}");
        }
        // Taller than the window: as tall as it, and scrolled.
        let many: Vec<Line> = (0..80).map(|i| row(&format!("Row {i}"))).collect();
        let layout = Popup::new(many, Anchor::At(0, 0)).lay_out((400, 300), 1.);
        assert!(layout.most > 0 && layout.rect.height <= 300);
    }

    #[test]
    fn a_settings_menu_stands_under_its_selects_end_and_its_sentences_go_on_to_a_second_line() {
        let long = "A new version comes down by itself and installs when you quit or click it. Open work is kept.";
        let says = |title: &str, line: &str, tick: bool| Line::Row(Row { title: title.into(), line: line.into(), tick, what: Some(What::Command(1)), ..Row::default() });
        let lines = vec![says("Install by Themselves", long, false), says("Never", "Only when you choose.", true)];
        for scale_ in [1., 2.] {
            let size = ((1736. * scale_) as usize, (1100. * scale_) as usize);
            let select = Rect { x: px(1222., scale_), y: px(262., scale_), width: px(108., scale_), height: px(28., scale_) };
            // Any other menu: under its button's start, a sentence on one line.
            let other = Popup::new(lines.clone(), Anchor::Under(select)).lay_out(size, scale_);
            assert_eq!((other.rect.x, other.lines[0].height), (select.x, px(47., scale_)));
            let mut menu = Popup::new(lines.clone(), Anchor::UnderEnd(select));
            menu.two_lines = true;
            let layout = menu.lay_out(size, scale_);
            assert_eq!((layout.rect.x + layout.rect.width, layout.rect.y), (select.x + select.width, select.y + select.height + px(4., scale_)));
            // The long one on two lines, each in the room the row gives it,
            // and nothing of it lost; the short one on one.
            let room = line_room(layout.rect.width, layout.lead, scale_);
            let Line::Row(first) = &lines[0] else { unreachable!() };
            let two = wrapped(first, room, scale_);
            assert!(two.len() == 2 && two.join(" ") == long, "{two:?}");
            assert!(two.iter().all(|line| (Style::Message.wide(line) * scale_).ceil() as i32 <= room), "{two:?} {room}");
            assert_eq!((layout.lines[0].height, layout.lines[1].height), (px(7. + 17. + 7. + 32., scale_), px(47., scale_)));
            assert!(layout.rect.width <= px(LINE_MOST + 8. + 15. + 9. + 10. + 2. * scale::MENU_PAD, scale_) + 1, "{}", layout.rect);
            // Drawn so: the two lines in the setting's menu, the sentence
            // whole on one in any other.
            let theme = Theme::named("dark").unwrap();
            let words = |popup: &Popup| {
                let mut marks = vec![];
                popup.draw(size, scale_, &theme, &mut marks);
                marks.iter().filter_map(|mark| if let Mark::Label { text, .. } = mark { Some(text.to_string()) } else { None }).collect::<Vec<_>>()
            };
            let drawn = words(&menu);
            assert!(two.iter().all(|line| drawn.contains(line)) && !drawn.iter().any(|text| text == long), "{drawn:?}");
            assert!(words(&Popup::new(lines.clone(), Anchor::Under(select))).iter().any(|text| text == long));
        }
    }

    /// What an agent may do in a chat is said by the agent itself, and one
    /// says it in more words than two lines hold.
    #[test]
    fn a_long_sentence_of_a_chats_menu_stands_whole() {
        let long = "Edits and runs commands in the workspace and the temporary folders; asks you when Codex wants to go beyond them or use the network";
        let lines = vec![Line::Row(Row { title: "Accept Edits".into(), line: long.into(), what: Some(What::Command(1)), ..Row::default() }), row("Full Access")];
        for scale_ in [1., 2.] {
            let mut menu = Popup::new(lines.clone(), Anchor::At(0, 0));
            menu.two_lines = true;
            for width in [1736., 360.] {
                let size = ((width * scale_) as usize, (700. * scale_) as usize);
                let layout = menu.lay_out(size, scale_);
                let mut marks = vec![];
                menu.draw(size, scale_, &Theme::named("dark").unwrap(), &mut marks);
                let drawn: Vec<String> = marks.iter().filter_map(|mark| if let Mark::Label { text, .. } = mark { Some(text.to_string()) } else { None }).collect();
                let from = drawn.iter().position(|text| long.starts_with(text.as_str())).unwrap();
                let to = drawn.iter().position(|text| text == "Full Access").unwrap();
                assert_eq!(drawn[from..to].join(" "), long, "{width}");
                assert!(to - from > 2, "{width}: {drawn:?}");
                let room = line_room(layout.rect.width, layout.lead, scale_);
                assert!(drawn[from..to].iter().all(|line| (Style::Message.wide(line) * scale_).ceil() as i32 <= room), "{width}: {drawn:?}");
                // The next row begins under its last line.
                assert_eq!(layout.lines[0].height, px(7. + 17. + 7. + 16. * (to - from) as f64, scale_));
            }
        }
    }

    #[test]
    fn a_rest_on_another_row_opens_its_sub_menu_in_place_of_the_one_open() {
        let with = |title: &str, first: &str| Line::Row(Row { title: title.into(), sub: vec![row(first)], ..Row::default() });
        let mut popup = Popup::new(vec![with("View", "Split"), with("Tell the Agent", "Off")], Anchor::At(100, 100));
        let size = (800, 500);
        let layout = popup.lay_out(size, 1.);
        let rest_on = |popup: &mut Popup, at: usize| {
            let r = layout.lines[at];
            let moved = desktop::window::Mouse { kind: MouseKind::Moved, button: 0, x: f64::from(r.x + 20), y: f64::from(r.y + r.height / 2), modifiers: 0, clicks: 0 };
            assert_eq!(popup.input(&Event::Mouse(moved), size, 1.), Took::Stay);
            assert!(popup.waits().is_some());
            popup.resting = popup.resting.map(|(at, _)| (at, Instant::now() - REST));
            assert!(popup.tick(size, 1.));
            popup.sub.as_ref().map(|sub| match &sub.lines[0] {
                Line::Row(row) => row.title.clone(),
                _ => String::new(),
            })
        };
        assert_eq!(rest_on(&mut popup, 0).as_deref(), Some("Split"));
        assert_eq!(rest_on(&mut popup, 1).as_deref(), Some("Off"));
        assert!(popup.waits().is_none() && !popup.tick(size, 1.));
    }

    #[test]
    fn a_sub_menu_stays_while_the_pointer_goes_to_it_over_other_rows() {
        let with = |title: &str, rows: &[&str]| Line::Row(Row { title: title.into(), sub: rows.iter().map(|title| row(title)).collect(), ..Row::default() });
        let lines = vec![with("Group", &["None", "Work", "Home", "New Group…"]), with("Move To", &["Left", "Right", "Up", "Down"]), row("Rename…"), row("Close")];
        let size = (900, 600);
        // To its right, and to its left where there is no room at the right.
        for anchor in [Anchor::At(100, 100), Anchor::UnderEnd(Rect { x: 700, y: 80, width: 40, height: 20 })] {
            let mut popup = Popup::new(lines.clone(), anchor);
            let rows = popup.lay_out(size, 1.).lines;
            let middle = |r: Rect| (f64::from(r.x + r.width / 2), f64::from(r.y + r.height / 2));
            fn go(popup: &mut Popup, (x, y): (f64, f64), size: (usize, usize)) {
                let moved = desktop::window::Mouse { kind: MouseKind::Moved, button: 0, x, y, modifiers: 0, clicks: 0 };
                assert_eq!(popup.input(&Event::Mouse(moved), size, 1.), Took::Stay);
            }
            fn rest(popup: &mut Popup, size: (usize, usize)) -> bool {
                popup.resting = popup.resting.map(|(at, _)| (at, Instant::now() - REST));
                popup.tick(size, 1.)
            }
            let named = |popup: &Popup| popup.sub.as_ref().map(|sub| match &sub.lines[0] {
                Line::Row(row) => row.title.clone(),
                _ => String::new(),
            });
            // In a line from the first row to the last one of what it opened,
            // over the rows under it, the next of which opens one too.
            let from = middle(rows[0]);
            go(&mut popup, from, size);
            assert!(rest(&mut popup, size));
            let to = middle(popup.sub.as_ref().unwrap().lay_out(size, 1.).lines[3]);
            let mut crossed = std::collections::BTreeSet::new();
            for step in 1..=40 {
                let at = (from.0 + (to.0 - from.0) * f64::from(step) / 40., from.1 + (to.1 - from.1) * f64::from(step) / 40.);
                go(&mut popup, at, size);
                crossed.extend(rows.iter().position(|r| r.contains(at.0, at.1)));
                assert_eq!((popup.on, named(&popup).as_deref()), (Some(0), Some("None")), "{anchor:?} {step}");
            }
            assert!(crossed.contains(&1), "{crossed:?}");
            // Nothing it crossed takes the place of what it came to.
            assert!(popup.waits().is_none() && !rest(&mut popup, size) && named(&popup).as_deref() == Some("None"));
            assert_eq!(popup.sub.as_ref().and_then(|sub| sub.on), Some(3));
            // It stops on its way: the row it stops on is what it is for.
            go(&mut popup, from, size);
            let on_way = (from.0 + (to.0 - from.0) * 0.4, f64::from(rows[1].y + rows[1].height / 2));
            go(&mut popup, on_way, size);
            assert_eq!((popup.on, named(&popup).as_deref()), (Some(0), Some("None")), "{anchor:?}");
            assert!(rest(&mut popup, size));
            assert_eq!((popup.on, named(&popup).as_deref()), (Some(1), Some("Left")), "{anchor:?}");
            // Straight down it is for the next row at once.
            go(&mut popup, (on_way.0, middle(rows[2]).1), size);
            assert_eq!((popup.on, named(&popup)), (Some(2), None), "{anchor:?}");
            // At the foot of its row, the first step already leaves it.
            let foot = (from.0, f64::from(rows[0].y + rows[0].height - 1));
            go(&mut popup, foot, size);
            assert!(rest(&mut popup, size));
            let to = middle(popup.sub.as_ref().unwrap().lay_out(size, 1.).lines[2]);
            for step in [0.01, 0.02, 0.1, 0.3, 0.6, 0.9, 1.] {
                go(&mut popup, (foot.0 + (to.0 - foot.0) * step, foot.1 + 1. + (to.1 - foot.1 - 1.) * step), size);
                assert_eq!((popup.on, named(&popup).as_deref()), (Some(0), Some("None")), "{anchor:?} {step}");
            }
        }
    }

    #[test]
    fn letters_typed_go_to_the_row_that_begins_with_them() {
        let mut popup = Popup::new(vec![row("Rename…"), row("Close"), row("Close Others"), row("Copy Path"), row("Örnek")], Anchor::At(0, 0));
        // A letter made of two keys comes with the second.
        let made = desktop::window::Key { kind: Some(KeyKind::Down), code: 0x1f, text: "ö".into(), composing: true, ..Default::default() };
        assert_eq!((popup.input(&Event::Key(made), (800, 600), 1.), popup.on.take()), (Took::Stay, Some(4)));
        popup.typed = Default::default();
        let mut press = |code: u16, text: &str, held: usize| {
            let key = desktop::window::Key { kind: Some(KeyKind::Down), code, text: text.into(), modifiers: held, ..Default::default() };
            let took = popup.input(&Event::Key(key), (800, 600), 1.);
            (popup.on, took)
        };
        assert_eq!(press(0x08, "c", 0), (Some(1), Took::Stay));
        assert_eq!(press(0x1f, "o", 0), (Some(3), Took::Stay));
        // Keys held with Command or Control are the window's.
        assert_eq!(press(0x0f, "", modifiers::COMMAND), (Some(3), Took::Pass));
        assert_eq!(press(0x24, "\r", 0), (Some(3), Took::Choose(What::Command(1))));
    }

    #[test]
    fn a_menu_is_never_narrower_than_the_least_and_names_the_button_it_came_from() {
        let short = vec![row("Close")];
        for scale_ in [1., 2.] {
            let size = ((1200. * scale_) as usize, (800. * scale_) as usize);
            let button = Rect { x: px(600., scale_), y: px(40., scale_), width: px(26., scale_), height: px(26., scale_) };
            let menu = Popup::new(short.clone(), Anchor::UnderEnd(button));
            assert_eq!((menu.lay_out(size, scale_).rect.width, menu.opener()), (px(LEAST, scale_), Some(button)));
            assert_eq!(Popup::new(short.clone(), Anchor::Over(button)).opener(), Some(button));
            // What opens beside a row may be narrower; one a right click
            // opened came from no button.
            assert_eq!(Popup::new(short.clone(), Anchor::BesideStart(button)).lay_out(size, scale_).rect.width, px(LEAST_SUB, scale_));
            assert_eq!(Popup::new(short.clone(), Anchor::At(10, 10)).opener(), None);
            // A row's words, its key and air after them, inside the edges.
            let long = vec![Line::Row(Row { title: "Reload Without Cache Again and Again".into(), key: "⇧⌘R".into(), what: Some(What::Command(1)), ..Row::default() })];
            let wide = Popup::new(long, Anchor::At(10, 10)).lay_out(size, scale_).rect.width;
            let need = (Style::Quiet.wide("Reload Without Cache Again and Again") * scale_).ceil() as i32 + (Style::Message.wide("⇧⌘R") * scale_).ceil() as i32 + px(22. + AIR, scale_);
            assert!(wide >= need && wide > px(LEAST, scale_), "{wide} {need}");
        }
    }

    #[test]
    fn a_row_is_found_by_the_command_whose_key_it_shows_a_sub_menus_first() {
        let keyed = |title: &str, command: isize| Line::Row(Row { title: title.into(), key: "⌘W".into(), command: Some(command), what: Some(What::Command(1)), ..Row::default() });
        let mut popup = Popup::new(vec![row("Rename…"), keyed("Close", 13), Line::Rule, keyed("Archive", 302)], Anchor::At(0, 0));
        let found = |popup: &Popup, command: isize| popup.keyed(command).map(|row| row.title.clone());
        assert_eq!(found(&popup, 13).as_deref(), Some("Close"));
        assert_eq!(found(&popup, 302).as_deref(), Some("Archive"));
        // A command no row shows the key of is the window's to do.
        assert_eq!(found(&popup, 1), None);
        // With a sub-menu open, its rows are what the keys are for.
        popup.sub = Some(Box::new(Popup::new(vec![keyed("Close Them All", 13)], Anchor::At(0, 0))));
        assert_eq!(found(&popup, 13).as_deref(), Some("Close Them All"));
        assert_eq!(found(&popup, 302).as_deref(), Some("Archive"));
    }

    #[test]
    fn a_long_name_in_a_caption_is_cut_and_does_not_make_its_menu_wide() {
        let named = |name: &str| Popup::new(vec![Line::Caption(name.into()), row("Close")], Anchor::At(0, 0));
        let long = "Measure the idle frames and keep the ones that change, then write what was found into the notes";
        for scale_ in [1., 2.] {
            let size = ((1200. * scale_) as usize, (800. * scale_) as usize);
            let wide = |name: &str| named(name).lay_out(size, scale_).rect.width;
            assert_eq!(wide("Orbit"), px(LEAST, scale_));
            assert_eq!(wide(long), px(CAPTION_MOST, scale_) + 2 * px(scale::MENU_PAD, scale_));
            // It is told whole, and drawn inside the menu.
            assert!(named(long).describe(size, scale_).contains(long));
            let mut marks = vec![];
            named(long).draw(size, scale_, &Theme::named("dark").unwrap(), &mut marks);
            let drawn = marks.iter().find_map(|mark| if let Mark::Label { text, width, .. } = mark { text.starts_with("Measure").then_some(*width) } else { None });
            assert!(drawn.is_some_and(|width| i32::from(width) <= px(CAPTION_MOST, scale_)), "{drawn:?}");
        }
    }

    #[test]
    fn a_row_is_red_because_it_destroys_and_never_for_its_name() {
        let theme = Theme::named("dark").unwrap();
        let ink = |danger: bool, off: bool| {
            let row = Line::Row(Row { title: "Delete…".into(), danger, off, what: Some(What::Command(1)), ..Row::default() });
            let mut marks = vec![];
            Popup::new(vec![row], Anchor::At(0, 0)).draw((800, 600), 1., &theme, &mut marks);
            marks.iter().find_map(|mark| if let Mark::Label { text, color, .. } = mark { (&**text == "Delete…").then_some(*color) } else { None }).unwrap()
        };
        assert_eq!(ink(true, false), theme.danger());
        assert_eq!(ink(false, false), theme.chrome.label);
        assert!(ink(true, true) != theme.danger(), "a row that cannot be chosen is quiet");
    }

    #[test]
    fn keys_pass_over_rules_captions_and_rows_that_are_off() {
        let mut lines = vec![Line::Caption("Here".into()), row("Alpha"), Line::Rule];
        lines.push(Line::Row(Row { title: "Beta".into(), off: true, ..Row::default() }));
        lines.push(row("Gamma"));
        let mut popup = Popup::new(lines, Anchor::At(0, 0));
        popup.on = popup.step_from(None, 1);
        assert_eq!(popup.on, Some(1));
        assert_eq!(popup.step_from(popup.on, 1), Some(4));
        popup.on = Some(4);
        assert_eq!(popup.step_from(popup.on, 1), Some(1), "round to the first");
        popup.typed("g", (800, 600), 1.);
        assert_eq!(popup.on, Some(4));
    }

    #[test]
    fn keys_are_written_as_the_menu_bar_writes_them() {
        if cfg!(target_os = "macos") {
            assert_eq!(key_text("w", modifiers::COMMAND), "⌘W");
            assert_eq!(key_text("d", modifiers::COMMAND | modifiers::SHIFT), "⇧⌘D");
            assert_eq!(key_text("D", modifiers::COMMAND), "⇧⌘D");
        }
        assert_eq!(key_text("", modifiers::COMMAND), "");
    }
}
