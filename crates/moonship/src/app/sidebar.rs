//! The Sidebar: every Terminal in one flat list, as the Core tells it,
//! drawn down the left of the App's window; and which of them the Main
//! area beside it shows.

use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use macos::appkit::Waker;

use super::glyphs::Style;
use super::renderer::Mark;
use super::theme::{Rgb, Rgba, Theme};
use crate::cli;
use crate::layout::{Node, Side, Sidebar};
use crate::wire::{self, Facts, Reply, Request};

/// Where a dragged Terminal goes if it is let go of now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Drop {
    /// To a position of the Sidebar, counted from 1: moved there if it is a
    /// Tab, made a Tab there if it is a Pane of a Split; `line` shows where.
    Row { at: u32, line: Rect },
    /// Beside a Pane the Main area shows, on a side: `zone` is that half.
    Pane { target: u32, side: Side, zone: Rect },
}

/// A divider between two parts of a row or a column the Main area shows.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Divider {
    rect: Rect,
    /// The first Terminal of the part before it, and the side of that part
    /// it is on: right in a row, down in a column.
    id: u32,
    side: Side,
    /// Where the row or column starts, across it or down it, and the room
    /// its parts share without the dividers; how many dividers come before
    /// this one, and how wide each is.
    origin: i32,
    room: i32,
    index: i32,
    gap: i32,
    /// In that room: where the part before it starts and ends, where the
    /// part after it ends, and the least a Pane is left.
    low: i32,
    now: i32,
    high: i32,
    least: i32,
}

impl Divider {
    /// What to ask the Core to put the divider's middle at a pixel of the
    /// window.
    pub fn to(&self, (x, y): (f64, f64)) -> Request {
        let along = if self.side == Side::Right { x } else { y };
        // Where the part before it ends, in the room the parts share; never
        // nearer the next divider, or the edge, than a Pane's least.
        let end = (along - f64::from(self.origin + self.gap * self.index) - f64::from(self.gap) / 2.0).round() as i64;
        let (low, high) = (i64::from(self.low + self.least), i64::from(self.high - self.least));
        let end = if low <= high { end.clamp(low, high) } else { i64::from(self.now) };
        let room = u64::from(self.room.max(1).unsigned_abs());
        // The fewest millionths the Main area lays out to end there, as it
        // rounds down.
        let at = (end.clamp(0, room as i64) as u64 * 1_000_000).div_ceil(room) as u32;
        Request::Divide { id: self.id, side: side_code(self.side), at }
    }
}

/// A side's name, as `moonship join` takes it, and its code on the wire.
fn side_name(side: Side) -> &'static str {
    match side {
        Side::Left => "left",
        Side::Right => "right",
        Side::Up => "up",
        Side::Down => "down",
    }
}

fn side_code(side: Side) -> u32 {
    match side {
        Side::Left => 0,
        Side::Right => 1,
        Side::Up => 2,
        Side::Down => 3,
    }
}

/// A Terminal being dragged by its row: where the pointer took hold of the
/// row, where it is now, and where the Terminal goes if let go of.
#[derive(Debug, Clone, Copy)]
pub struct Drag {
    pub id: u32,
    grab: (f64, f64),
    at: (f64, f64),
    drop: Option<Drop>,
}

