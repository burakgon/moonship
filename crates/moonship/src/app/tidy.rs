//! What a window does to keep its list tidy and to find notifications
//! again: it asks the computers off its own thread, says what it did with a
//! way to undo it, holds the bell's list of the computer in front and the
//! page of archived workspaces, and rings what is new as the settings say.
//!
//! The toast and the two floating lists are drawn here, plainly and in one
//! place, for the `look` part to give its own face.

use super::card::{self, Paint, tint};
use super::connection::Connection;
use super::glyphs::Style;
use super::icons::Icon;
use super::renderer::{Align, Mark};
use super::sidebar::Rect;
use super::theme::Theme;
use crate::notifications::{Kind, Read, Rings, Ways};
use crate::wire::{self, Reply, Request};
use desktop::window::{self, Event, KeyKind, MouseKind, Pointer, View, Waker};
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// Asks a computer what `words` say to its list: its JSON answer, or why
/// not. Blocks: called off the window's thread.
pub fn ask(connection: &Connection, words: &[String]) -> Result<String, String> {
    let mut stream = connection.stream(false).map_err(|_| "Cannot reach this computer.".to_owned())?;
    let lost = |_| "This computer did not answer.".to_owned();
    stream.set_read_timeout(Some(Duration::from_secs(10))).map_err(lost)?;
    wire::send(&mut stream, &Request::List(words.to_vec()).encode()).map_err(lost)?;
    match Reply::decode(&wire::receive(&mut stream, wire::MAX_FRAME).map_err(lost)?) {
        Some(Reply::Text { text }) => Ok(text),
        Some(Reply::Failed { reason }) if reason == "malformed request" => Err(format!("{} runs a Moonship before 0.29, which cannot do this.", connection.name())),
        Some(Reply::Failed { reason }) => Err(reason),
        _ => Err("This computer did not answer.".into()),
    }
}

/// Asks each in turn on a thread of its own, and tells the first refusal.
pub fn send(asks: Vec<(Connection, Vec<String>)>, waker: Waker) -> mpsc::Receiver<Result<(), String>> {
    let (tx, rx) = mpsc::channel();
    let spawned = std::thread::Builder::new().name("list".into()).spawn(move || {
        let mut told = Ok(());
        for (connection, words) in &asks {
            if let Err(reason) = ask(connection, words) {
                told = Err(reason);
                break;
            }
        }
        let _ = tx.send(told);
        waker.wake();
    });
    if spawned.is_err() {
        let (tx, failed) = mpsc::channel();
        let _ = tx.send(Err("Could not ask the computer.".to_owned()));
        return failed;
    }
    rx
}

/// What was done last, said at the window's foot, with a way to undo it.
pub struct Toast {
    pub words: String,
    pub undo: Vec<(Connection, Vec<String>)>,
    pub until: Instant,
    /// It tells that something could not be done.
    pub failed: bool,
    over: Option<bool>,
}

/// How long a toast stays.
pub const STAYS: Duration = Duration::from_secs(6);

impl Toast {
    pub fn new(words: String, undo: Vec<(Connection, Vec<String>)>) -> Toast {
        Toast { words, undo, until: Instant::now() + STAYS, failed: false, over: None }
    }

    pub fn failed(words: String) -> Toast {
        Toast { failed: true, ..Toast::new(words, Vec::new()) }
    }

    /// Where it stands: at the right of the card, over the bar at the
    /// window's bottom; and its Undo.
    fn lay_out(&self, size: (usize, usize), scale: f64, above: i32) -> (Rect, Option<Rect>) {
        let px = |n: f64| (n * scale).round() as i32;
        let words = (Style::Message.wide(&self.words) * scale).ceil() as i32;
        let undo = if self.undo.is_empty() { 0 } else { (Style::Entry.wide("Undo") * scale).ceil() as i32 + px(24.) };
        let width = (words + undo + px(32.)).min(size.0 as i32 - px(24.)).max(0);
        let height = px(40.);
        let card = Rect { x: size.0 as i32 - px(16.) - width, y: above - px(12.) - height, width, height };
        let button = (undo > 0).then(|| Rect { x: card.x + card.width - px(6.) - undo, y: card.y + px(6.), width: undo, height: card.height - px(12.) });
        (card, button)
    }

