//! The Sidebar: every Terminal in one flat list, as the Core tells it,
//! drawn down the left of the App's window; and which of them the Main
//! area beside it shows.

use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use macos::appkit::Waker;

use super::glyphs::Style;
use super::alerts::Heard;
use super::renderer::{Align, Mark};
use super::theme::{Rgb, Rgba, Theme};
use crate::cli;
use crate::layout::{Node, Side, Sidebar};
use crate::wire::{self, Facts, Reply, Request};

/// Where a dragged Terminal goes if it is let go of now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Drop {
    /// To a position of the Sidebar, counted from 1: moved there if it is a
    /// Tab, made a Tab there if it is a Pane of a Split.
    Row { at: u32 },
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
    /// It divides a row, between things side by side.
    pub fn across(&self) -> bool {
        self.side == Side::Right
    }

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

/// A Terminal being dragged by its row: where the pointer holds the row,
/// from its top left, how big the row is, where the pointer is now, and
/// where the Terminal goes if let go of.
#[derive(Debug, Clone, Copy)]
pub struct Drag {
    pub id: u32,
    grab: (f64, f64),
    size: (i32, i32),
    at: (f64, f64),
    drop: Option<Drop>,
    /// Where its row was among the rows without it, if it is a Tab: let go
    /// of where it goes nowhere, it goes back there.
    home: Option<usize>,
    /// It is pinned, so it goes among the pinned rows.
    pinned: bool,
}