/// The Quiet design's sizes, in points.
mod size {
    /// The Sidebar's margin from the window's edges, its width and its
    /// corners.
    pub const INSET: f64 = 8.0;
    pub const WIDTH: f64 = 266.0;
    pub const RADIUS: f64 = 16.0;
    /// Above the rows: room for the window's buttons.
    pub const HEAD: f64 = 46.0;
    /// The list's margin from the Sidebar's sides, and above its first row.
    pub const PAD: f64 = 8.0;
    pub const TOP: f64 = 2.0;
    /// Inside a row: its margins, its corners, the Status's column and the
    /// gap after it, and the Status's dot.
    pub const ROW_X: f64 = 8.0;
    pub const ROW_Y: f64 = 7.0;
    pub const ROW_RADIUS: f64 = 9.0;
    pub const MARK: f64 = 10.0;
    pub const GAP: f64 = 8.0;
    pub const DOT: f64 = 8.0;
    /// A title's line and its baseline; a message's line, with the point
    /// above it, and its baseline.
    pub const TITLE: f64 = 16.0;
    pub const TITLE_BASE: f64 = 12.5;
    pub const MESSAGE: f64 = 16.0;
    pub const MESSAGE_BASE: f64 = 12.5;
    /// The rule after the pinned rows, with its margins above and below.
    pub const RULE: f64 = 13.0;
    /// A Split's rows, right of its bracket; the bracket's line; the room
    /// above and below the Split.
    pub const INDENT: f64 = 14.0;
    pub const BRACKET: f64 = 7.0;
    pub const TICK: f64 = 15.0;
    pub const SPLIT_GAP: f64 = 2.0;
    /// The Main area's title, above its Terminals, and the margins around
    /// them; between a Split's Panes, and above each.
    pub const TITLE_BAR: f64 = 40.0;
    pub const DIVIDER: f64 = 1.0;
    pub const HEADER: f64 = 26.0;
    /// The least a divider dragged leaves a Pane, across or down.
    pub const LEAST: f64 = 80.0;
    pub const MAIN_X: f64 = 12.0;
    pub const MAIN_TOP: f64 = 8.0;
    pub const MAIN_BOTTOM: f64 = 10.0;
}

/// Where the Main area starts, in points from the window's left.
const SIDE: f64 = size::INSET + size::WIDTH + size::INSET;

/// What the Core has told of the Sidebar: shared by the thread that hears
/// it and the window that draws it.
#[derive(Default)]
pub struct Told {
    sidebar: Sidebar,
    facts: HashMap<u32, Facts>,
    /// Something was told since the window last took it.
    changed: bool,
}

pub type Shared = Arc<Mutex<Told>>;

fn lock(told: &Shared) -> MutexGuard<'_, Told> {
    told.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Hears the Sidebar for as long as the App runs, waking the window each
/// time something is told; from the next Core too, when this one crashes
/// or hands off, which tells it all again.
pub fn follow(told: &Shared, waker: &Waker) {
    let mut next = cli::connect().ok();
    while let Some(mut stream) = next.take() {
        if wire::send(&mut stream, &Request::Sidebar.encode()).is_ok() {
            while let Ok(message) = wire::receive(&mut stream, wire::MAX_FRAME) {
                let mut told = lock(told);
                match Reply::decode(&message) {
                    Some(Reply::Sidebar(sidebar)) => {
                        // What a Terminal that is gone was, goes with it.
                        told.facts.retain(|&id, _| sidebar.rows.iter().any(|row| row.contains(id)));
                        told.sidebar = sidebar;
                    }
                    Some(Reply::Facts(facts)) => {
                        told.facts.insert(facts.id, facts);
                    }
                    // What a newer Core says that this version does not know.
                    _ => continue,
                }
                told.changed = true;
                drop(told);
                waker.wake();
            }
        }
        next = cli::reconnect();
    }
}

/// A rectangle, in pixels of the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl Rect {
    fn contains(&self, x: f64, y: f64) -> bool {
        x >= f64::from(self.x) && y >= f64::from(self.y) && x < f64::from(self.x + self.width) && y < f64::from(self.y + self.height)
    }
}

impl std::fmt::Display for Rect {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} {} {} {}", self.x, self.y, self.width, self.height)
    }
}

/// A Terminal the Main area shows: where its header is drawn, if it shares
/// the Main area, and the room for its cells.
#[derive(Debug, Clone, Copy)]
pub struct Shown {
    pub id: u32,
    pub header: Option<Rect>,
    pub room: Rect,
    /// All of its part of the Main area.
    part: Rect,
}

/// A Terminal's row, where it is drawn.
#[derive(Debug, Clone, Copy)]
struct Line {
    id: u32,
    rect: Rect,
    /// It is one of a Split's rows.
    split: bool,
}