    /// A press on it: whether it was on Undo, or on it at all.
    pub fn input(&mut self, event: &Event, size: (usize, usize), scale: f64, above: i32, view: View) -> Option<bool> {
        let (card, undo) = self.lay_out(size, scale, above);
        let Event::Mouse(mouse) = event else { return None };
        let on_undo = undo.is_some_and(|r| r.contains(mouse.x, mouse.y));
        let inside = card.contains(mouse.x, mouse.y);
        match mouse.kind {
            MouseKind::Moved => {
                let over = inside.then_some(on_undo);
                if over != self.over {
                    self.over = over;
                    view.request_frame();
                }
                if inside {
                    // Held while the pointer is on it.
                    self.until = Instant::now() + STAYS;
                    window::set_pointer(if on_undo { Pointer::Link } else { Pointer::Arrow });
                }
                None
            }
            MouseKind::Down if inside => Some(on_undo),
            MouseKind::Up if inside => Some(false),
            _ => None,
        }
    }

    pub fn draw(&self, size: (usize, usize), scale: f64, above: i32, theme: &Theme, marks: &mut Vec<Mark<'_>>) {
        let (card, undo) = self.lay_out(size, scale, above);
        let c = &theme.chrome;
        frame(card, 10., scale, theme, marks);
        let mut p = Paint { marks, scale };
        let x = card.x + p.px(14.);
        let end = undo.map_or(card.x + card.width - p.px(14.), |r| r.x - p.px(8.));
        let ink = if self.failed { theme.status_label("error") } else { c.label };
        p.text(Rect { x, width: end - x, ..card }, &self.words, Style::Message, Align::Start, ink);
        if let Some(r) = undo {
            if self.over == Some(true) {
                p.fill(r, 7., c.hover);
            }
            p.text(r, "Undo", Style::Entry, Align::Center, theme.accent());
        }
    }

    pub fn describe(&self, size: (usize, usize), scale: f64, above: i32) -> String {
        let (card, undo) = self.lay_out(size, scale, above);
        let mut out = format!("toast list {card} | {}\n", self.words);
        if let Some(r) = undo {
            out.push_str(&format!("button toast-undo {r} Undo\n"));
        }
        out
    }
}

/// A floating card's ground: its shadow, its edge and its face.
pub fn frame(card: Rect, radius: f64, scale: f64, theme: &Theme, marks: &mut Vec<Mark<'_>>) {
    let px = |points: f64| (points * scale).round() as i32;
    let far = if theme.is_dark() { [0, 0, 0, 0xb3] } else { [0x14, 0x1e, 0x3c, 0x38] };
    marks.push(Mark::Shadow { x: card.x, y: card.y + px(12.), width: card.width.max(0) as u16, height: card.height.max(0) as u16, radius: px(radius) as u16, soft: px(40.) as u16, color: far });
    let ring = px(0.5).max(1);
    marks.push(card::filled(Rect { x: card.x - ring, y: card.y - ring, width: card.width + 2 * ring, height: card.height + 2 * ring }, radius + 0.5, scale, theme.chrome.edge));
    marks.push(card::filled(card, radius, scale, tint(theme.chrome.card, 0xff)));
}

/// The notifications of the computer in front, as last asked.
#[derive(Default)]
pub struct Notices {
    pub computer: String,
    /// The revision the Sidebar told when they were last asked.
    asked: Option<u64>,
    asking: Option<mpsc::Receiver<(u64, Result<String, String>)>>,
    /// Newest first.
    pub list: Vec<Read>,
    pub unread: usize,
    pub failed: Option<String>,
    pub loaded: bool,
    /// The newest number rung, of those another part posted: none before
    /// the first answer, which rings nothing.
    rung: Option<u64>,
}

