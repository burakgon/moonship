//! What a window does to keep its list tidy and to find notifications
//! again: it asks the computers off its own thread, says what it did with a
//! way to undo it, holds the bell's list of the computer in front and the
//! page of archived workspaces, and rings what is new as the settings say.
//!
//! The two floating lists and the card that asks until when wear the
//! window's one look: the bell's list is a pop-over over its button, the
//! archived workspaces a sheet over the dimmed window, the snooze a dialog.
//! What was done is said in the window's toast.

use super::card::{Paint, tint};
use super::look::{self as the, Float, Kind as Look, State};
use super::connection::Connection;
use super::glyphs::Style;
use super::icons::Icon;
use super::projects::Workspace;
use super::pull_marks;
use super::renderer::{Align, Mark};
use super::sidebar::Rect;
use super::theme::Theme;
use crate::notifications::{Kind, Read, Rings, Ways};
use crate::rows::Row;
use crate::wire::{self, Reply, Request};
use desktop::window::{self, Event, KeyKind, MouseKind, Pointer, View, Waker};
use std::sync::mpsc;
use std::time::Duration;

/// Asks a computer what `words` say to its list: its JSON answer, or why
/// not. Blocks: called off the window's thread.
pub fn ask(connection: &Connection, words: &[String]) -> Result<String, String> {
    // Times a person reads and types are this computer's: its offset is
    // learned here, off the thread that draws, before the first is shown.
    super::new_tab::learn_offset();
    // A Core before 0.31 knows no `kinds`: a computer that refused them
    // once is asked without them while this window runs.
    let kinds = words.iter().position(|word| word == crate::notifications::KINDS);
    if let Some(at) = kinds
        && older().contains(&connection.name().to_owned())
    {
        return ask(connection, &words[..at]);
    }
    let mut stream = connection.stream(false).map_err(|_| connection.unreachable())?;
    let lost = |_| SILENT.to_owned();
    stream.set_read_timeout(Some(Duration::from_secs(10))).map_err(lost)?;
    wire::send(&mut stream, &Request::List(words.to_vec()).encode()).map_err(lost)?;
    let answer = Reply::decode(&wire::receive(&mut stream, LARGEST_ANSWER).map_err(lost)?);
    // Its refusal, as 0.29 to 0.30.2 say it ("moonship list rows | …"),
    // is no fault: asked again without them, and remembered.
    if let Some(at) = kinds
        && matches!(&answer, Some(Reply::Failed { reason }) if reason.starts_with("moonship list "))
    {
        older().insert(connection.name().to_owned());
        return ask(connection, &words[..at]);
    }
    // The list's answers are small: 300 notifications clipped take a
    // megabyte at most, and anything far larger is no answer.
    match answer {
        Some(Reply::Text { text }) => Ok(text),
        Some(Reply::Failed { reason }) if reason == "malformed request" => Err(format!("{} runs a Moonship before 0.29, which cannot do this.", connection.name())),
        Some(Reply::Failed { reason }) => Err(reason),
        _ => Err(SILENT.into()),
    }
}

/// What is said of a computer that was reached and told nothing.
const SILENT: &str = "This computer did not answer.";

/// The computers whose Core refused `kinds`, by name, while this window
/// runs.
fn older() -> std::sync::MutexGuard<'static, std::collections::HashSet<String>> {
    static OLDER: std::sync::OnceLock<std::sync::Mutex<std::collections::HashSet<String>>> = std::sync::OnceLock::new();
    OLDER.get_or_init(Default::default).lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// The most a list's answer may take.
const LARGEST_ANSWER: usize = 8 << 20;