/// The Sidebar as the window has it: what the Core last told, where each
/// row is drawn, and the Terminal keys go to, whose row the Main area
/// shows.
pub struct Bar {
    told: Shared,
    sidebar: Sidebar,
    facts: HashMap<u32, Facts>,
    /// The focus the Core last told: a change to it is followed, so that
    /// whoever moves it, the App shows it.
    told_focus: Option<u32>,
    /// The Terminal keys go to, the Core told it or not yet.
    focus: Option<u32>,
    lines: Vec<Line>,
    /// Each Split, and where its rows are drawn.
    splits: Vec<Rect>,
    /// What the Main area shows, and the dividers between them.
    shown: Vec<Shown>,
    dividers: Vec<Divider>,
    rule: Option<Rect>,
    /// The window's size and pixels to a point, as last laid out.
    size: (usize, usize),
    scale: f64,
    drag: Option<Drag>,
}

impl Bar {
    pub fn new(told: Shared) -> Bar {
        Bar {
            told,
            sidebar: Sidebar::default(),
            facts: HashMap::new(),
            told_focus: None,
            focus: None,
            lines: Vec::new(),
            splits: Vec::new(),
            shown: Vec::new(),
            dividers: Vec::new(),
            rule: None,
            size: (0, 0),
            scale: 1.0,
            drag: None,
        }
    }

    /// The divider at a pixel of the window, or a few points from it.
    pub fn divider_at(&self, x: f64, y: f64) -> Option<Divider> {
        let reach = (3.0 * self.scale).round() as i32;
        self.dividers
            .iter()
            .find(|d| {
                let grown = if d.side == Side::Right { Rect { x: d.rect.x - reach, width: d.rect.width + 2 * reach, ..d.rect } } else { Rect { y: d.rect.y - reach, height: d.rect.height + 2 * reach, ..d.rect } };
                grown.contains(x, y)
            })
            .copied()
    }

    /// The Pane whose header is at a pixel of the window.
    pub fn header_at(&self, x: f64, y: f64) -> Option<u32> {
        self.shown.iter().find(|shown| shown.header.is_some_and(|h| h.contains(x, y))).map(|shown| shown.id)
    }

    /// Starts dragging Terminal `id`, pressed at `press`: by its row, which
    /// keeps where it was taken hold of, or by its Pane's header, its row
    /// taken hold of in the middle.
    pub fn start_drag(&mut self, id: u32, press: (f64, f64), at: (f64, f64), by_row: bool) {
        let Some(line) = self.lines.iter().find(|line| line.id == id) else { return };
        let grab = if by_row {
            (press.0 - f64::from(line.rect.x), press.1 - f64::from(line.rect.y))
        } else {
            (f64::from(line.rect.width) / 2.0, f64::from(line.rect.height) / 2.0)
        };
        self.drag = Some(Drag { id, grab, at, drop: None });
        self.drag_to(at);
    }

    /// The pointer dragging a Terminal is at `at` now.
    pub fn drag_to(&mut self, at: (f64, f64)) {
        let Some(drag) = self.drag else { return };
        let drop = self.drop_at(drag.id, at);
        self.drag = Some(Drag { at, drop, ..drag });
    }

    /// Lets go of the Terminal dragged: what to ask the Core, if it goes
    /// anywhere.
    pub fn end_drag(&mut self) -> Option<Request> {
        let drag = self.drag.take()?;
        let alone = self.sidebar.rows.contains(&Node::Terminal(drag.id));
        match drag.drop? {
            Drop::Row { at, .. } if alone => Some(Request::Move { id: drag.id, at }),
            Drop::Row { at, .. } => Some(Request::Tab { id: drag.id, at }),
            Drop::Pane { target, side, .. } => Some(Request::Join { id: drag.id, target, side: side_code(side) }),
        }
    }