/// How quickly a row glides to where it goes: it covers 95% of the way in
/// three of these seconds.
const GLIDE: f64 = 0.06;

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
    /// The Attention strip: its card's padding, corners and margin below
    /// it; its heading's line and baseline; an entry's line, baseline and
    /// margins, and the room kept for its Status.
    pub const STRIP_PAD: f64 = 6.0;
    pub const STRIP_RADIUS: f64 = 12.0;
    pub const STRIP_GAP: f64 = 8.0;
    pub const STRIP_HEAD: f64 = 20.0;
    pub const STRIP_HEAD_BASE: f64 = 13.0;
    pub const ENTRY: f64 = 26.0;
    pub const ENTRY_BASE: f64 = 17.0;
    pub const ENTRY_X: f64 = 6.0;
    pub const ENTRY_STATUS: f64 = 52.0;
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
    pub fn contains(&self, x: f64, y: f64) -> bool {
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

/// A Terminal's row, where it is laid out.
#[derive(Debug, Clone, Copy)]
struct Line {
    id: u32,
    rect: Rect,
    /// It is one of a Split's rows: the Split's place among the Sidebar's.
    split: Option<usize>,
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
    /// The Terminal the user looks at: the one keys go to, while the
    /// window takes them.
    looked: Option<u32>,
    /// The Attention strip's card, and an entry for each Agent it points
    /// to, if any needs the user.
    strip: Option<Rect>,
    entries: Vec<(u32, Rect)>,
    lines: Vec<Line>,
    /// What the Main area shows, and the dividers between them.
    shown: Vec<Shown>,
    dividers: Vec<Divider>,
    rule: Option<Rect>,
    /// The window's size and pixels to a point, as last laid out.
    size: (usize, usize),
    scale: f64,
    drag: Option<Drag>,
    /// Where each row is drawn, gliding to where it is laid out, and when
    /// they last moved.
    drawn: HashMap<u32, (f64, f64)>,
    glided: Option<Instant>,
    /// The rows as they lie without a Terminal being dragged: the middle of
    /// each, and whether it is pinned. The room left where it would go.
    slots: Vec<(f64, bool)>,
    room: Option<Rect>,
}

impl Bar {
    pub fn new(told: Shared) -> Bar {
        Bar {
            told,
            sidebar: Sidebar::default(),
            facts: HashMap::new(),
            told_focus: None,
            focus: None,
            looked: None,
            strip: None,
            entries: Vec::new(),
            lines: Vec::new(),
            shown: Vec::new(),
            dividers: Vec::new(),
            rule: None,
            size: (0, 0),
            scale: 1.0,
            drag: None,
            drawn: HashMap::new(),
            glided: None,
            slots: Vec::new(),
            room: None,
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
        let Some(line) = self.lines.iter().find(|line| line.id == id).copied() else { return };
        let grab = if by_row {
            (press.0 - f64::from(line.rect.x), press.1 - f64::from(line.rect.y))
        } else {
            (f64::from(line.rect.width) / 2.0, f64::from(line.rect.height) / 2.0)
        };
        let home = self.sidebar.rows.iter().position(|row| *row == Node::Terminal(id));
        let pinned = self.sidebar.pinned.contains(&id);
        self.drag = Some(Drag { id, grab, size: (line.rect.width, line.rect.height), at, drop: None, home, pinned });
        // Its row leaves its place: where the others lie without it.
        self.lay_out(self.size, self.scale);
        self.drag_to(at);
    }

    /// The pointer dragging a Terminal is at `at` now.
    pub fn drag_to(&mut self, at: (f64, f64)) {
        let Some(drag) = self.drag else { return };
        let drop = self.drop_at(&drag, at);
        self.drag = Some(Drag { at, drop, ..drag });
        self.lay_out(self.size, self.scale);
    }

    /// Lets go of the Terminal dragged: what to ask the Core, if it goes
    /// anywhere.
    pub fn end_drag(&mut self) -> Vec<Request> {
        let Some(drag) = self.drag.take() else { return Vec::new() };
        // Let go of over the Sidebar, its row glides from where it is drawn
        // to its place.
        if self.owns(drag.at.0) && !matches!(drag.drop, Some(Drop::Pane { .. })) {
            self.drawn.insert(drag.id, (drag.at.0 - drag.grab.0, drag.at.1 - drag.grab.1));
        }
        self.lay_out(self.size, self.scale);
        let alone = self.sidebar.rows.contains(&Node::Terminal(drag.id));
        match drag.drop {
            Some(Drop::Row { at }) if alone => vec![Request::Move { id: drag.id, at }],
            Some(Drop::Row { at }) => vec![Request::Tab { id: drag.id, at }],
            // What is dragged beside a Pane is looked at, once it is there:
            // the Core tells it, with the Split it joined.
            Some(Drop::Pane { target, side, .. }) => vec![Request::Join { id: drag.id, target, side: side_code(side) }, Request::Focus { id: drag.id }],
            None => Vec::new(),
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

    /// Where a Terminal dragged goes, let go of at a pixel of the window.
    fn drop_at(&self, drag: &Drag, (x, y): (f64, f64)) -> Option<Drop> {
        if !self.owns(x) {
            return self.drop_on_pane(drag.id, (x, y));
        }
        // A row gives way to a row dragged over half of it: the middle of
        // the row dragged is weighed against the others' as they lie
        // without it, half its height further down.
        let half = f64::from(drag.size.1) / 2.0;
        let middle = y - drag.grab.1 + half;
        let slot = self.slots.iter().filter(|&&(at, _)| at + half < middle).count();
        // It stays among the pinned rows, or among the others, as it is.
        let pinned = self.slots.iter().filter(|&&(_, pinned)| pinned).count();
        let slot = if drag.pinned { slot.min(pinned) } else { slot.clamp(pinned, self.slots.len()) };
        if drag.home == Some(slot) {
            return None; // where it is already
        }
        Some(Drop::Row { at: slot as u32 + 1 })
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

    /// The Main area: beside the Sidebar, under the title bar.
    pub fn main_area(&self) -> Rect {
        let px = |points: f64| (points * self.scale).round() as i32;
        let (x, y) = (px(SIDE), px(size::TITLE_BAR));
        Rect { x, y, width: (self.size.0 as i32 - x).max(0), height: (self.size.1 as i32 - y).max(0) }
    }

    /// The Helpers Terminal `id` opened, that are still open.
    pub fn helpers_of(&self, id: u32) -> Vec<u32> {
        let ids = self.ids();
        self.sidebar.helpers.iter().filter(|&&(helper, agent)| agent == id && ids.contains(&helper)).map(|&(helper, _)| helper).collect()
    }

    /// Every Terminal in the Sidebar, in its order.
    pub fn ids(&self) -> Vec<u32> {
        let mut ids = Vec::new();
        for row in &self.sidebar.rows {
            row.terminals(&mut ids);
        }
        ids
    }

    /// What the Core told of each Terminal's Agent.
    pub fn heard(&self) -> impl Iterator<Item = Heard<'_>> {
        self.facts.values().map(|facts| Heard { id: facts.id, marks: facts.marks, status: &facts.status })
    }

    /// The user looks at Terminal `id`, or at none: whether that changes
    /// what the Sidebar shows.
    pub fn look(&mut self, id: Option<u32>) -> bool {
        if self.looked == id {
            return false;
        }
        self.looked = id;
        let before = self.entries.len();
        self.lay_out(self.size, self.scale);
        before != self.entries.len() || id.is_some_and(|id| self.sidebar.unseen.contains(&id))
    }

    /// The Terminal the user looks at, if the Core still has it unseen: to
    /// be told it is seen.
    pub fn seen(&self) -> Option<u32> {
        self.looked.filter(|id| self.sidebar.unseen.contains(id))
    }

    /// Whether an Agent waits for the user: unseen, and not looked at now.
    fn needs(&self, id: u32) -> bool {
        self.sidebar.unseen.contains(&id) && self.looked != Some(id)
    }

    /// How many Agents wait for the user, in the Attention strip.
    pub fn waiting(&self) -> usize {
        self.entries.len()
    }

    /// The Agent whose entry in the Attention strip is at a pixel.
    pub fn entry_at(&self, x: f64, y: f64) -> Option<u32> {
        self.entries.iter().find(|(_, rect)| rect.contains(x, y)).map(|&(id, _)| id)
    }

    /// Looks at a Terminal: the Main area shows its row, at once.
    pub fn look_at(&mut self, id: u32) {
        self.focus = Some(id);
        self.lay_out_main();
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
        let (mut lines, mut slots, mut rule, mut room) = (Vec::new(), Vec::new(), None, None);
        let left = px(size::INSET + size::PAD);
        let width = px(size::WIDTH - 2.0 * size::PAD);
        let mut y = px(size::INSET + size::HEAD + size::TOP);
        // The Attention strip, above the rows: the Agents that need the
        // user, in the Sidebar's order.
        let (mut strip, mut entries) = (None, Vec::new());
        let waiting: Vec<u32> = self.ids().into_iter().filter(|&id| self.needs(id)).collect();
        if !waiting.is_empty() {
            let top = y;
            y += px(size::STRIP_PAD) + px(size::STRIP_HEAD);
            for id in waiting {
                entries.push((id, Rect { x: left + px(size::STRIP_PAD), y, width: width - 2 * px(size::STRIP_PAD), height: px(size::ENTRY) }));
                y += px(size::ENTRY);
            }
            y += px(size::STRIP_PAD);
            strip = Some(Rect { x: left, y: top, width, height: y - top });
            y += px(size::STRIP_GAP);
        }
        (self.strip, self.entries) = (strip, entries);
        let pinned = |row: &Node| self.sidebar.pinned.iter().any(|&id| row.contains(id));
        // A Terminal dragged leaves its row, and room is left where it would
        // go: none over a Pane, which it would join.
        let dragged = self.drag.map(|drag| drag.id);
        let wanted = self.drag.and_then(|drag| match drag.drop {
            Some(Drop::Row { at }) => Some((at as usize - 1, drag)),
            Some(Drop::Pane { .. }) => None,
            None => drag.home.map(|home| (home, drag)),
        });
        let rows: Vec<(usize, bool, Vec<u32>)> = self
            .sidebar
            .rows
            .iter()
            .enumerate()
            .filter_map(|(i, row)| {
                let mut ids = Vec::new();
                row.terminals(&mut ids);
                ids.retain(|&id| Some(id) != dragged);
                (!ids.is_empty()).then(|| (i, pinned(row), ids))
            })
            .collect();
        // How far the room has moved the rows after it down.
        let mut shift = 0;
        let leave_room = |y: &mut i32, shift: &mut i32, room: &mut Option<Rect>, drag: &Drag| {
            *room = Some(Rect { x: left, y: *y, width, height: drag.size.1 });
            *y += drag.size.1;
            *shift += drag.size.1;
        };
        let mut last_pinned = None;
        for k in 0..=rows.len() {
            let here = rows.get(k);
            let wanted_here = wanted.filter(|&(slot, _)| slot == k).map(|(_, drag)| drag);
            // Room for a pinned row is left above the rule, for another below.
            if let Some(drag) = wanted_here.filter(|drag| drag.pinned) {
                leave_room(&mut y, &mut shift, &mut room, &drag);
            }
            if last_pinned == Some(true) && here.is_some_and(|row| !row.1) {
                rule = Some(Rect { x: left + px(10.0), y: y + px(6.0), width: width - px(20.0), height: px(1.0).max(1) });
                y += px(size::RULE);
            }
            if let Some(drag) = wanted_here.filter(|drag| !drag.pinned) {
                leave_room(&mut y, &mut shift, &mut room, &drag);
            }
            let Some((i, row_pinned, ids)) = here else { break };
            let split = ids.len() > 1;
            if split {
                y += px(size::SPLIT_GAP);
            }
            let top = y;
            let (x, w) = if split { (left + px(size::INDENT), width - px(size::INDENT)) } else { (left, width) };
            for &id in ids {
                let height = px(size::ROW_Y * 2.0 + size::TITLE) + if self.message(id).is_empty() { 0 } else { px(size::MESSAGE) };
                lines.push(Line { id, rect: Rect { x, y, width: w, height }, split: split.then_some(*i) });
                y += height;
            }
            slots.push((f64::from(top + y) / 2.0 - f64::from(shift), *row_pinned));
            if split {
                y += px(size::SPLIT_GAP);
            }
            last_pinned = Some(*row_pinned);
        }
        (self.lines, self.slots, self.rule, self.room) = (lines, slots, rule, room);
        self.lay_out_main();
    }

    /// Moves each row a step nearer where it is laid out, for a frame drawn
    /// `now`: whether any is still on its way.
    pub fn glide(&mut self, now: Instant) -> bool {
        let step = self.glided.map_or(1.0 / 120.0, |then| now.saturating_duration_since(then).as_secs_f64()).min(1.0 / 30.0);
        let pull = 1.0 - (-step / GLIDE).exp();
        let lines = &self.lines;
        self.drawn.retain(|id, _| lines.iter().any(|line| line.id == *id));
        let mut moving = false;
        for line in &self.lines {
            let to = (f64::from(line.rect.x), f64::from(line.rect.y));
            let drawn = self.drawn.entry(line.id).or_insert(to);
            let (dx, dy) = (to.0 - drawn.0, to.1 - drawn.1);
            if dx.abs() < 0.5 && dy.abs() < 0.5 {
                *drawn = to;
            } else {
                *drawn = (drawn.0 + dx * pull, drawn.1 + dy * pull);
                moving = true;
            }
        }
        self.glided = moving.then_some(now);
        moving
    }

    /// Where a row is drawn now.
    fn drawn(&self, line: &Line) -> Rect {
        let (x, y) = self.drawn.get(&line.id).copied().unwrap_or((f64::from(line.rect.x), f64::from(line.rect.y)));
        Rect { x: x.round() as i32, y: y.round() as i32, ..line.rect }
    }

    /// What a Terminal's row shows, drawn at `rect`: over the row keys go
    /// to, or an unseen Agent's, a tint; an Agent's Status and message.
    fn row<'a>(&'a self, id: u32, rect: Rect, theme: &Theme, marks: &mut Vec<Mark<'a>>) {
        let px = |points: f64| (points * self.scale).round() as i32;
        let chrome = &theme.chrome;
        let filled = |rect: Rect, radius: f64, color: Rgba| Mark::Rect { x: rect.x, y: rect.y, width: rect.width.max(0) as u16, height: rect.height.max(0) as u16, radius: px(radius) as u16, color };
        let unseen = self.needs(id);
        let hue = self.status(id).map(|s| chrome.status[s]);
        if self.focus() == Some(id) {
            marks.push(filled(rect, size::ROW_RADIUS, chrome.focus));
        } else if unseen && let Some([r, g, b]) = hue {
            marks.push(filled(rect, size::ROW_RADIUS, [r, g, b, 26]));
        }
        let (x, y) = (rect.x + px(size::ROW_X), rect.y + px(size::ROW_Y));
        if let Some(rgb @ [r, g, b]) = hue {
            let dot = Rect { x: x + px((size::MARK - size::DOT) / 2.0), y: y + px(4.0), width: px(size::DOT), height: px(size::DOT) };
            if unseen {
                let halo = Rect { x: dot.x - px(3.0), y: dot.y - px(3.0), width: dot.width + px(6.0), height: dot.height + px(6.0) };
                marks.push(filled(halo, size::DOT / 2.0 + 3.0, [r, g, b, 61]));
            }
            status_dot(dot, rgb, self.guessed(id), self.scale, marks);
        }
        let text_x = x + px(size::MARK + size::GAP);
        let room = (rect.x + rect.width - px(size::ROW_X) - text_x).max(0) as u16;
        marks.push(Mark::Label { text: self.name(id), style: Style::Title, x: text_x, y: y + px(size::TITLE_BASE), width: room, align: Align::Start, color: chrome.label });
        let message = self.message(id);
        if !message.is_empty() {
            let color = if unseen { chrome.label } else { chrome.secondary };
            marks.push(Mark::Label { text: Cow::Borrowed(message), style: Style::Message, x: text_x, y: y + px(size::TITLE + size::MESSAGE_BASE), width: room, align: Align::Start, color });
        }
    }

    /// The Attention strip: a card with a heading that counts the Agents
    /// that need the user, and an entry for each with its Status.
    fn strip_marks<'a>(&'a self, theme: &Theme, marks: &mut Vec<Mark<'a>>) {
        let Some(card) = self.strip else { return };
        let px = |points: f64| (points * self.scale).round() as i32;
        let chrome = &theme.chrome;
        let filled = |rect: Rect, radius: f64, color: Rgba| Mark::Rect { x: rect.x, y: rect.y, width: rect.width.max(0) as u16, height: rect.height.max(0) as u16, radius: px(radius) as u16, color };
        // A hairline ring around the card, then the card.
        let ring = px(0.5).max(1);
        marks.push(filled(Rect { x: card.x - ring, y: card.y - ring, width: card.width + 2 * ring, height: card.height + 2 * ring }, size::STRIP_RADIUS + 0.5, chrome.rule));
        let [r, g, b] = chrome.card;
        marks.push(filled(card, size::STRIP_RADIUS, [r, g, b, 255]));
        let count = self.entries.len();
        let heading = if count == 1 { Cow::Borrowed("1 Agent needs you") } else { Cow::Owned(format!("{count} Agents need you")) };
        let (x, room) = (card.x + px(size::STRIP_PAD + size::ENTRY_X), (card.width - 2 * px(size::STRIP_PAD + size::ENTRY_X)).max(0) as u16);
        marks.push(Mark::Label { text: heading, style: Style::Caption, x, y: card.y + px(size::STRIP_PAD + size::STRIP_HEAD_BASE), width: room, align: Align::Start, color: chrome.secondary });
        for &(id, entry) in &self.entries {
            let x = entry.x + px(size::ENTRY_X);
            let hue = self.status(id).map(|s| chrome.status[s]);
            if let Some(rgb) = hue {
                let dot = Rect { x: x + px((size::MARK - size::DOT) / 2.0), y: entry.y + px((size::ENTRY - size::DOT) / 2.0), width: px(size::DOT), height: px(size::DOT) };
                status_dot(dot, rgb, self.guessed(id), self.scale, marks);
            }
            let text_x = x + px(size::MARK + size::GAP);
            let end = entry.x + entry.width - px(size::ENTRY_X);
            let status_x = end - px(size::ENTRY_STATUS);
            let baseline = entry.y + px(size::ENTRY_BASE);
            marks.push(Mark::Label { text: self.name(id), style: Style::Entry, x: text_x, y: baseline, width: (status_x - px(size::GAP) - text_x).max(0) as u16, align: Align::Start, color: chrome.label });
            if let (Some(facts), Some(color)) = (self.agent(id), hue) {
                marks.push(Mark::Label { text: Cow::Borrowed(&facts.status), style: Style::Note, x: status_x, y: baseline, width: px(size::ENTRY_STATUS) as u16, align: Align::End, color });
            }
        }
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
    pub fn name(&self, id: u32) -> Cow<'_, str> {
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

    /// Whether an Agent's Status was guessed, not reported.
    fn guessed(&self, id: u32) -> bool {
        self.agent(id).is_some_and(|facts| facts.inferred)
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
        self.strip_marks(theme, &mut marks);
        let focus = self.focus();
        // The bracket that joins a Split's rows, where they are drawn.
        let mut i = 0;
        while i < self.lines.len() {
            let Some(split) = self.lines[i].split else {
                i += 1;
                continue;
            };
            let rows: Vec<Rect> = self.lines[i..].iter().take_while(|line| line.split == Some(split)).map(|line| self.drawn(line)).collect();
            i += rows.len();
            let (first, last) = (rows[0], rows[rows.len() - 1]);
            let x = first.x - px(size::INDENT) + px(size::BRACKET);
            let (top, bottom) = (first.y + px(size::TICK), last.y + px(size::TICK));
            marks.push(rect(Rect { x, y: top, width: px(1.5), height: bottom - top + px(1.5) }, 0.0, chrome.bracket));
            for row in &rows {
                marks.push(rect(Rect { x, y: row.y + px(size::TICK), width: px(6.0), height: px(1.5) }, 0.0, chrome.bracket));
            }
        }
        for line in &self.lines {
            self.row(line.id, self.drawn(line), theme, &mut marks);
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
            marks.push(Mark::Label { text: self.name(shown.id), style: Style::Message, x: header.x + px(30.0), y: header.y + px(size::HEADER / 2.0 + 4.0), width: room, align: Align::Center, color });
        }
        // The Main area's title: what it shows.
        let main_x = px(SIDE);
        let main_width = (self.size.0 as i32 - main_x).max(0);
        let names: Vec<Cow<'_, str>> = self.shown.iter().map(|shown| self.name(shown.id)).collect();
        if !names.is_empty() {
            let text = Cow::Owned(names.join(" \u{b7} "));
            let room = (main_width - 2 * px(20.0)).max(0) as u16;
            marks.push(Mark::Label { text, style: Style::Heading, x: main_x + px(20.0), y: px(size::TITLE_BAR / 2.0 + 4.5), width: room, align: Align::Center, color: chrome.label });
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
            if let Some(Drop::Pane { zone, .. }) = drag.drop {
                let [r, g, b] = theme.cursor;
                marks.push(Mark::Rect { x: zone.x, y: zone.y, width: zone.width.max(0) as u16, height: zone.height.max(0) as u16, radius: px(10.0) as u16, color: [r, g, b, 0x33] });
            }
            // The row taken up, under the pointer, casting a shadow.
            let rect = Rect { x: (drag.at.0 - drag.grab.0).round() as i32, y: (drag.at.1 - drag.grab.1).round() as i32, width: drag.size.0, height: drag.size.1 };
            let (width, height, radius) = (rect.width.max(0) as u16, rect.height.max(0) as u16, px(size::ROW_RADIUS) as u16);
            marks.push(Mark::Shadow { x: rect.x, y: rect.y + px(6.0), width, height, radius, soft: px(14.0) as u16, color: theme.chrome.shadow });
            let [r, g, b] = theme.chrome.lifted;
            marks.push(Mark::Rect { x: rect.x, y: rect.y, width, height, radius, color: [r, g, b, 255] });
            self.row(drag.id, rect, theme, &mut marks);
        }
        marks
    }

    /// Where each row is drawn, a line each: `row <id> <x> <y> <width>
    /// <height>`, in pixels.
    pub fn describe(&self) -> String {
        // `strip <id> ...`: the entry in the Attention strip that points to
        // Terminal <id>.
        let mut text: String = self.entries.iter().map(|(id, rect)| format!("strip {id} {rect}\n")).collect();
        text.extend(self.lines.iter().map(|line| format!("row {} {}\n", line.id, line.rect)));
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
            Some(Drop::Row { at }) => text += &format!("drop {at} {}\n", self.room.unwrap_or_default()),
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

/// An Agent's Status as a dot of its color at `dot`: whole when the Agent
/// reported it; when it was guessed, a ring of beads a point wider, as a
/// dotted border draws it.
fn status_dot(dot: Rect, [r, g, b]: Rgb, guessed: bool, scale: f64, marks: &mut Vec<Mark<'_>>) {
    let (color, side) = ([r, g, b, 255], dot.width.max(0) as u16);
    if !guessed {
        marks.push(Mark::Rect { x: dot.x, y: dot.y, width: side, height: side, radius: side / 2, color });
        return;
    }
    // An even number of pixels across, so that each bead is round.
    let bead = 2.0 * (0.8 * scale).round().max(1.0);
    let middle = (f64::from(dot.x) + f64::from(side) / 2.0, f64::from(dot.y) + f64::from(side) / 2.0);
    let ring = (f64::from(side) + scale - bead) / 2.0;
    // As many as a dotted border of 1.6 points spaces, as far apart as wide.
    let beads = (std::f64::consts::TAU * ring / (3.2 * scale)).round().max(4.0);
    for i in 0..beads as u16 {
        let angle = std::f64::consts::TAU * f64::from(i) / beads - std::f64::consts::FRAC_PI_2;
        let (x, y) = (middle.0 + ring * angle.cos() - bead / 2.0, middle.1 + ring * angle.sin() - bead / 2.0);
        let width = bead as u16;
        marks.push(Mark::Rect { x: x.round() as i32, y: y.round() as i32, width, height: width, radius: width / 2, color });
    }
}