impl Notices {
    /// Asks again where the computer in front, or what it told of them,
    /// changed.
    pub fn tend(&mut self, connection: &Connection, revision: u64, waker: &Waker) {
        if self.computer != connection.name() {
            *self = Notices { computer: connection.name().to_owned(), ..Notices::default() };
        }
        if self.asking.is_some() || self.asked == Some(revision) {
            return;
        }
        self.asked = Some(revision);
        let (tx, rx) = mpsc::channel();
        let (connection, waker) = (connection.clone(), waker.clone());
        let spawned = std::thread::Builder::new().name("notifications".into()).spawn(move || {
            let _ = tx.send((revision, ask(&connection, &["notifications".into()])));
            waker.wake();
        });
        if spawned.is_ok() {
            self.asking = Some(rx);
        }
    }

    /// Asks again at once, as Try Again does.
    pub fn again(&mut self) {
        self.asked = None;
        self.failed = None;
    }

    /// Takes in an answer that came: the notifications posted by another
    /// part that are new and unread, for the window to ring.
    pub fn take(&mut self) -> Vec<Read> {
        let Some(rx) = &self.asking else { return Vec::new() };
        let Ok((_, told)) = rx.try_recv() else { return Vec::new() };
        self.asking = None;
        match told.and_then(|text| crate::notifications::parse(&text).ok_or_else(|| "The list did not read.".to_owned())) {
            Ok((unread, list)) => {
                let newest = list.iter().map(|n| n.number).max().unwrap_or(0);
                let ring: Vec<Read> = match self.rung {
                    Some(rung) => list.iter().filter(|n| n.number > rung && !n.read && matches!(n.kind, Kind::Checks | Kind::Tasks)).cloned().collect(),
                    None => Vec::new(),
                };
                self.rung = Some(newest.max(self.rung.unwrap_or(0)));
                (self.list, self.unread, self.failed, self.loaded) = (list, unread, None, true);
                ring
            }
            Err(reason) => {
                self.failed = Some(reason);
                Vec::new()
            }
        }
    }

    pub fn asking(&self) -> bool {
        self.asking.is_some()
    }
}

/// The ways a notification of a kind rings now: none of a muted workspace,
/// and in the quiet hours only the Dock's number.
pub fn ways(rings: &Rings, kind: Kind, muted: bool, now: u64) -> Ways {
    if muted {
        return Ways::default();
    }
    let ways = rings.ways(kind);
    let minute = ((now as i64 + super::new_tab::offset()).rem_euclid(24 * 3600) / 60) as u16;
    if rings.quiet_at(minute) { Ways::default().with(Ways::DOCK, ways.has(Ways::DOCK)) } else { ways }
}

/// What a floating list has under the pointer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Spot {
    /// Mark All Read, or Try Again.
    Head,
    Row(usize),
    /// A row's second button: Delete… of an archived workspace.
    Other(usize),
}

/// What a press on a floating list did.
pub enum Outcome {
    Stay,
    Close,
    /// A press it leaves to what is under it.
    Through,
    Head,
    Row(usize),
    Other(usize),
    /// The menu of a row.
    Menu(usize),
}

/// What a floating list shows a row as.
pub struct Line {
    pub icon: Icon,
    pub ink: Option<[u8; 3]>,
    pub title: String,
    pub end: String,
    pub under: String,
    pub unread: bool,
    /// The words of its buttons at its end, if it has any.
    pub buttons: Vec<&'static str>,
}

/// A list that floats over the window: the bell's, over the bar at its
/// bottom, or the archived workspaces', over the card.
pub struct Floating {
    /// The button it opened from, if it points at one.
    pub anchor: Option<Rect>,
    pub title: &'static str,
    /// What the head's button says: none for no button.
    pub head: Option<&'static str>,
    /// What it says with nothing to list: a line, and one under it.
    pub empty: (&'static str, &'static str),
    top: f64,
    hover: Option<Spot>,
}

/// Sizes, in points.
const WIDE: f64 = 400.;
const HEAD: f64 = 44.;
const ROW: f64 = 54.;

struct Laid {
    card: Rect,
    head: Rect,
    button: Option<Rect>,
    view: Rect,
    rows: Vec<Rect>,
    full: i32,
}