    /// Where a Terminal goes, let go of over a Pane: beside it, on the side
    /// whose edge the pointer is nearest, its half shown inset a little.
    fn drop_on_pane(&self, id: u32, (x, y): (f64, f64)) -> Option<Drop> {
        let shown = self.shown.iter().find(|shown| shown.part.contains(x, y) && shown.id != id)?;
        let part = shown.part;
        let (dx, dy) = ((x - f64::from(part.x)) / f64::from(part.width) - 0.5, (y - f64::from(part.y)) / f64::from(part.height) - 0.5);
        let side = match (dx.abs() > dy.abs(), dx > 0.0, dy > 0.0) {
            (true, false, _) => Side::Left,
            (true, true, _) => Side::Right,
            (false, _, false) => Side::Up,
            (false, _, true) => Side::Down,
        };
        let (half_w, half_h) = (part.width / 2, part.height / 2);
        let half = match side {
            Side::Left => Rect { width: half_w, ..part },
            Side::Right => Rect { x: part.x + half_w, width: part.width - half_w, ..part },
            Side::Up => Rect { height: half_h, ..part },
            Side::Down => Rect { y: part.y + half_h, height: part.height - half_h, ..part },
        };
        let inset = (6.0 * self.scale).round() as i32;
        let zone = Rect { x: half.x + inset, y: half.y + inset, width: (half.width - 2 * inset).max(0), height: (half.height - 2 * inset).max(0) };
        Some(Drop::Pane { target: shown.id, side, zone })
    }

    /// Where Terminal `id` goes, let go of at a pixel of the window.
    fn drop_at(&self, id: u32, (x, y): (f64, f64)) -> Option<Drop> {
        if !self.owns(x) {
            return self.drop_on_pane(id, (x, y));
        }
        let own = self.sidebar.rows.iter().position(|row| row.contains(id))?;
        // A Tab moves as it is, among the other rows; a Pane leaves its
        // Split, which stays where it is.
        let alone = self.sidebar.rows[own] == Node::Terminal(id);
        let extents: Vec<(i32, i32)> = self
            .sidebar
            .rows
            .iter()
            .enumerate()
            .filter(|&(i, _)| !(alone && i == own))
            .filter_map(|(_, row)| {
                let mut ids = Vec::new();
                row.terminals(&mut ids);
                let lines: Vec<Rect> = self.lines.iter().filter(|line| ids.contains(&line.id)).map(|line| line.rect).collect();
                Some((lines.first()?.y, lines.last().map(|r| r.y + r.height)?))
            })
            .collect();
        let slot = extents.iter().filter(|&&(top, bottom)| f64::from(top + bottom) / 2.0 < y).count();
        if alone && slot == own {
            return None; // where it is already
        }
        let px = |points: f64| (points * self.scale).round() as i32;
        let edge = match slot {
            0 => extents.first().map_or(px(size::INSET + size::HEAD + size::TOP), |e| e.0),
            _ => extents[slot - 1].1,
        };
        let (left, width) = (px(size::INSET + size::PAD), px(size::WIDTH - 2.0 * size::PAD));
        let line = Rect { x: left, y: edge - px(1.0), width, height: px(2.0) };
        Some(Drop::Row { at: slot as u32 + 1, line })
    }

    /// Takes what the Core told since last time: whether there was any.
    pub fn take(&mut self) -> bool {
        let mut told = lock(&self.told);
        if !std::mem::take(&mut told.changed) {
            return false;
        }
        self.sidebar.clone_from(&told.sidebar);
        self.facts.clone_from(&told.facts);
        drop(told);
        if self.sidebar.focus != self.told_focus {
            self.told_focus = self.sidebar.focus;
            if self.told_focus.is_some() {
                self.focus = self.told_focus;
            }
        }
        self.lay_out(self.size, self.scale);
        true
    }

    /// The Terminal keys go to: the one last looked at, else the first.
    pub fn focus(&self) -> Option<u32> {
        let mut first = Vec::new();
        if let Some(row) = self.sidebar.rows.first() {
            row.terminals(&mut first);
        }
        self.focus.filter(|&id| self.sidebar.rows.iter().any(|row| row.contains(id))).or(first.first().copied())
    }

    /// Looks at a Terminal: the Main area shows its row.
    pub fn look_at(&mut self, id: u32) {
        self.focus = Some(id);
    }