/// Asks each in turn on a thread of its own, and tells the first refusal.
/// One refused leaves the others to be asked, but of a computer that does
/// not answer: each would take as long again.
pub fn send(asks: Vec<(Connection, Vec<String>)>, waker: Waker) -> mpsc::Receiver<Result<(), String>> {
    let (tx, rx) = mpsc::channel();
    let spawned = std::thread::Builder::new().name("list".into()).spawn(move || {
        let (mut told, mut silent) = (Ok(()), Vec::new());
        for (connection, words) in &asks {
            if silent.contains(&connection.name()) {
                continue;
            }
            if let Err(reason) = ask(connection, words) {
                if reason == SILENT || reason == connection.unreachable() {
                    silent.push(connection.name());
                }
                told = told.and(Err(reason));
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

/// Asks a computer that is not in front for one thing, on a thread of its
/// own, and tells its refusal.
pub fn tell(connection: Connection, request: Request, waker: Waker) -> mpsc::Receiver<Result<(), String>> {
    let (tx, rx) = mpsc::channel();
    let failed = tx.clone();
    let spawned = std::thread::Builder::new().name("asks".into()).spawn(move || {
        let _ = tx.send(told(&connection, &request));
        waker.wake();
    });
    if spawned.is_err() {
        let _ = failed.send(Err("Could not ask the computer.".to_owned()));
    }
    rx
}

fn told(connection: &Connection, request: &Request) -> Result<(), String> {
    let mut stream = connection.stream(false).map_err(|_| connection.unreachable())?;
    let lost = |_| SILENT.to_owned();
    stream.set_read_timeout(Some(Duration::from_secs(10))).map_err(lost)?;
    wire::send(&mut stream, &request.encode()).map_err(lost)?;
    match Reply::decode(&wire::receive(&mut stream, LARGEST_ANSWER).map_err(lost)?) {
        Some(Reply::Failed { reason }) => Err(reason),
        Some(_) => Ok(()),
        None => Err(SILENT.into()),
    }
}

/// The notifications as a computer told them: how many are unread, and
/// the list, newest first.
type Told = (usize, Vec<Read>);

/// The notifications of a computer that a window is open for, as last
/// asked, and which rows are snoozed there.
#[derive(Default)]
pub struct Notices {
    pub computer: String,
    /// The revision the Sidebar told when they were last asked.
    asked: Option<u64>,
    /// Read off the window's thread.
    asking: Option<mpsc::Receiver<(u64, Result<Told, String>)>>,
    /// Newest first.
    pub list: Vec<Read>,
    pub unread: usize,
    pub failed: Option<String>,
    pub loaded: bool,
    /// The newest rung, of those another part posted, by its number and
    /// its second: none before the first answer, which rings nothing. One
    /// later by its second is new too, should the computer have begun its
    /// numbers anew.
    rung: Option<(u64, u64)>,
    /// The rows that were snoozed, each until when, as last told: none
    /// before that.
    snoozed: Option<Vec<(Row, u64)>>,
}

impl Notices {
    /// Those of a computer that a window came for now: what it has by then
    /// rings nothing.
    pub fn of(computer: &str) -> Notices {
        Notices { computer: computer.to_owned(), ..Notices::default() }
    }

    /// Whether an answer is on its way, or is still to be taken in.
    pub fn awaits(&self) -> bool {
        self.asking.is_some()
    }

    /// Takes in which rows are snoozed now: those whose time came since,
    /// and not by Bring Back Now.
    pub fn woken(&mut self, now: Vec<(Row, u64)>, clock: u64) -> Vec<Row> {
        if self.snoozed.as_ref() == Some(&now) {
            return Vec::new();
        }
        let came = |(row, until): &(Row, u64)| *until <= clock + 5 && !now.iter().any(|(still, _)| still == row);
        let rows = self.snoozed.iter().flatten().filter(|row| came(row)).map(|(row, _)| row.clone()).collect();
        self.snoozed = Some(now);
        rows
    }

    /// Asks again where what the computer told of them changed.
    pub fn tend(&mut self, connection: &Connection, revision: u64, waker: &Waker) {
        if self.asking.is_some() || self.asked == Some(revision) {
            return;
        }
        self.asked = Some(revision);
        let (tx, rx) = mpsc::channel();
        let (connection, waker) = (connection.clone(), waker.clone());
        let spawned = std::thread::Builder::new().name("notifications".into()).spawn(move || {
            let words: Vec<String> = std::iter::once("notifications".to_owned()).chain(crate::notifications::kinds_words()).collect();
            let told = ask(&connection, &words);
            let read = told.and_then(|text| crate::notifications::parse(&text).ok_or_else(|| "The list did not read.".to_owned()));
            let _ = tx.send((revision, read));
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

    /// Takes in an answer that came: none while none came; else the
    /// notifications posted by another part that are new and unread, for
    /// the window to ring.
    pub fn take(&mut self) -> Option<Vec<Read>> {
        let rx = self.asking.as_ref()?;
        let told = match rx.try_recv() {
            Ok((_, told)) => told,
            Err(mpsc::TryRecvError::Empty) => return None,
            Err(mpsc::TryRecvError::Disconnected) => Err(SILENT.to_owned()),
        };
        self.asking = None;
        match told {
            Ok((unread, list)) => {
                let ring: Vec<Read> = match self.rung {
                    Some((number, at)) => list.iter().filter(|n| (n.number > number || n.at > at) && !n.read && rings(n.kind)).cloned().collect(),
                    None => Vec::new(),
                };
                // The newest number goes down only where the computer began
                // its numbers anew, as after a file it could not read: from
                // then on its own are counted.
                let at = self.rung.map_or(0, |(_, at)| at);
                let newest = list.iter().map(|n| n.number).max().unwrap_or(0);
                let latest = list.iter().map(|n| n.at).max().unwrap_or(0);
                self.rung = Some((newest, latest.max(at)));
                (self.list, self.unread, self.failed, self.loaded) = (list, unread, None, true);
                Some(ring)
            }
            Err(reason) => {
                self.failed = Some(reason);
                Some(Vec::new())
            }
        }
    }
}

/// Whether one of this kind rings as it comes to the list. What an agent
/// does rings as its Alert.
fn rings(kind: Kind) -> bool {
    matches!(kind, Kind::Checks | Kind::Tasks | Kind::Renewed | Kind::Resets)
}

/// The ways a notification of a kind rings now: none of a muted workspace,
/// and in the quiet hours only the Dock's number.
pub fn ways(rings: &Rings, kind: Kind, muted: bool, now: u64) -> Ways {
    if muted {
        return Ways::default();
    }
    let ways = rings.ways(kind).rung();
    let minute = ((now as i64 + super::new_tab::offset()).rem_euclid(24 * 3600) / 60) as u16;
    if rings.quiet_at(minute) { Ways::default().with(Ways::DOCK, ways.has(Ways::DOCK)) } else { ways }
}

/// What a floating list has under the pointer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Spot {
    /// Mark All Read, or Try Again.
    Head,
    /// What rings: the page of it.
    Gear,
    /// The × of a list that is a sheet of its own.
    Cross,
    Row(usize),
    /// A row's first button: Restore of an archived workspace.
    First(usize),
    /// Its second: Delete… of one.
    Other(usize),
}

/// What a press on a floating list did.
pub enum Outcome {
    Stay,
    Close,
    /// A press it leaves to what is under it.
    Through,
    Head,
    Gear,
    Row(usize),
    First(usize),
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
    /// A button at the head's end for the page of what rings.
    pub gear: bool,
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
    gear: Option<Rect>,
    cross: Option<Rect>,
    view: Rect,
    rows: Vec<Rect>,
    /// How far it scrolls at most, in pixels.
    most: i32,
}

impl Floating {
    pub fn new(anchor: Option<Rect>, title: &'static str, empty: (&'static str, &'static str)) -> Floating {
        Floating { anchor, title, head: None, empty, gear: false, top: 0., hover: None }
    }

    fn lay_out(&self, lines: &[Line], size: (usize, usize), scale: f64, above: i32) -> Laid {
        let px = |n: f64| (n * scale).round() as i32;
        let w = size.0 as i32;
        let width = px(if self.anchor.is_some() { WIDE } else { 540. }).min(w - px(24.)).max(0);
        let full = px(ROW) * lines.len().max(if lines.is_empty() { 2 } else { 1 }) as i32;
        let card = match self.anchor {
            // Under the button it opened from, in the list's head (0.30);
            // over one low in the window.
            Some(anchor) if anchor.y < above / 2 => {
                let x = (anchor.x - px(8.)).clamp(px(12.), (w - px(12.) - width).max(px(12.)));
                let y = anchor.y + anchor.height + px(6.);
                let height = (px(HEAD) + px(1.) + full).min((above - px(12.) - y).max(px(HEAD + ROW)));
                Rect { x, y, width, height }
            }
            Some(anchor) => {
                let (x, bottom) = ((anchor.x - px(8.)).clamp(px(12.), (w - px(12.) - width).max(px(12.))), above - px(10.));
                let height = (px(HEAD) + px(1.) + full).min((bottom - px(52.)).max(px(HEAD + ROW)));
                Rect { x, y: bottom - height, width, height }
            }
            // A page of its own: from the window's top, as a sheet.
            None => {
                let top = px(90.);
                let height = (px(HEAD) + px(1.) + full).min((above - px(40.) - top).max(px(HEAD + ROW)));
                Rect { x: (w - width) / 2, y: top, width, height }
            }
        };
        let head = Rect { height: px(HEAD), ..card };
        let gear = self.gear.then(|| Rect { x: card.x + card.width - px(8.) - px(28.), y: head.y + (head.height - px(28.)) / 2, width: px(28.), height: px(28.) });
        // A sheet closes as every page does; a pop-over by its button.
        let cross = self.anchor.is_none().then(|| Rect { x: card.x + card.width - px(8.) - px(28.), y: head.y + (head.height - px(28.)) / 2, width: px(28.), height: px(28.) });
        let end = gear.or(cross).map_or(card.x + card.width - px(8.), |r| r.x - px(4.));
        let button = self.head.map(|words| {
            let wide = the::button_wide(words, false, scale);
            Rect { x: end - wide, y: head.y + (head.height - px(28.)) / 2, width: wide, height: px(28.) }
        });
        let view = Rect { x: card.x, y: head.y + head.height + px(1.), width: card.width, height: (card.height - head.height - px(1.)).max(0) };
        // One that got shorter since it was scrolled stands at its end.
        let most = (full - view.height).max(0);
        let mut y = view.y - ((self.top * scale).round() as i32).min(most);
        let rows = lines
            .iter()
            .map(|_| {
                let r = Rect { x: card.x, y, width: card.width, height: px(ROW) };
                y += px(ROW);
                r
            })
            .collect();
        Laid { card, head, button, gear, cross, view, rows, most }
    }

    fn buttons(line: &Line, r: Rect, scale: f64) -> Vec<Rect> {
        let px = |n: f64| (n * scale).round() as i32;
        let mut end = r.x + r.width - px(12.);
        line.buttons
            .iter()
            .map(|words| {
                let wide = the::button_wide(words, false, scale);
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
        if laid.gear.is_some_and(|r| r.contains(x, y)) {
            return Some(Spot::Gear);
        }
        if laid.cross.is_some_and(|r| r.contains(x, y)) {
            return Some(Spot::Cross);
        }
        if !laid.view.contains(x, y) {
            return None;
        }
        let at = laid.rows.iter().position(|r| r.contains(x, y))?;
        let line = lines.get(at)?;
        match Floating::buttons(line, laid.rows[at], scale).iter().position(|b| b.contains(x, y)) {
            Some(0) => Some(Spot::First(at)),
            Some(_) => Some(Spot::Other(at)),
            None => Some(Spot::Row(at)),
        }
    }

    pub fn input(&mut self, event: &Event, lines: &[Line], size: (usize, usize), scale: f64, above: i32, view: View) -> Outcome {
        let laid = self.lay_out(lines, size, scale, above);
        match event {
            Event::Key(key) if key.kind == Some(KeyKind::Down) && !key.composing && key.code == 0x35 => return Outcome::Close,
            Event::Scroll(scroll) if laid.card.contains(scroll.x, scroll.y) => {
                let by = if scroll.precise { scroll.dy / scale } else { scroll.dy * ROW };
                let most = f64::from(laid.most) / scale;
                self.top = (self.top.min(most) - by).clamp(0., most);
                view.request_frame();
            }
            Event::Left => self.hover = None,
            Event::Mouse(mouse) => {
                let spot = self.at(&laid, lines, mouse.x, mouse.y, scale);
                let inside = laid.card.contains(mouse.x, mouse.y);
                match mouse.kind {
                    MouseKind::Moved => {
                        // A row that has buttons is pressed on those alone.
                        let rests = matches!(spot, Some(Spot::Row(at)) if lines.get(at).is_some_and(|line| !line.buttons.is_empty()));
                        window::set_pointer(if spot.is_some() && !rests { Pointer::Link } else { Pointer::Arrow });
                        if self.hover != spot {
                            // The gear says what it opens, the × what it does.
                            let tip = |spot: Option<Spot>| match spot {
                                Some(Spot::Gear) => Some("Notification Settings"),
                                Some(Spot::Cross) => Some(the::CLOSE_TIP),
                                _ => None,
                            };
                            if tip(spot) != tip(self.hover) {
                                view.tool_tip(tip(spot));
                            }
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
                    MouseKind::Down if mouse.second() => {
                        if let Some(Spot::Row(at) | Spot::First(at) | Spot::Other(at)) = spot {
                            return Outcome::Menu(at);
                        }
                    }
                    MouseKind::Down => match spot {
                        Some(Spot::Head) => return Outcome::Head,
                        Some(Spot::Gear) => return Outcome::Gear,
                        Some(Spot::Cross) => return Outcome::Close,
                        Some(Spot::Row(at)) => return Outcome::Row(at),
                        Some(Spot::First(at)) => return Outcome::First(at),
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
        let mut p = Paint { marks, scale };
        // Over its button, a pop-over; a page of its own, a sheet over the
        // dimmed window that its × and Esc put away.
        let sheet = self.anchor.is_none();
        if sheet {
            the::scrim(&mut p, size, theme);
        }
        the::float(&mut p, laid.card, if sheet { Float::Card } else { Float::Popover }, theme);
        let hair = p.px(1.).max(1);
        let head = laid.head;
        let end = laid.button.or(laid.gear).or(laid.cross).map_or(head.x + head.width - p.px(16.), |r| r.x - p.px(8.));
        if let Some(r) = laid.cross {
            the::cross(&mut p, r, self.hover == Some(Spot::Cross), theme);
        }
        let words = Rect { x: head.x + p.px(16.), width: end - head.x - p.px(16.), ..head };
        p.text(words, self.title, Style::Heading, Align::Start, c.label);
        let title_w = (Style::Heading.wide(self.title) * scale).ceil() as i32 + p.px(8.);
        p.text(Rect { x: words.x + title_w, width: (words.width - title_w).max(0), ..words }, aside, Style::Message, Align::Start, c.secondary);
        if let (Some(r), Some(said)) = (laid.button, self.head) {
            the::button(&mut p, r, said, None, Look::Quiet, State::hover(self.hover == Some(Spot::Head)), theme);
        }
        if let Some(r) = laid.gear {
            let lit = self.hover == Some(Spot::Gear);
            if lit {
                p.fill(r, crate::app::theme::scale::CONTROL, theme.over());
            }
            p.sized(r, Icon::Settings, 15., if lit { c.label } else { c.secondary });
        }
        p.fill(Rect { x: head.x, y: head.y + head.height, width: head.width, height: hair }, 0., theme.edge());
        if lines.is_empty() {
            let (line, under) = match failed {
                Some(reason) => (reason, "Try again in a moment."),
                None => self.empty,
            };
            let mid = laid.view.y + laid.view.height / 2;
            let x = laid.card.x + p.px(24.);
            let width = laid.card.width - p.px(48.);
            p.text(Rect { x, y: mid - p.px(22.), width, height: p.px(20.) }, line, Style::Title, Align::Center, if failed.is_some() { theme.status_label("error") } else { c.label });
            p.text(Rect { x, y: mid + p.px(2.), width, height: p.px(18.) }, under, Style::Message, Align::Center, c.secondary);
            return;
        }
        p.marks.push(Mark::Clip(Some(laid.view)));
        for (at, (line, r)) in lines.iter().zip(&laid.rows).enumerate() {
            if r.y + r.height < laid.view.y || r.y > laid.view.y + laid.view.height {
                continue;
            }
            if at > 0 {
                p.fill(Rect { x: r.x + p.px(16.), y: r.y, width: r.width - p.px(32.), height: hair }, 0., theme.edge());
            }
            if line.buttons.is_empty() && self.hover == Some(Spot::Row(at)) {
                p.fill(Rect { x: r.x + p.px(6.), y: r.y + p.px(3.), width: r.width - p.px(12.), height: r.height - p.px(6.) }, crate::app::theme::scale::HIGHLIGHT, theme.over());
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
            p.text(Rect { width: upper.width - end_w - p.px(8.), ..upper }, &line.title, Style::Tab, Align::Start, if line.unread || !line.buttons.is_empty() { c.label } else { c.secondary });
            let lower = Rect { x, y: r.y + p.px(29.), width: end - x, height: p.px(16.) };
            p.text(lower, &line.under, Style::Note, Align::Start, c.tertiary);
            for (n, (b, words)) in buttons.iter().zip(&line.buttons).enumerate() {
                let lit = self.hover == Some(if n == 0 { Spot::First(at) } else { Spot::Other(at) });
                // What deletes is said in red.
                let kind = if words.starts_with("Delete") { Look::Danger } else { Look::Plain };
                the::button(&mut p, *b, words, None, kind, State::hover(lit), theme);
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
        if let Some(r) = laid.gear {
            let _ = writeln!(out, "button {name}-settings {r} Notification Settings");
        }
        if let Some(r) = laid.cross {
            let _ = writeln!(out, "button {name}-close {r} {}", the::CLOSE_TIP);
        }
        if lines.is_empty() {
            let _ = writeln!(out, "{name}-empty empty {} | {} | {}", laid.view, self.empty.0, self.empty.1);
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
        // A plan's stop is no failure: a clock, in the warning colour.
        Kind::Limit => (Icon::Clock, Some(status[2])),
        Kind::Checks => (Icon::PullRequest, None),
        Kind::Tasks => (Icon::Clock, None),
        // A limit that started anew: work can go on.
        Kind::Renewed => (Icon::Refresh, Some(status[3])),
        // A banked reset about to go to waste: in red.
        Kind::Resets => (Icon::Refresh, Some(status[4])),
    }
}

/// What a notification says in a list or in the system's own: its title, the
/// place it is of, and its words, in one line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Said {
    pub title: String,
    pub place: String,
    pub line: String,
}

/// What the list knows of the workspace that news of a pull request are of.
pub struct Of<'a> {
    /// The pull request there, as its computer last saw it.
    pub mark: Option<&'a pull_marks::Mark>,
    /// The workspace by its name, and the project it is in.
    pub workspace: &'a str,
    pub project: &'a str,
    /// The repository, where the project has several.
    pub repository: Option<&'a str>,
    /// The words of the news, without that one's name before them.
    pub words: &'a str,
}

impl<'a> Of<'a> {
    /// Of one in the list. The project's own folder goes by the project's
    /// name: the list calls it by its branch, and "#8 main" says nothing.
    pub fn listed(n: &'a Read, mark: Option<&'a pull_marks::Mark>, ws: &'a Workspace) -> Self {
        Of { mark, workspace: if ws.main() { &ws.project } else { &ws.name }, project: &ws.project, ..Of::unknown(n) }
    }

    /// Of one the list does not have: what its computer said it is about.
    pub fn unknown(n: &'a Read) -> Self {
        Of { mark: None, workspace: &n.about, project: &n.about, repository: None, words: &n.body }
    }
}

/// News of a pull request is headed by the pull request, by its repository
/// where there are several, its number and, where the computer's list has it,
/// its title: what happened to it alone, "It conflicts with its base", leaves
/// a person guessing which one. Without its title the workspace's name says
/// that, but for the project's own folder with several repositories: there
/// the one it is of is named already, and the project would read as another.
/// The project is where it is of, as on the phones, and not the tab of an
/// agent.
pub fn said(n: &Read, of: &Of<'_>) -> Said {
    let line = |words: &str| words.lines().next().unwrap_or_default().to_owned();
    let plain = || Said { title: n.title.clone(), place: n.about.clone(), line: line(&n.body) };
    if n.kind != Kind::Checks || crate::notifications::from_program(&n.about) {
        return plain();
    }
    let Some((repository, number)) = pull_marks::at(&n.link) else { return plain() };
    // What its words leave out is in its title: that the agent was not told,
    // or all of it where it has no words. Nothing is said twice.
    let line = match (&*line(of.words), n.title.strip_suffix(", and the agent was not told")) {
        ("", _) => n.title.clone(),
        (first, Some(what)) if first.starts_with("The agent was not told") => format!("{what}. {first}"),
        (first, Some(_)) => format!("{}. {first}", n.title),
        (first, None) => first.to_owned(),
    };
    let named = of.mark.filter(|mark| mark.number == number && !mark.title.is_empty() && pull_marks::at(&mark.url).is_some_and(|(of, _)| of == repository));
    let workspace = Some(of.workspace).filter(|name| of.repository.is_none() || *name != of.project).unwrap_or_default();
    let called = named.map_or(workspace, |mark| &mark.title);
    // The project's own folder is called as the project is: that once.
    let place = if of.project == called { String::new() } else { of.project.to_owned() };
    let number = pull_marks::called(of.repository, number);
    Said { title: format!("{number} {called}").trim_end().to_owned(), place, line }
}

/// The bell's rows, with what `of` knows of the pull requests in them.
pub fn bell_lines<'a>(list: &'a [Read], of: impl Fn(&'a Read) -> Of<'a>, theme: &Theme) -> Vec<Line> {
    let now = crate::core::seconds();
    list.iter()
        .map(|n| {
            let (icon, ink) = kind_icon(n.kind, theme);
            let Said { title, place, line } = said(n, &of(n));
            let under = [place, line].into_iter().filter(|said| !said.is_empty()).collect::<Vec<_>>().join(" · ");
            Line { icon, ink, title, end: crate::notifications::age(now, n.at), under, unread: !n.read, buttons: Vec::new() }
        })
        .collect()
}

/// The card that asks until when the rows chosen are snoozed: a field, what
/// it reads as, and Snooze.
pub struct Until {
    pub rows: Vec<(String, crate::rows::Row)>,
    pub field: super::text_field::TextField,
    hover: Option<u8>,
}

/// What a press or a key on the card did.
pub enum UntilOutcome {
    Stay,
    Close,
    Snooze(u64),
}

struct UntilLaid {
    card: Rect,
    title: Rect,
    line: Rect,
    field: Rect,
    reading: Rect,
    cancel: Rect,
    snooze: Rect,
}

impl Until {
    pub fn new(rows: Vec<(String, crate::rows::Row)>) -> Until {
        Until { rows, field: super::text_field::TextField::default(), hover: None }
    }

    /// What the field reads as now.
    pub fn reading(&self) -> Result<u64, &'static str> {
        until(&self.field.value, crate::core::seconds(), super::new_tab::offset())
    }

    fn lay_out(size: (usize, usize), scale: f64) -> UntilLaid {
        let px = |n: f64| (n * scale).round() as i32;
        // A dialog as every dialog of the window stands: 420 points wide, a
        // little over the middle.
        let card = the::dialog_at(size, px(196.), scale);
        let inner = |y: f64, height: f64| Rect { x: card.x + px(18.), y: card.y + px(y), width: card.width - px(36.), height: px(height) };
        let button = |words: &str, end: i32| {
            let wide = the::button_wide(words, false, scale).max(px(72.));
            Rect { x: end - wide, y: card.y + card.height - px(14. + 28.), width: wide, height: px(28.) }
        };
        let snooze = button("Snooze", card.x + card.width - px(18.));
        let cancel = button("Cancel", snooze.x - px(8.));
        UntilLaid { card, title: inner(18., 22.), line: inner(44., 18.), field: inner(72., 30.), reading: inner(110., 18.), cancel, snooze }
    }

    pub fn input(&mut self, event: &Event, size: (usize, usize), scale: f64, view: View) -> UntilOutcome {
        let laid = Until::lay_out(size, scale);
        let snooze = |me: &Until| me.reading().map_or(UntilOutcome::Stay, UntilOutcome::Snooze);
        match event {
            Event::Text(words) | Event::Paste(words) => {
                self.field.clear_composing();
                self.field.insert(words, matches!(event, Event::Paste(_)));
            }
            Event::Marked { text, selected } => {
                self.field.composing.clone_from(text);
                self.field.composing_cursor = *selected;
            }
            Event::Key(key) if key.kind == Some(KeyKind::Down) && !key.composing && key.code == 0x35 => return UntilOutcome::Close,
            Event::Key(key) if key.kind == Some(KeyKind::Down) && !key.composing && matches!(key.code, 0x24 | 0x4c) => return snooze(self),
            Event::Key(key) if key.kind == Some(KeyKind::Down) => {
                self.field.edit_key(view, key);
            }
            Event::Mouse(mouse) => {
                let hover = if laid.cancel.contains(mouse.x, mouse.y) {
                    Some(0)
                } else if laid.snooze.contains(mouse.x, mouse.y) {
                    Some(1)
                } else {
                    None
                };
                if hover != self.hover {
                    self.hover = hover;
                }
                match mouse.kind {
                    MouseKind::Moved => window::set_pointer(if laid.field.contains(mouse.x, mouse.y) { Pointer::Text } else if hover.is_some() { Pointer::Link } else { Pointer::Arrow }),
                    MouseKind::Down if !laid.card.contains(mouse.x, mouse.y) => return UntilOutcome::Close,
                    MouseKind::Down if hover == Some(0) => return UntilOutcome::Close,
                    MouseKind::Down if hover == Some(1) => return snooze(self),
                    MouseKind::Down if !laid.field.contains(mouse.x, mouse.y) => {}
                    _ => {
                        let text = Rect { x: laid.field.x + (10. * scale).round() as i32, width: laid.field.width - (20. * scale).round() as i32, ..laid.field };
                        self.field.pointer_in(Style::Entry, mouse, text, scale);
                    }
                }
            }
            _ => return UntilOutcome::Stay,
        }
        view.request_frame();
        UntilOutcome::Stay
    }

    /// Draws it; where its caret is, for the input method.
    pub fn draw(&self, size: (usize, usize), scale: f64, theme: &Theme, marks: &mut Vec<Mark<'_>>) -> Option<Rect> {
        let laid = Until::lay_out(size, scale);
        let c = &theme.chrome;
        let mut p = Paint { marks, scale };
        the::scrim(&mut p, size, theme);
        the::float(&mut p, laid.card, Float::Dialog, theme);
        let many = self.rows.len();
        let title = if many == 1 { "Snooze Until".to_owned() } else { format!("Snooze {many} Rows Until") };
        p.text(laid.title, &title, Style::Headline, Align::Start, c.label);
        p.text(laid.line, "A time, or a day and a time: 16:30, fri 14:00, 24 dec, 3d.", Style::Quiet, Align::Start, c.secondary);
        let text = the::field(&mut p, laid.field, State::REST.focused(true), theme);
        let caret = self.field.paint_in(Style::Entry, &mut p, theme, text, true, "tomorrow 9:00");
        let (said, ink) = match self.reading() {
            _ if self.field.value.trim().is_empty() => ("Comes back at the time you type, or sooner if its agent asks or fails.".to_owned(), c.secondary),
            Ok(at) => (format!("Comes back {}", until_line(at)), c.label),
            Err(why) => (why.to_owned(), theme.status_label("error")),
        };
        p.text(laid.reading, &said, Style::Message, Align::Start, ink);
        the::button(&mut p, laid.cancel, "Cancel", None, Look::Plain, State::hover(self.hover == Some(0)), theme);
        let ready = self.reading().is_ok();
        let state = State { off: !ready, ..State::hover(self.hover == Some(1)) };
        the::button(&mut p, laid.snooze, "Snooze", None, if ready { Look::Main } else { Look::Plain }, state, theme);
        caret
    }

    pub fn describe(&self, size: (usize, usize), scale: f64) -> String {
        let laid = Until::lay_out(size, scale);
        let reading = match self.reading() {
            Ok(at) => until_line(at),
            Err(why) => why.to_owned(),
        };
        format!(
            "until card {} | {}\nfield until {} {}\nuntil-reading reading {} | {reading}\nbutton until-cancel {} Cancel\nbutton until-snooze {} Snooze {}\n",
            laid.card,
            self.rows.len(),
            laid.field,
            self.field.value,
            laid.reading,
            laid.cancel,
            laid.snooze,
            if self.reading().is_ok() { "ready" } else { "off" }
        )
    }
}

/// When a row comes back, said whole: `Fri 25 Dec 14:00`.
pub fn until_line(at: u64) -> String {
    use super::sidebar::tidy::{MONTHS, WEEKDAYS, civil};
    let offset = super::new_tab::offset();
    let day = (at as i64 + offset).div_euclid(86_400);
    let (_, month, date) = civil(day);
    let minute = ((at as i64 + offset).rem_euclid(86_400) / 60) as u16;
    let weekday = WEEKDAYS.get((day + 4).rem_euclid(7) as usize).copied().unwrap_or_default();
    let month = MONTHS.get(month as usize - 1).copied().unwrap_or_default();
    format!("{weekday} {date} {month} {}", crate::notifications::clock(minute))
}

/// When a time a person typed is, by this computer's clock: `16:30`,
/// `9pm`, `tomorrow 9:00`, `fri 14:00`, `24 dec`, `dec 24 8:00`,
/// `2026-12-24 9:00`, `in 2h`, `45m`, `3d`, `1w`. A day without a time is
/// at 09:00; a time of day already gone today is tomorrow's.
pub fn until(typed: &str, now: u64, offset: i64) -> Result<u64, &'static str> {
    const HOW: &str = "Type a time such as 16:30, tomorrow 9:00, fri 14:00, 24 dec or 3d.";
    let typed = typed.trim().to_lowercase();
    let words: Vec<&str> = typed.strip_prefix("in ").unwrap_or(&typed).split_whitespace().collect();
    if words.is_empty() {
        return Err(HOW);
    }
    let local = now as i64 + offset;
    let today = local.div_euclid(86_400);
    // A span from now: `45m`, `2h`, `3d`, `1w`, or `2 hours`.
    let span = |number: &str, unit: &str| -> Option<i64> {
        let n: i64 = number.parse().ok().filter(|n| (1..=10_000).contains(n))?;
        let unit = match unit {
            "m" | "min" | "mins" | "minute" | "minutes" => 60,
            "h" | "hr" | "hrs" | "hour" | "hours" => 3600,
            "d" | "day" | "days" => 86_400,
            "w" | "week" | "weeks" => 7 * 86_400,
            _ => return None,
        };
        Some(n * unit)
    };
    let split = |word: &str| {
        let at = word.find(|c: char| !c.is_ascii_digit()).unwrap_or(word.len());
        (word.get(..at).unwrap_or_default().to_owned(), word.get(at..).unwrap_or_default().to_owned())
    };
    let spanned = match words.as_slice() {
        [one] => {
            let (number, unit) = split(one);
            span(&number, &unit)
        }
        [number, unit] => span(number, unit),
        _ => None,
    };
    if let Some(seconds) = spanned {
        return within(now as i64 + seconds, now);
    }
    // A time of day: `16:30`, `9`, `9pm`, `9:15am`.
    let clock = |word: &str| -> Option<i64> {
        let (word, half) = match (word.strip_suffix("am"), word.strip_suffix("pm")) {
            (Some(word), _) => (word, Some(0)),
            (_, Some(word)) => (word, Some(12)),
            _ => (word, None),
        };
        let (hour, minute) = word.split_once([':', '.']).unwrap_or((word, "0"));
        let (hour, minute): (i64, i64) = (hour.parse().ok()?, minute.parse().ok()?);
        if !(0..60).contains(&minute) {
            return None;
        }
        let hour = match half {
            Some(_) if !(1..=12).contains(&hour) => return None,
            Some(add) => hour % 12 + add,
            None if (0..24).contains(&hour) => hour,
            None => return None,
        };
        Some(hour * 3600 + minute * 60)
    };
    let (day, time) = match words.as_slice() {
        [time] if let Some(at) = clock(time) => (if today * 86_400 + at > local { today } else { today + 1 }, Some(at)),
        [day, rest @ ..] => {
            let (day, rest) = match day_of(day, rest.first().copied(), today) {
                // `used` counts the day's own word: `rest` is after it.
                Some((day, used)) => (day, rest.get(used.saturating_sub(1)..).unwrap_or_default()),
                None => return Err(HOW),
            };
            match rest {
                [] => (day, None),
                [time] => (day, Some(clock(time).ok_or(HOW)?)),
                _ => return Err(HOW),
            }
        }
        _ => return Err(HOW),
    };
    let at = day * 86_400 + time.unwrap_or(9 * 3600) - offset;
    within(at, now)
}

/// A time a row can be snoozed until: one to come, within a year.
fn within(at: i64, now: u64) -> Result<u64, &'static str> {
    let now = now as i64;
    if at <= now {
        return Err("That time has passed. Choose another time.");
    }
    if at - now > crate::rows::LONGEST_SNOOZE as i64 {
        return Err("A row is snoozed for a year at most.");
    }
    Ok(at as u64)
}

/// The day a word names, and how many words that took: `today`,
/// `tomorrow`, a weekday after today, `24 dec` or `dec 24` (this year's
/// or next), or `2026-12-24`.
fn day_of(word: &str, next: Option<&str>, today: i64) -> Option<(i64, usize)> {
    use crate::app::sidebar::tidy::{MONTHS, WEEKDAYS, civil};
    match word {
        "today" => return Some((today, 1)),
        "tomorrow" | "tmrw" => return Some((today + 1, 1)),
        _ => {}
    }
    if let Some(weekday) = WEEKDAYS.iter().position(|name| word.len() >= 3 && word.starts_with(&name.to_lowercase())) {
        let now = (today + 4).rem_euclid(7);
        let ahead = (weekday as i64 - now).rem_euclid(7);
        return Some((today + if ahead == 0 { 7 } else { ahead }, 1));
    }
    let month_of = |word: &str| MONTHS.iter().position(|name| word.len() >= 3 && word.starts_with(&name.to_lowercase())).map(|at| at as u32 + 1);
    let (year, ..) = civil(today);
    let date = |month: u32, day: u32| -> Option<i64> {
        let first = days_from_civil(year, month, day)?;
        Some(if first < today { days_from_civil(year + 1, month, day)? } else { first })
    };
    if let Some(month) = month_of(word) {
        let day: u32 = next?.parse().ok()?;
        return Some((date(month, day)?, 2));
    }
    if let Ok(day) = word.parse::<u32>()
        && let Some(month) = next.and_then(month_of)
    {
        return Some((date(month, day)?, 2));
    }
    let mut parts = word.splitn(3, '-');
    let (year, month, day) = (parts.next()?.parse().ok()?, parts.next()?.parse().ok()?, parts.next()?.parse().ok()?);
    Some((days_from_civil(year, month, day)?, 1))
}

/// The day counted from 1970-01-01 of a date, as Howard Hinnant's
/// `days_from_civil` (public domain) has it; none for a date that is not.
fn days_from_civil(year: i64, month: u32, day: u32) -> Option<i64> {
    let long = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        2 => 28,
        _ => return None,
    };
    if !(1..=long).contains(&day) || !(1970..=9999).contains(&year) {
        return None;
    }
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let m = i64::from(month);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + i64::from(day) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some(era * 146_097 + doe - 719_468)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a person types reaches no panic, whatever it is, and the forms
    /// the card offers read as it says.
    #[test]
    fn a_typed_time_never_panics_and_reads_as_the_card_says() {
        // Saturday 2026-12-19 01:30 UTC, the clock three hours east.
        let (now, offset) = (1_797_643_800, 3 * 3600);
        for odd in ["", " ", "ı", "İstanbul", "9:", ":30", "25:00", "13pm", "0am", "99999999999999999999h", "-3d", "2026-02-30", "2026--", "feb", "31 feb", "fri fri", "in", "in in 2h", "€", "12:60", "１２:００", "9:5"] {
            let _ = until(odd, now, offset);
        }
        let local = |at: u64| crate::app::sidebar::tidy::civil((at as i64 + offset).div_euclid(86_400));
        let clock = |at: u64| ((at as i64 + offset).rem_euclid(86_400) / 60) as u16;
        assert_eq!(until("2h", now, offset), Ok(now + 7200));
        assert_eq!(until("in 45 minutes", now, offset), Ok(now + 2700));
        // 04:30 there: 16:30 is today's, 03:00 tomorrow's.
        let at = until("16:30", now, offset).unwrap();
        assert_eq!((local(at), clock(at)), ((2026, 12, 19), 16 * 60 + 30));
        let at = until("3am", now, offset).unwrap();
        assert_eq!((local(at), clock(at)), ((2026, 12, 20), 3 * 60));
        let at = until("fri 14:00", now, offset).unwrap();
        assert_eq!((local(at), clock(at)), ((2026, 12, 25), 14 * 60));
        let at = until("24 dec", now, offset).unwrap();
        assert_eq!((local(at), clock(at)), ((2026, 12, 24), 9 * 60));
        let at = until("Jan 2 8:15", now, offset).unwrap();
        assert_eq!((local(at), clock(at)), ((2027, 1, 2), 8 * 60 + 15));
        assert!(until("2026-12-01", now, offset).is_err());
        assert!(until("2028-01-01", now, offset).is_err());
    }

    #[test]
    fn a_list_that_got_shorter_stands_at_its_end_and_never_past_it() {
        let lines = |n: usize| (0..n).map(|_| Line { icon: Icon::Archive, ink: None, title: "Search".into(), end: String::new(), under: String::new(), unread: false, buttons: vec!["Restore"] }).collect::<Vec<_>>();
        let (size, above) = ((1280, 800), 800);
        let mut page = Floating::new(None, "Archived Workspaces", ("", ""));
        page.top = f64::from(page.lay_out(&lines(40), size, 1., above).most);
        for n in (1..=40).rev() {
            let laid = page.lay_out(&lines(n), size, 1., above);
            let (first, last, view) = (laid.rows[0], *laid.rows.last().unwrap(), laid.view);
            // Its last row at the foot, or all of them from the head.
            assert!(last.y + last.height == view.y + view.height || first.y == view.y && last.y + last.height <= view.y + view.height, "{n}: {first:?} {last:?} {view:?}");
        }
    }

    #[test]
    fn a_snoozed_row_comes_back_by_its_time_and_not_by_the_persons_own_word() {
        let row = |tab| Row::Terminal(tab);
        let mut notices = Notices::of("studio");
        // What is snoozed as a window comes is taken in.
        assert!(notices.woken(vec![(row(1), 90), (row(2), 500)], 100).is_empty());
        assert!(notices.woken(vec![(row(1), 90), (row(2), 500), (row(3), 104)], 100).is_empty());
        assert_eq!(notices.woken(vec![(row(2), 500), (row(3), 104)], 100), [row(1)]);
        // Bring Back Now, long before; and one whose time is this moment.
        assert!(notices.woken(vec![(row(3), 104)], 101).is_empty());
        assert_eq!(notices.woken(Vec::new(), 104), [row(3)]);
        assert!(notices.woken(Vec::new(), 105).is_empty());
    }

    #[test]
    fn news_of_a_pull_request_is_headed_by_the_pull_request() {
        let pulls = pull_marks::parse(
            r#"{"version":1,"pulls":[{"workspace":"w1","number":12,"title":"Draw less","url":"https://github.com/team/orbit/pull/12","state":"open"}]}"#,
        )
        .unwrap();
        let read = |title: &str, body: &str, workspace: &str, number: u64, about: &str| Read {
            number: 1,
            kind: Kind::Checks,
            title: title.into(),
            body: body.into(),
            workspace: workspace.into(),
            terminal: 4,
            link: format!("https://github.com/team/orbit/pull/{number}"),
            about: about.into(),
            at: 1,
            read: false,
        };
        // A row of the list, as the computer tells it: a work's own name, and
        // for the project's own folder the branch it is on.
        let listed = |name: &str, folder: &str| Workspace {
            id: "w".into(),
            added: 0,
            root: "/code/orbit".into(),
            project: "orbit".into(),
            shared_prefix: 0,
            folder: folder.into(),
            name: name.into(),
            branch: name.into(),
            git: true,
            own: true,
            deletable: false,
            terminals: vec![],
            setup: None,
            temp: false,
            keep_in: None,
            checkout: None,
            named: false,
            repositories: vec![],
        };
        let (work, own) = (listed("Draw faster", "/work/orbit/draw-faster"), listed("main", "/code/orbit"));
        let of = |ws, n: &Read| {
            let Said { title, place, line } = said(n, &Of::listed(n, pulls.get(&n.workspace), ws));
            (title, place, line)
        };
        let says = |n: &Read| of(&work, n);
        let three = |title: &str, place: &str, line: &str| (title.to_owned(), place.to_owned(), line.to_owned());
        let conflict = "It conflicts with main and cannot be merged.";
        assert_eq!(says(&read("It conflicts with its base", conflict, "w1", 12, "orbit")), three("#12 Draw less", "orbit", conflict));
        // One the list does not hold, or no more: its workspace says which.
        let merged = |workspace: &str, number: u64| read("Merged", "Merged into main.", workspace, number, "Measuring");
        assert_eq!(says(&merged("w1", 11)), three("#11 Draw faster", "orbit", "Merged into main."));
        assert_eq!(of(&own, &merged("w2", 12)), three("#12 orbit", "", "Merged into main."));
        assert_eq!(of(&own, &merged("w1", 12)), three("#12 Draw less", "orbit", "Merged into main."));
        // A workspace that the list does not have: what its computer said.
        let gone = |about: &str| {
            let n = Read { about: about.into(), ..merged("w3", 12) };
            let Said { title, place, line } = said(&n, &Of::unknown(&n));
            (title, place, line)
        };
        assert_eq!(gone("orbit"), three("#12 orbit", "", "Merged into main."));
        assert_eq!(gone(""), three("#12", "", "Merged into main."));
        // That the agent was not told is said, and why.
        let untold = read("Checks failed, and the agent was not told", "Terminal 4 holds no conversation.", "w1", 12, "orbit");
        assert_eq!(says(&untold).2, "Checks failed, and the agent was not told. Terminal 4 holds no conversation.");
        let reason = "The agent was not told: no agent runs in a Terminal of this workspace.";
        assert_eq!(says(&Read { body: reason.into(), ..untold }).2, format!("Checks failed. {reason}"));
        // With several repositories in the project it says which, before the
        // number and not once more before the words.
        let merged = read("Merged", "server: Merged into main.", "w1", 12, "Measuring");
        let of = |mark| {
            let Said { title, place, line } = said(&merged, &Of { mark, workspace: "Sign in", project: "orbit", repository: Some("server"), words: "Merged into main." });
            (title, place, line)
        };
        assert_eq!(of(pulls.get("w1")), three("server #12 Draw less", "orbit", "Merged into main."));
        assert_eq!(of(None), three("server #12 Sign in", "orbit", "Merged into main."));
        // The project's own folder is no title of it, as "server #12 orbit"
        // would have it: orbit can be another of its repositories.
        let own = |mark| {
            let Said { title, place, line } = said(&merged, &Of { mark, workspace: "orbit", project: "orbit", repository: Some("server"), words: "Merged into main." });
            (title, place, line)
        };
        assert_eq!(own(None), three("server #12", "orbit", "Merged into main."));
        assert_eq!(own(pulls.get("w1")), three("server #12 Draw less", "orbit", "Merged into main."));
        assert_eq!(says(&read("Checks failed", "", "w1", 12, "orbit")).2, "Checks failed");
        // What a program says stays its own words, and so does what is of no
        // pull request.
        let program = Read { about: "From Terminal 7".into(), ..read("Deployed", "To staging.", "w1", 12, "") };
        assert_eq!(says(&program), three("Deployed", "From Terminal 7", "To staging."));
        let done = Read { kind: Kind::Done, link: String::new(), ..read("Claude Code is done", "Fixed.", "w1", 12, "orbit") };
        assert_eq!(says(&done), three("Claude Code is done", "orbit", "Fixed."));
    }

    #[test]
    fn a_computer_that_began_its_numbers_anew_still_rings_what_it_posts_since() {
        let read = |number: u64, at: u64| Read { number, kind: Kind::Checks, title: "Checks failed".into(), body: String::new(), workspace: String::new(), terminal: 0, link: String::new(), about: String::new(), at, read: false };
        let answer = |notices: &mut Notices, list: Vec<Read>| -> Vec<u64> {
            let (tx, rx) = mpsc::channel();
            tx.send((1, Ok((list.len(), list)))).unwrap();
            notices.asking = Some(rx);
            notices.take().unwrap().iter().map(|n| n.number).collect()
        };
        let mut notices = Notices::default();
        // The first answer rings nothing; one after it, what is new.
        assert!(answer(&mut notices, vec![read(500, 1000)]).is_empty());
        assert_eq!(answer(&mut notices, vec![read(501, 1001), read(500, 1000)]), [501]);
        // Its file could not be read: it begins at 1 again, and rings.
        assert_eq!(answer(&mut notices, vec![read(2, 1100), read(1, 1100)]), [2, 1]);
        assert_eq!(answer(&mut notices, vec![read(3, 1100), read(2, 1100), read(1, 1100)]), [3]);
    }
}