impl Floating {
    pub fn new(anchor: Option<Rect>, title: &'static str, empty: (&'static str, &'static str)) -> Floating {
        Floating { anchor, title, head: None, empty, top: 0., hover: None }
    }

    fn lay_out(&self, lines: &[Line], size: (usize, usize), scale: f64, above: i32) -> Laid {
        let px = |n: f64| (n * scale).round() as i32;
        let w = size.0 as i32;
        let width = px(WIDE).min(w - px(24.)).max(0);
        let full = px(ROW) * lines.len().max(2) as i32;
        let (x, bottom) = match self.anchor {
            Some(anchor) => ((anchor.x - px(8.)).clamp(px(12.), (w - px(12.) - width).max(px(12.))), above - px(10.)),
            None => ((w - width) / 2, above - px(60.)),
        };
        let room = (bottom - px(52.)).max(px(HEAD + ROW));
        let height = (px(HEAD) + px(1.) + full).min(room);
        let card = Rect { x, y: bottom - height, width, height };
        let head = Rect { height: px(HEAD), ..card };
        let button = self.head.map(|words| {
            let wide = (Style::Entry.wide(words) * scale).ceil() as i32 + px(20.);
            Rect { x: card.x + card.width - px(8.) - wide, y: head.y + (head.height - px(28.)) / 2, width: wide, height: px(28.) }
        });
        let view = Rect { x: card.x, y: head.y + head.height + px(1.), width: card.width, height: (card.height - head.height - px(1.)).max(0) };
        let mut y = view.y - (self.top * scale).round() as i32;
        let rows = lines
            .iter()
            .map(|_| {
                let r = Rect { x: card.x, y, width: card.width, height: px(ROW) };
                y += px(ROW);
                r
            })
            .collect();
        Laid { card, head, button, view, rows, full }
    }

    fn buttons(line: &Line, r: Rect, scale: f64) -> Vec<Rect> {
        let px = |n: f64| (n * scale).round() as i32;
        let mut end = r.x + r.width - px(12.);
        line.buttons
            .iter()
            .map(|words| {
                let wide = (Style::Entry.wide(words) * scale).ceil() as i32 + px(20.);
                end -= wide;
                let b = Rect { x: end, y: r.y + (r.height - px(28.)) / 2, width: wide, height: px(28.) };
                end -= px(6.);
                b
            })
            .collect()
    }

    fn at(&self, laid: &Laid, lines: &[Line], x: f64, y: f64, scale: f64) -> Option<Spot> {
        if laid.button.is_some_and(|r| r.contains(x, y)) {
            return Some(Spot::Head);
        }
        if !laid.view.contains(x, y) {
            return None;
        }
        let at = laid.rows.iter().position(|r| r.contains(x, y))?;
        let line = lines.get(at)?;
        match Floating::buttons(line, laid.rows[at], scale).iter().position(|b| b.contains(x, y)) {
            Some(1) => Some(Spot::Other(at)),
            _ => Some(Spot::Row(at)),
        }
    }