    /// The Terminals the Main area shows, the focused one's row, and where.
    pub fn panes(&self) -> &[Shown] {
        &self.shown
    }

    /// Lays out the Main area: the focused row, its Panes divided as its
    /// shares say.
    fn lay_out_main(&mut self) {
        let px = |points: f64| (points * self.scale).round() as i32;
        let (width, height) = (self.size.0 as i32, self.size.1 as i32);
        let area = Rect { x: px(SIDE), y: px(size::TITLE_BAR), width: (width - px(SIDE)).max(1), height: (height - px(size::TITLE_BAR)).max(1) };
        let (mut parts, mut dividers) = (Vec::new(), Vec::new());
        let focus = self.focus();
        if let Some(row) = self.sidebar.rows.iter().find(|row| focus.is_some_and(|id| row.contains(id))) {
            divide(row, area, px(size::DIVIDER).max(1), px(size::LEAST), &mut parts, &mut dividers);
        }
        let alone = parts.len() == 1;
        self.shown = parts
            .into_iter()
            .map(|(id, rect)| {
                let header = (!alone).then(|| Rect { height: px(size::HEADER).min(rect.height), ..rect });
                let top = rect.y + header.map_or(0, |h| h.height);
                let (x, y) = (rect.x + px(size::MAIN_X), top + px(size::MAIN_TOP));
                let room = Rect { x, y, width: (rect.x + rect.width - px(size::MAIN_X) - x).max(1), height: (rect.y + rect.height - px(size::MAIN_BOTTOM) - y).max(1) };
                Shown { id, header, room, part: rect }
            })
            .collect();
        self.dividers = dividers;
    }

    /// Lays the rows out for a window `size` pixels, `scale` pixels to a
    /// point.
    pub fn lay_out(&mut self, size: (usize, usize), scale: f64) {
        (self.size, self.scale) = (size, scale);
        let px = |points: f64| (points * scale).round() as i32;
        let (mut lines, mut splits, mut rule) = (Vec::new(), Vec::new(), None);
        let left = px(size::INSET + size::PAD);
        let width = px(size::WIDTH - 2.0 * size::PAD);
        let mut y = px(size::INSET + size::HEAD + size::TOP);
        let pinned = |row: &Node| self.sidebar.pinned.iter().any(|&id| row.contains(id));
        for (i, row) in self.sidebar.rows.iter().enumerate() {
            if i > 0 && pinned(&self.sidebar.rows[i - 1]) && !pinned(row) {
                rule = Some(Rect { x: left + px(10.0), y: y + px(6.0), width: width - px(20.0), height: px(1.0).max(1) });
                y += px(size::RULE);
            }
            let mut ids = Vec::new();
            row.terminals(&mut ids);
            let split = ids.len() > 1;
            if split {
                y += px(size::SPLIT_GAP);
            }
            let top = y;
            let (x, w) = if split { (left + px(size::INDENT), width - px(size::INDENT)) } else { (left, width) };
            for id in ids {
                let height = px(size::ROW_Y * 2.0 + size::TITLE) + if self.message(id).is_empty() { 0 } else { px(size::MESSAGE) };
                lines.push(Line { id, rect: Rect { x, y, width: w, height }, split });
                y += height;
            }
            if split {
                splits.push(Rect { x: left, y: top, width, height: y - top });
                y += px(size::SPLIT_GAP);
            }
        }
        (self.lines, self.splits, self.rule) = (lines, splits, rule);
        self.lay_out_main();
    }

    /// The Terminal whose row is at a pixel of the window.
    pub fn hit(&self, x: f64, y: f64) -> Option<u32> {
        self.lines.iter().find(|line| line.rect.contains(x, y)).map(|line| line.id)
    }

    /// Whether a pixel of the window is the Sidebar's.
    pub fn owns(&self, x: f64) -> bool {
        x < SIDE * self.scale
    }

    /// What a Terminal is called: the title its program set, else the
    /// program's name.
    fn name(&self, id: u32) -> Cow<'_, str> {
        match self.facts.get(&id) {
            Some(facts) if !facts.title.is_empty() => Cow::Borrowed(&facts.title),
            Some(facts) if !facts.program.is_empty() => Cow::Borrowed(&facts.program),
            _ => Cow::Owned(format!("Terminal {id}")),
        }
    }

    /// What the Terminal's Agent reports, if it runs one.
    fn agent(&self, id: u32) -> Option<&Facts> {
        self.facts.get(&id).filter(|facts| !facts.status.is_empty())
    }

    /// What an Agent last said.
    fn message(&self, id: u32) -> &str {
        self.agent(id).map_or("", |facts| &facts.message)
    }

    /// An Agent's Status, as an index into the theme's colors.
    fn status(&self, id: u32) -> Option<usize> {
        let facts = self.agent(id)?;
        ["idle", "working", "blocked", "done", "error"].iter().position(|&s| s == facts.status)
    }

    /// What the window draws for the Sidebar and the Main area's title.
    pub fn marks(&self, theme: &Theme) -> Vec<Mark<'_>> {
        let px = |points: f64| (points * self.scale).round() as i32;
        let chrome = &theme.chrome;
        let mut marks = Vec::new();
        let height = self.size.1 as i32;
        let rect = |rect: Rect, radius: f64, color: Rgba| Mark::Rect { x: rect.x, y: rect.y, width: rect.width.max(0) as u16, height: rect.height.max(0) as u16, radius: px(radius) as u16, color };
        let opaque = |[r, g, b]: Rgb| [r, g, b, 255];
        marks.push(rect(Rect { x: 0, y: 0, width: px(SIDE), height }, 0.0, opaque(chrome.window)));
        let card = Rect { x: px(size::INSET), y: px(size::INSET), width: px(size::WIDTH), height: height - 2 * px(size::INSET) };
        marks.push(rect(card, size::RADIUS, opaque(chrome.sidebar)));
        if let Some(rule) = self.rule {
            marks.push(rect(rule, 0.0, chrome.rule));
        }
        let focus = self.focus();
        for split in &self.splits {
            // The bracket that joins a Split's rows.
            let rows: Vec<&Line> = self.lines.iter().filter(|line| line.split && split.contains(f64::from(line.rect.x), f64::from(line.rect.y))).collect();
            if let (Some(first), Some(last)) = (rows.first(), rows.last()) {
                let x = split.x + px(size::BRACKET);
                let (top, bottom) = (first.rect.y + px(size::TICK), last.rect.y + px(size::TICK));
                marks.push(rect(Rect { x, y: top, width: px(1.5), height: bottom - top + px(1.5) }, 0.0, chrome.bracket));
                for row in &rows {
                    marks.push(rect(Rect { x, y: row.rect.y + px(size::TICK), width: px(6.0), height: px(1.5) }, 0.0, chrome.bracket));
                }
            }
        }
        for line in &self.lines {
            let unseen = self.sidebar.unseen.contains(&line.id);
            let status = self.status(line.id);
            let hue = status.map(|s| chrome.status[s]);
            if focus == Some(line.id) {
                marks.push(rect(line.rect, size::ROW_RADIUS, chrome.focus));
            } else if unseen && let Some([r, g, b]) = hue {
                marks.push(rect(line.rect, size::ROW_RADIUS, [r, g, b, 26]));
            }
            let (x, y) = (line.rect.x + px(size::ROW_X), line.rect.y + px(size::ROW_Y));
            if let Some([r, g, b]) = hue {
                let dot = Rect { x: x + px((size::MARK - size::DOT) / 2.0), y: y + px(4.0), width: px(size::DOT), height: px(size::DOT) };
                if unseen {
                    let halo = Rect { x: dot.x - px(3.0), y: dot.y - px(3.0), width: dot.width + px(6.0), height: dot.height + px(6.0) };
                    marks.push(rect(halo, size::DOT / 2.0 + 3.0, [r, g, b, 61]));
                }
                marks.push(rect(dot, size::DOT / 2.0, [r, g, b, 255]));
            }
            let text_x = x + px(size::MARK + size::GAP);
            let room = (line.rect.x + line.rect.width - px(size::ROW_X) - text_x).max(0) as u16;
            marks.push(Mark::Label { text: self.name(line.id), style: Style::Title, x: text_x, y: y + px(size::TITLE_BASE), width: room, center: false, color: chrome.label });
            let message = self.message(line.id);
            if !message.is_empty() {
                let color = if unseen { chrome.label } else { chrome.secondary };
                marks.push(Mark::Label { text: Cow::Borrowed(message), style: Style::Message, x: text_x, y: y + px(size::TITLE + size::MESSAGE_BASE), width: room, center: false, color });
            }
        }
        // Between a Split's Panes, and above each, its name.
        for divider in &self.dividers {
            marks.push(rect(divider.rect, 0.0, opaque(chrome.divider)));
        }
        for shown in &self.shown {
            let Some(header) = shown.header else { continue };
            let focused = focus == Some(shown.id);
            marks.push(rect(header, 0.0, opaque(if focused { chrome.header_focus } else { chrome.header })));
            let hairline = px(1.0).max(1) / 2;
            marks.push(rect(Rect { y: header.y + header.height - hairline.max(1), height: hairline.max(1), ..header }, 0.0, chrome.rule));
            let room = (header.width - 2 * px(30.0)).max(0) as u16;
            let color = if focused { chrome.label } else { chrome.secondary };
            marks.push(Mark::Label { text: self.name(shown.id), style: Style::Message, x: header.x + px(30.0), y: header.y + px(size::HEADER / 2.0 + 4.0), width: room, center: true, color });
        }
        // The Main area's title: what it shows.
        let main_x = px(SIDE);
        let main_width = (self.size.0 as i32 - main_x).max(0);
        let names: Vec<Cow<'_, str>> = self.shown.iter().map(|shown| self.name(shown.id)).collect();
        if !names.is_empty() {
            let text = Cow::Owned(names.join(" \u{b7} "));
            let room = (main_width - 2 * px(20.0)).max(0) as u16;
            marks.push(Mark::Label { text, style: Style::Heading, x: main_x + px(20.0), y: px(size::TITLE_BAR / 2.0 + 4.5), width: room, center: true, color: chrome.label });
        }
        let hairline = px(1.0).max(1) / 2;
        marks.push(rect(Rect { x: main_x, y: px(size::TITLE_BAR) - hairline.max(1), width: main_width, height: hairline.max(1) }, 0.0, chrome.rule));
        marks.push(rect(Rect { x: main_x, y: 0, width: hairline.max(1), height }, 0.0, chrome.rule));
        marks
    }

    /// What is drawn over the Terminals: the Panes keys do not go to,
    /// dimmed; and a Terminal being dragged, where it would go and its row
    /// under the pointer.
    pub fn over(&self, theme: &Theme) -> Vec<Mark<'_>> {
        let focus = self.focus();
        let [r, g, b] = theme.background;
        let mut marks: Vec<Mark<'_>> = self
            .shown
            .iter()
            .filter(|shown| self.shown.len() > 1 && focus != Some(shown.id))
            .map(|shown| {
                let top = shown.header.map_or(shown.room.y, |h| h.y + h.height);
                let (x, width) = (shown.header.map_or(shown.room.x, |h| h.x), shown.header.map_or(shown.room.width, |h| h.width));
                let height = shown.room.y + shown.room.height - top + (self.scale * size::MAIN_BOTTOM).round() as i32;
                Mark::Rect { x, y: top, width: width.max(0) as u16, height: height.max(0) as u16, radius: 0, color: [r, g, b, theme.chrome.dim] }
            })
            .collect();
        if let Some(drag) = self.drag {
            let px = |points: f64| (points * self.scale).round() as i32;
            let [r, g, b] = theme.cursor;
            match drag.drop {
                Some(Drop::Row { line, .. }) => {
                    marks.push(Mark::Rect { x: line.x, y: line.y, width: line.width.max(0) as u16, height: line.height.max(0) as u16, radius: px(1.0) as u16, color: [r, g, b, 255] });
                }
                Some(Drop::Pane { zone, .. }) => {
                    marks.push(Mark::Rect { x: zone.x, y: zone.y, width: zone.width.max(0) as u16, height: zone.height.max(0) as u16, radius: px(10.0) as u16, color: [r, g, b, 0x33] });
                }
                None => {}
            }
            if let Some(row) = self.lines.iter().find(|line| line.id == drag.id) {
                let (x, y) = ((drag.at.0 - drag.grab.0).round() as i32, (drag.at.1 - drag.grab.1).round() as i32);
                let [h, i, j] = theme.chrome.header_focus;
                marks.push(Mark::Rect { x, y, width: row.rect.width as u16, height: row.rect.height as u16, radius: px(size::ROW_RADIUS) as u16, color: [h, i, j, 240] });
                let text_x = x + px(size::ROW_X + size::MARK + size::GAP);
                let room = (x + row.rect.width - px(size::ROW_X) - text_x).max(0) as u16;
                marks.push(Mark::Label { text: self.name(drag.id), style: Style::Title, x: text_x, y: y + px(size::ROW_Y + size::TITLE_BASE), width: room, center: false, color: theme.chrome.label });
            }
        }
        marks
    }

    /// Where each row is drawn, a line each: `row <id> <x> <y> <width>
    /// <height>`, in pixels.
    pub fn describe(&self) -> String {
        let mut text: String = self.lines.iter().map(|line| format!("row {} {}\n", line.id, line.rect)).collect();
        for shown in &self.shown {
            if let Some(header) = shown.header {
                text += &format!("header {} {header}\n", shown.id);
            }
        }
        // `divider <id>.<side> ...`: on that side of the part Terminal <id>
        // begins.
        for divider in &self.dividers {
            text += &format!("divider {}.{} {}\n", divider.id, side_name(divider.side), divider.rect);
        }
        // Where a Terminal being dragged would go: `drop <position> ...`.
        match self.drag.and_then(|drag| drag.drop) {
            Some(Drop::Row { at, line }) => text += &format!("drop {at} {line}\n"),
            // Beside a Pane: `drop <id>.<side> ...`.
            Some(Drop::Pane { target, side, zone }) => text += &format!("drop {target}.{} {zone}\n", side_name(side)),
            None => {}
        }
        text
    }
}