    pub fn input(&mut self, event: &Event, lines: &[Line], size: (usize, usize), scale: f64, above: i32, view: View) -> Outcome {
        let laid = self.lay_out(lines, size, scale, above);
        match event {
            Event::Key(key) if key.kind == Some(KeyKind::Down) && !key.composing && key.code == 0x35 => return Outcome::Close,
            Event::Scroll(scroll) if laid.card.contains(scroll.x, scroll.y) => {
                let by = if scroll.precise { scroll.dy / scale } else { scroll.dy * ROW };
                let room = f64::from((laid.full - laid.view.height).max(0)) / scale;
                self.top = (self.top - by).clamp(0., room);
                view.request_frame();
            }
            Event::Left => self.hover = None,
            Event::Mouse(mouse) => {
                let spot = self.at(&laid, lines, mouse.x, mouse.y, scale);
                let inside = laid.card.contains(mouse.x, mouse.y);
                match mouse.kind {
                    MouseKind::Moved => {
                        window::set_pointer(if spot.is_some() { Pointer::Link } else { Pointer::Arrow });
                        if self.hover != spot {
                            self.hover = spot;
                            view.request_frame();
                        }
                        if !inside {
                            return Outcome::Through;
                        }
                    }
                    MouseKind::Down if !inside => {
                        // Its own button puts it away; another lets it go.
                        return if self.anchor.is_some_and(|r| r.contains(mouse.x, mouse.y)) { Outcome::Close } else { Outcome::Through };
                    }
                    MouseKind::Down if mouse.button == 1 || mouse.modifiers & desktop::window::modifiers::CONTROL != 0 => {
                        if let Some(Spot::Row(at) | Spot::Other(at)) = spot {
                            return Outcome::Menu(at);
                        }
                    }
                    MouseKind::Down => match spot {
                        Some(Spot::Head) => return Outcome::Head,
                        Some(Spot::Row(at)) => return Outcome::Row(at),
                        Some(Spot::Other(at)) => return Outcome::Other(at),
                        None => {}
                    },
                    MouseKind::Up if !inside => return Outcome::Through,
                    _ => {}
                }
            }
            _ => {}
        }
        Outcome::Stay
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw(&self, lines: &[Line], aside: &str, failed: Option<&str>, size: (usize, usize), scale: f64, above: i32, theme: &Theme, marks: &mut Vec<Mark<'_>>) {
        let laid = self.lay_out(lines, size, scale, above);
        let c = &theme.chrome;
        frame(laid.card, 12., scale, theme, marks);
        let mut p = Paint { marks, scale };
        let hair = p.px(1.).max(1);
        let head = laid.head;
        let end = laid.button.map_or(head.x + head.width - p.px(16.), |r| r.x - p.px(8.));
        let words = Rect { x: head.x + p.px(16.), width: end - head.x - p.px(16.), ..head };
        p.text(words, self.title, Style::Title, Align::Start, c.label);
        let title_w = (Style::Title.wide(self.title) * scale).ceil() as i32 + p.px(8.);
        p.text(Rect { x: words.x + title_w, width: (words.width - title_w).max(0), ..words }, aside, Style::Quiet, Align::Start, c.secondary);
        if let (Some(r), Some(said)) = (laid.button, self.head) {
            if self.hover == Some(Spot::Head) {
                p.fill(r, 7., c.hover);
            }
            p.text(r, said, Style::Entry, Align::Center, if self.hover == Some(Spot::Head) { c.label } else { c.secondary });
        }
        p.fill(Rect { x: head.x, y: head.y + head.height, width: head.width, height: hair }, 0., c.rule);
        if lines.is_empty() {
            let (line, under) = match failed {
                Some(reason) => (reason, "Try again in a moment."),
                None => self.empty,
            };
            let mid = laid.view.y + laid.view.height / 2;
            let x = laid.card.x + p.px(24.);
            let width = laid.card.width - p.px(48.);
            p.text(Rect { x, y: mid - p.px(22.), width, height: p.px(20.) }, line, Style::Title, Align::Center, if failed.is_some() { theme.status_label("error") } else { c.secondary });
            p.text(Rect { x, y: mid + p.px(2.), width, height: p.px(18.) }, under, Style::Message, Align::Center, c.tertiary);
            return;
        }
        p.marks.push(Mark::Clip(Some(laid.view)));
        for (at, (line, r)) in lines.iter().zip(&laid.rows).enumerate() {
            if r.y + r.height < laid.view.y || r.y > laid.view.y + laid.view.height {
                continue;
            }
            if at > 0 {
                p.fill(Rect { x: r.x + p.px(16.), y: r.y, width: r.width - p.px(32.), height: hair }, 0., c.rule);
            }
            if matches!(self.hover, Some(Spot::Row(n) | Spot::Other(n)) if n == at) {
                p.fill(Rect { x: r.x + p.px(6.), y: r.y + p.px(3.), width: r.width - p.px(12.), height: r.height - p.px(6.) }, 8., c.hover);
            }
            if line.unread {
                let dot = p.px(6.);
                p.fill(Rect { x: r.x + p.px(8.), y: r.y + p.px(17.), width: dot, height: dot }, 3., tint(theme.accent(), 0xff));
            }
            let icon = Rect { x: r.x + p.px(18.), y: r.y + p.px(8.), width: p.px(16.), height: p.px(22.) };
            p.sized(icon, line.icon, 15., line.ink.unwrap_or(c.secondary));
            let buttons = Floating::buttons(line, *r, scale);
            let x = r.x + p.px(44.);
            let end = buttons.last().map_or(r.x + r.width - p.px(14.), |b| b.x - p.px(8.));
            let upper = Rect { x, y: r.y + p.px(8.), width: end - x, height: p.px(20.) };
            let end_w = if line.end.is_empty() { 0 } else { (Style::Age.wide(&line.end) * scale).ceil() as i32 + 1 };
            p.text(Rect { x: upper.x + upper.width - end_w, width: end_w, ..upper }, &line.end, Style::Age, Align::End, c.tertiary);
            p.text(Rect { width: upper.width - end_w - p.px(8.), ..upper }, &line.title, Style::Tab, Align::Start, if line.unread { c.label } else { c.secondary });
            let lower = Rect { x, y: r.y + p.px(29.), width: end - x, height: p.px(16.) };
            p.text(lower, &line.under, Style::Note, Align::Start, c.tertiary);
            for (n, (b, words)) in buttons.iter().zip(&line.buttons).enumerate() {
                let lit = self.hover == Some(if n == 0 { Spot::Row(at) } else { Spot::Other(at) });
                p.fill(*b, 7., if lit { c.hover } else { tint(c.secondary, 0x18) });
                p.text(*b, words, Style::Entry, Align::Center, c.label);
            }
        }
        p.marks.push(Mark::Clip(None));
    }

    pub fn describe(&self, name: &str, lines: &[Line], size: (usize, usize), scale: f64, above: i32) -> String {
        use std::fmt::Write as _;
        let laid = self.lay_out(lines, size, scale, above);
        let mut out = String::new();
        let _ = writeln!(out, "{name} popover {} | {}", laid.card, self.title);
        if let (Some(r), Some(words)) = (laid.button, self.head) {
            let _ = writeln!(out, "button {name}-head {r} {words}");
        }
        if lines.is_empty() {
            let _ = writeln!(out, "{name}-empty | {} | {}", self.empty.0, self.empty.1);
        }
        for (at, (line, r)) in lines.iter().zip(&laid.rows).enumerate() {
            let seen = if r.y >= laid.view.y && r.y + r.height <= laid.view.y + laid.view.height { "" } else { " hidden" };
            let _ = writeln!(out, "{name}-row {at} {r}{seen} {} | {} | {} | {}", if line.unread { "unread" } else { "read" }, line.title, line.end, line.under);
            for (b, words) in Floating::buttons(line, *r, scale).iter().zip(&line.buttons) {
                let _ = writeln!(out, "button {name}-row-{at} {b} {words}");
            }
        }
        out
    }
}

/// The icon and the ink of a notification's kind.
pub fn kind_icon(kind: Kind, theme: &Theme) -> (Icon, Option<[u8; 3]>) {
    let status = &theme.chrome.status;
    match kind {
        Kind::Done => (Icon::Complete, Some(status[3])),
        Kind::Asks => (Icon::Question, Some(status[2])),
        Kind::Failed => (Icon::Problem, Some(status[4])),
        Kind::Checks => (Icon::PullRequest, None),
        Kind::Tasks => (Icon::Clock, None),
    }
}

/// The bell's rows.
pub fn bell_lines(list: &[Read], theme: &Theme) -> Vec<Line> {
    let now = crate::core::seconds();
    list.iter()
        .map(|n| {
            let (icon, ink) = kind_icon(n.kind, theme);
            let under = [n.about.as_str(), n.body.lines().next().unwrap_or_default()].into_iter().filter(|said| !said.is_empty()).collect::<Vec<_>>().join(" · ");
            Line { icon, ink, title: n.title.clone(), end: crate::notifications::age(now, n.at), under, unread: !n.read, buttons: Vec::new() }
        })
        .collect()
}