/// Divides `rect` among a row's Terminals as its shares say, `gap` pixels
/// between each two; each part's edges fall on whole pixels, and the parts
/// and gaps fill the rectangle exactly.
fn divide(node: &Node, rect: Rect, gap: i32, least: i32, parts: &mut Vec<(u32, Rect)>, gaps: &mut Vec<Divider>) {
    let (list, across) = match node {
        Node::Terminal(id) => return parts.push((*id, rect)),
        Node::Row(list) => (list, true),
        Node::Column(list) => (list, false),
    };
    let total: u64 = list.iter().map(|&(_, share)| share).sum::<u64>().max(1);
    let length = if across { rect.width } else { rect.height };
    let room = (length - gap * (list.len() as i32 - 1)).max(0) as u64;
    let mut before = 0;
    for (i, (part, share)) in list.iter().enumerate() {
        let start = (room * before / total) as i32;
        before += share;
        let end = (room * before / total) as i32;
        let offset = start + gap * i as i32;
        let (piece, after) = if across {
            (Rect { x: rect.x + offset, width: end - start, ..rect }, Rect { x: rect.x + offset + end - start, width: gap, ..rect })
        } else {
            (Rect { y: rect.y + offset, height: end - start, ..rect }, Rect { y: rect.y + offset + end - start, height: gap, ..rect })
        };
        let mut ids = Vec::new();
        part.terminals(&mut ids);
        divide(part, piece, gap, least, parts, gaps);
        if let Some((_, next)) = list.get(i + 1) {
            let (side, origin) = if across { (Side::Right, rect.x) } else { (Side::Down, rect.y) };
            let high = (room * (before + next) / total) as i32;
            gaps.push(Divider { rect: after, id: ids[0], side, origin, room: room as i32, index: i as i32, gap, low: start, now: end, high, least });
        }
    }
}
