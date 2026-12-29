//! The pages agents draw into their answers, each in its place in a chat,
//! where the system has a view that can draw one there. The frame always has
//! a picture of a page: with that a chat scrolls, is cut off at its edges and
//! lies under a menu as with any other. The page itself stands over its
//! picture only while its place stands still with nothing drawn over it: then
//! the pointer, the wheel and the keys reach it.
//!
//! What a page looks like and how high it is goes with its place in the chat
//! ([`Spot`]), and is there at once where somebody comes back to it. The pages
//! that are open go with the window ([`Webs`]): a few at a time, those nearest
//! the middle, as each is a process of its own.
//!
//! Nobody vouches for what is in one. It stands in a frame of a small document
//! of the program's own (`large::around`). What is heard of it comes from a
//! script of the program's own beside it (`webs/beside.js`), and is a height,
//! a sign or a link that somebody pressed. For the web it has one way out,
//! which leads to few places (`door.rs`), and it goes nowhere by itself.
//! Whether one with a script is drawn at all its chat says (`in_place.rs`).

use super::door;
use super::forwards::Listener;
use super::renderer::{self, Mark};
use super::sidebar::Rect;
use super::theme::Theme;
use crate::chat::js::J;
use crate::chat::visuals::{self, colours, large};
use crate::json::quoted;
use desktop::web::{self, Made, Page, Place};
use desktop::window::{View, Web, WebPicture};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::fmt::Write as _;
use std::rc::{Rc, Weak};
use std::time::{Duration, Instant};

/// What stands beside each page: a function that is told the window's colors.
const BESIDE: &str = include_str!("webs/beside.js");

/// How many pages are open in a window at once.
const OPEN: usize = 4;
/// How long a place stands where it is before its page stands over the
/// picture, and how long nobody scrolled before another page is opened.
const STILL: Duration = Duration::from_millis(120);
/// How long a page stays open that no frame has any more, and how long one
/// somebody used is not closed for another.
const LEFT: Duration = Duration::from_secs(60);
const USED: Duration = Duration::from_secs(10);
/// How long after somebody used a page it is their doing that it is higher.
const DOES: Duration = Duration::from_secs(3);
/// How high a page stands before it says how high it is, and between what it
/// is held then, in units of its own.
pub const UNKNOWN: f64 = 160.;
const LEAST: f64 = 80.;
const MOST: f64 = 4000.;
/// A page that grows again so soon grows by itself. So often in a row it may:
/// one that is always a little higher than its view would never end.
const SOON: Duration = Duration::from_millis(500);
const STEPS: u8 = 10;
/// How many heights are kept of pages at a width.
const HEIGHTS: usize = 500;
/// The most pixels of one picture, and the most bytes of all those that no
/// frame has any more.
const PIXELS: usize = 8 << 20;
const HELD: usize = 64 << 20;
/// By when at the latest a page counts as at rest: after it was opened, once
/// all of it is there, and after its place became another.
const OPENS: Duration = Duration::from_secs(5);
const LOADS: Duration = Duration::from_millis(1500);
const CHANGES: Duration = Duration::from_secs(1);
/// How soon after another a picture is taken: always later of a page that
/// never rests, and as soon as at first of one that did for a while.
const SOONEST: Duration = Duration::from_millis(250);
const LATEST: Duration = Duration::from_secs(8);
const CALM: Duration = Duration::from_secs(2);
/// What moves in a drawing of its own tells nobody. Two more are taken so
/// long after a page was opened or used.
const ECHOES: [Duration; 2] = [Duration::from_secs(1), Duration::from_secs(3)];
/// How long one that was asked for is waited for, and how many in a row may
/// stay out before the page is shown without.
const ANSWERS: Duration = Duration::from_secs(5);
const FAILS: u8 = 3;
/// How soon after another a link of a page is followed.
const LINKS: Duration = Duration::from_secs(1);
/// How long a press on the picture of a page waits for the page.
const PRESSES: Duration = Duration::from_secs(4);
/// A page that ends so soon after it was opened ends by what is in it.
const LIVES: Duration = Duration::from_secs(60);
/// How low what is free of a page's place may be, in pixels, for the page to
/// stand there.
const LOW: i32 = 40;
/// A port of this computer's nobody answers at.
const NOWHERE: u16 = 9;

/// Who draws the pages in the chats.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum By {
    /// Nobody: each is a card, which opens it large.
    Nobody,
    /// Something that keeps what it is told, for the control channel.
    StandIn,
    /// The system's own web view.
    System,
}

thread_local! {
    /// None before the first window.
    static BY: Cell<Option<By>> = const { Cell::new(None) };
    static DESK: RefCell<Desk> = RefCell::default();
    static DOOR: RefCell<Weak<Listener>> = const { RefCell::new(Weak::new()) };
}

/// Whether the pages of a chat are drawn in their places in it.
pub fn here() -> bool {
    matches!(BY.get(), Some(By::StandIn | By::System))
}

/// Before the first page is opened, once one is on its way.
pub fn prepare() {
    if BY.get() == Some(By::System) {
        web::prepare();
    }
}

/// For tests: pages are drawn in their places, by nobody.
#[cfg(all(test, target_os = "linux"))]
pub fn stand_in() {
    BY.set(Some(By::StandIn));
}

/// A page as its computer gave it.
#[derive(Debug, PartialEq, Eq)]
pub struct Sheet {
    /// Which it is: another one once its file says something else.
    pub stamp: String,
    pub html: String,
    /// Whether a script runs in it.
    pub runs: bool,
}

/// What the places in all chats know of their pages.
#[derive(Default)]
struct Desk {
    /// The number given last: to a place, a window, a page or a picture.
    last: u32,
    looks: HashMap<u32, Look>,
    /// How high a page was where it stood so wide, by its stamp.
    highs: HashMap<(String, i64), f64>,
    /// What the chats of the frame that is being drawn have.
    wants: Vec<Want>,
}

/// What a place knows of its page.
#[derive(Debug, Default)]
struct Look {
    height: Height,
    shot: Option<Shot>,
    /// How often in a row it ended soon after it was opened, and that it is
    /// not opened by itself any more.
    ends: u8,
    stopped: bool,
    /// When somebody used it last.
    used: Option<Instant>,
    /// The window whose last frame had it, or when one had it last.
    with: Option<u32>,
    left: Option<Instant>,
}

/// How a page looked, given to the renderer until this is dropped.
#[derive(Debug)]
struct Shot {
    key: u64,
    width: usize,
    height: usize,
    of: As,
}

impl Drop for Shot {
    fn drop(&mut self) {
        renderer::forget_pictures(&[self.key]);
    }
}

/// What a page is drawn as: another picture is of another page, size, text or
/// colors.
#[derive(Debug, Clone, PartialEq)]
struct As {
    stamp: String,
    size: (i32, i32),
    zoom: f64,
    theme: Theme,
}

/// How high a page is, and where that is so.
#[derive(Debug, Default)]
struct Height {
    stamp: String,
    across: i64,
    high: Option<f64>,
    steps: u8,
    grew: Option<Instant>,
}

impl Height {
    /// Takes in that the page `stamp` is `high` where it stands `across`:
    /// whether that is another height than before.
    fn says(&mut self, stamp: &str, across: i64, high: f64, now: Instant) -> bool {
        if !high.is_finite() {
            return false;
        }
        let high = high.ceil().clamp(LEAST, MOST);
        if self.stamp != stamp || self.across != across {
            *self = Self { stamp: stamp.to_owned(), across, ..Self::default() };
        }
        if let Some(before) = self.high
            && high > before
        {
            let soon = self.grew.replace(now).is_some_and(|last| now.duration_since(last) < SOON);
            self.steps = if soon { self.steps.saturating_add(1) } else { 1 };
            if self.steps > STEPS {
                return false;
            }
        }
        self.high.replace(high) != Some(high)
    }
}

/// How wide a page of `width` pixels is in units of its own, `scale` pixels
/// each, as its heights are kept by.
pub fn across(width: i32, scale: f64) -> i64 {
    (f64::from(width) / scale).round() as i64
}

fn desk<T>(does: impl FnOnce(&mut Desk) -> T) -> T {
    DESK.with_borrow_mut(does)
}

/// What the place `spot` knows, where that is still there.
fn look<T>(spot: u32, does: impl FnOnce(&mut Look) -> T) -> Option<T> {
    desk(|desk| desk.looks.get_mut(&spot).map(does))
}

impl Desk {
    fn number(&mut self) -> u32 {
        self.last += 1;
        self.last
    }

    /// Takes in how high the page `stamp` at `spot` is: whether it stands
    /// higher or lower by that.
    fn high(&mut self, spot: u32, stamp: &str, across: i64, high: f64, now: Instant) -> bool {
        let Some(look) = self.looks.get_mut(&spot) else { return false };
        if !look.height.says(stamp, across, high, now) {
            return false;
        }
        if self.highs.len() >= HEIGHTS {
            self.highs.clear();
        }
        self.highs.extend(look.height.high.map(|high| ((stamp.to_owned(), across), high)));
        true
    }

    /// Takes in how the page at `spot` looked as it was drawn as `of`.
    fn pictured(&mut self, spot: u32, WebPicture { width, height, pixels }: WebPicture, of: As) {
        // Apart from the keys of all other pictures, which count from one.
        let key = (1 << 62) | u64::from(self.number());
        if let Some(look) = self.looks.get_mut(&spot) {
            renderer::give_picture(key, width, height, pixels);
            look.shot = Some(Shot { key, width, height, of });
        }
    }

    /// Takes in what the frame that window `window` draws has. Of the
    /// pictures no frame has any more those seen last are kept, as far as
    /// there is room.
    fn drawn(&mut self, window: u32, wants: &[Want], now: Instant) {
        let mut held = 0;
        for (spot, look) in &mut self.looks {
            if wants.iter().any(|want| want.spot == *spot) {
                look.with = Some(window);
            } else if look.with == Some(window) {
                (look.with, look.left) = (None, Some(now));
            }
            held += look.idles();
        }
        if held <= HELD {
            return;
        }
        let mut idle: Vec<&mut Look> = self.looks.values_mut().filter(|look| look.idles() > 0).collect();
        idle.sort_by_key(|look| look.left);
        for look in idle {
            if held <= HELD {
                break;
            }
            held -= look.idles();
            look.shot = None;
        }
    }
}

impl Look {
    /// How many bytes its picture has, where no frame has it any more.
    fn idles(&self) -> usize {
        self.shot.as_ref().filter(|_| self.with.is_none()).map_or(0, |shot| shot.width * shot.height * 4)
    }

    /// Takes in that the page ended by itself, so long after it was opened.
    fn ended(&mut self, after: Duration) {
        self.ends = if after <= LIVES { self.ends + 1 } else { 1 };
        self.stopped = self.ends > 1;
        if self.stopped {
            self.shot = None;
        }
    }

    fn pictured(&self, of: &As) -> bool {
        self.shot.as_ref().is_some_and(|shot| shot.of == *of)
    }
}

/// A place for a page in a chat, until this is dropped.
#[derive(Debug)]
pub struct Spot(u32);

/// What there is to draw at a place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Looks {
    /// Nothing yet.
    Waits,
    /// The picture of the page, by its key, and how many pixels it has.
    Is { key: u64, width: usize, height: usize },
    /// The page ended twice.
    Stopped,
}

impl Spot {
    pub fn new() -> Self {
        desk(|desk| {
            let spot = desk.number();
            desk.looks.insert(spot, Look::default());
            Self(spot)
        })
    }

    /// What the frame and the window know it by.
    pub fn number(&self) -> u32 {
        self.0
    }

    pub fn looks(&self) -> Looks {
        let looks = look(self.0, |look| match &look.shot {
            _ if look.stopped => Looks::Stopped,
            Some(Shot { key, width, height, .. }) => Looks::Is { key: *key, width: *width, height: *height },
            None => Looks::Waits,
        });
        looks.unwrap_or(Looks::Waits)
    }

    /// How high `sheet` stands here where it is `across`: as it said here, as
    /// it said somewhere else, or as whatever stood here before did.
    pub fn high(&self, sheet: &Sheet, across: i64) -> f64 {
        desk(|desk| {
            let here = desk.looks.get(&self.0).map(|look| &look.height);
            let now = here.filter(|here| here.stamp == sheet.stamp && here.across == across).and_then(|here| here.high);
            now.or_else(|| desk.highs.get(&(sheet.stamp.clone(), across)).copied()).or_else(|| here?.high).unwrap_or(UNKNOWN)
        })
    }

    /// Whether somebody did something in the page a moment ago.
    pub fn used_lately(&self) -> bool {
        look(self.0, |look| look.used.is_some_and(|at| at.elapsed() < DOES)).unwrap_or(false)
    }

    /// Has a page that ended opened once more.
    pub fn again(&self) {
        look(self.0, |look| (look.ends, look.stopped) = (0, false));
    }

    /// For tests: the page `stamp` is so high here, somebody uses it, or it
    /// ends for good.
    #[cfg(all(test, target_os = "linux"))]
    pub fn says(&self, stamp: &str, across: i64, high: f64) {
        desk(|desk| desk.high(self.0, stamp, across, high, Instant::now()));
    }

    #[cfg(all(test, target_os = "linux"))]
    pub fn is_used(&self) {
        look(self.0, |look| look.used = Some(Instant::now()));
    }

    #[cfg(all(test, target_os = "linux"))]
    pub fn ends(&self) {
        look(self.0, |look| (0..2).for_each(|_| look.ended(Duration::ZERO)));
    }
}

impl Drop for Spot {
    fn drop(&mut self) {
        // The thread may be at its end, and what the places know with it.
        let _ = DESK.try_with(|desk| desk.try_borrow_mut().map(|mut desk| desk.looks.remove(&self.0)));
    }
}

/// A page that a chat has in the frame it draws, or close to it.
#[derive(Debug, Clone)]
pub struct Want {
    pub spot: u32,
    pub sheet: Rc<Sheet>,
    /// The Terminal whose chat it is.
    pub terminal: u32,
    /// Where all of it stands, also what is out of sight.
    pub at: Rect,
    /// How many pixels a unit of the page's own is.
    pub scale: f64,
    /// How far its middle is from that of the chat, and whether any of it is
    /// in sight there.
    pub far: i32,
    pub seen: bool,
    /// It may ask for tools of the MCP server that brought it.
    pub calls: bool,
}

/// Has a page stand in the frame that is being drawn.
pub fn want(want: Want) {
    desk(|desk| desk.wants.push(want));
}

/// For tests: what the frame has.
#[cfg(all(test, target_os = "linux"))]
pub fn wanted() -> Vec<Want> {
    desk(|desk| std::mem::take(&mut desk.wants))
}

/// Where a page stands in a frame: all of it, what of that is in sight, and
/// the part where nothing lies over it, if that is enough of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Seat {
    whole: Rect,
    sight: Rect,
    free: Option<Rect>,
}

const NONE: Rect = Rect { x: 0, y: 0, width: 0, height: 0 };

fn area(rect: &Rect) -> i64 {
    i64::from(rect.width.max(0)) * i64::from(rect.height.max(0))
}

/// The largest part of `free` over, under or beside `lies`.
fn beside(free: Rect, lies: Rect) -> Rect {
    let on = free.within(lies);
    if area(&on) == 0 {
        return free;
    }
    let (right, foot) = (on.x + on.width, on.y + on.height);
    let parts = [
        Rect { height: on.y - free.y, ..free },
        Rect { y: foot, height: free.y + free.height - foot, ..free },
        Rect { width: on.x - free.x, ..free },
        Rect { x: right, width: free.x + free.width - right, ..free },
    ];
    parts.into_iter().max_by_key(area).unwrap_or(NONE)
}

/// Where the pages stand that are among `over`: all a frame draws over the
/// window's views, in its order.
fn seats(over: &[Mark<'_>]) -> HashMap<u32, Seat> {
    let mut seats: HashMap<u32, Seat> = HashMap::new();
    let mut clip: Option<Rect> = None;
    for mark in over {
        if let Mark::Clip(to) = mark {
            clip = *to;
            continue;
        }
        let seen = |rect: Rect| clip.map_or(rect, |clip| rect.within(clip));
        let rect = |x: i32, y: i32, width: u16, height: u16| Rect { x, y, width: width.into(), height: height.into() };
        if let Mark::Page { spot, x, y, width, height } = *mark {
            let whole = rect(x, y, width, height);
            seats.insert(spot, Seat { whole, sight: seen(whole), free: Some(seen(whole)) });
            continue;
        }
        if seats.is_empty() {
            continue;
        }
        let lies = match *mark {
            Mark::Rect { x, y, width, height, color, .. } if color[3] > 0 => [rect(x, y, width, height), NONE, NONE, NONE],
            Mark::Picture { x, y, width, height, .. } => [rect(x, y, width, height), NONE, NONE, NONE],
            Mark::Shadow { x, y, width, height, soft, color, .. } if color[3] > 0 => {
                let soft = i32::from(soft);
                [Rect { x: x - soft, y: y - soft, width: i32::from(width) + 2 * soft, height: i32::from(height) + 2 * soft }, NONE, NONE, NONE]
            }
            Mark::Edge { x, y, width, height, line, color, .. } if color[3] > 0 => {
                let (all, line) = (rect(x, y, width, height), i32::from(line));
                [
                    Rect { height: line, ..all },
                    Rect { y: all.y + all.height - line, height: line, ..all },
                    Rect { width: line, ..all },
                    Rect { x: all.x + all.width - line, width: line, ..all },
                ]
            }
            _ => continue,
        };
        for seat in seats.values_mut() {
            seat.free = seat.free.map(|free| lies.iter().fold(free, |free, lies| beside(free, seen(*lies))));
        }
    }
    for seat in seats.values_mut() {
        seat.free = seat.free.filter(|free| free.height >= LOW && 3 * area(free) >= area(&seat.sight));
    }
    seats
}

/// Whether a page has come to rest since it was opened, or its place became
/// another.
#[derive(Debug)]
struct Settles {
    still: bool,
    /// It counts as at rest from then on, whatever it does.
    by: Instant,
}

impl Settles {
    fn done(&self, now: Instant) -> bool {
        self.still || self.by <= now
    }
}

/// When a page's picture is taken.
#[derive(Debug)]
struct Takes {
    /// It changed since the last one was asked for.
    due: bool,
    changed: Instant,
    /// One was asked for then, and did not come yet.
    asked: Option<Instant>,
    last: Option<Instant>,
    gap: Duration,
    /// How many did not come, in a row.
    failed: u8,
    /// When it was opened or used, and how many were taken for that alone.
    begun: Instant,
    echoes: usize,
}

impl Takes {
    fn new(now: Instant) -> Self {
        Self { due: true, changed: now, asked: None, last: None, gap: SOONEST, failed: 0, begun: now, echoes: 0 }
    }

    /// Takes in that the page changed, by somebody's use of it or by itself.
    fn changes(&mut self, used: bool, now: Instant) {
        if used || now.duration_since(self.changed) >= CALM {
            self.gap = SOONEST;
        }
        if used {
            (self.begun, self.echoes) = (now, 0);
        }
        (self.due, self.changed) = (true, now);
    }

    /// When the next one is asked for, if one is to be.
    fn at(&self) -> Option<Instant> {
        if let Some(asked) = self.asked {
            return Some(asked + ANSWERS);
        }
        let gap = if self.failed < FAILS { self.gap } else { LATEST };
        let due = self.due.then(|| self.last.map_or(self.changed, |last| last + gap));
        let echo = ECHOES.get(self.echoes).map(|after| self.begun + *after);
        due.into_iter().chain(echo).min()
    }

    /// Takes in that one is asked for.
    fn asks(&mut self, now: Instant) {
        if self.asked.replace(now).is_some() {
            self.failed = self.failed.saturating_add(1);
        }
        self.echoes = ECHOES.iter().filter(|after| self.begun + **after <= now).count();
        self.due = false;
    }

    /// Takes in that one came, or that there is none.
    fn came(&mut self, there: bool, now: Instant) {
        self.asked = None;
        self.last = Some(now);
        self.gap = (self.gap * 2).min(LATEST);
        self.failed = if there { 0 } else { self.failed.saturating_add(1) };
        self.due |= !there;
    }

    /// The page is not seen itself from now on: a change of it is taken at
    /// once.
    fn hurries(&mut self) {
        self.last = self.last.filter(|_| !self.due);
    }
}

/// A page that is not open, as it counts for being opened.
#[derive(Debug, Clone, Copy)]
struct Claim {
    seen: bool,
    far: i32,
    /// There is a picture of it as it would be drawn.
    pictured: bool,
    /// Somebody pressed on its picture.
    pressed: bool,
}

/// One that is open, as it counts for staying so.
#[derive(Debug, Clone, Copy)]
struct Stays {
    /// The last frame had it, or something of it close by.
    wanted: bool,
    seen: bool,
    far: i32,
    pictured: bool,
    /// Somebody used it lately.
    used: bool,
    /// It has the keys.
    keys: bool,
}

/// Which of the pages in `claims` is opened next, and which of the open ones
/// makes room for it. First comes one somebody pressed, then what is in sight
/// without a picture, then the rest there, then what will be in sight soon,
/// for its picture alone.
fn next(claims: &[Claim], open: &[Stays]) -> Option<(usize, Option<usize>)> {
    let rank = |claim: &Claim| match claim {
        Claim { pressed: true, .. } => Some(0),
        Claim { seen: true, pictured: false, .. } => Some(1),
        Claim { seen: true, .. } => Some(2),
        Claim { pictured: false, .. } => Some(3),
        _ => None,
    };
    let mut all: Vec<(u8, i32, usize)> = claims.iter().enumerate().filter_map(|(at, claim)| Some((rank(claim)?, claim.far, at))).collect();
    all.sort_unstable();
    all.into_iter().find_map(|(_, _, at)| if open.len() < OPEN { Some((at, None)) } else { makes_room(&claims[at], open).map(|gives| (at, Some(gives))) })
}

/// Which open page makes room for the one in `to`: one no frame has any more,
/// or the farthest. Nobody misses it where there is a picture of it.
fn makes_room(to: &Claim, open: &[Stays]) -> Option<usize> {
    let gives = |one: &Stays| {
        let farther = (!one.seen, one.far) > (!to.seen, to.far);
        let less = farther || !to.pictured && one.seen == to.seen;
        !one.wanted || to.pressed && !one.keys || less && one.pictured && !one.used && !one.keys
    };
    open.iter().enumerate().filter(|(_, one)| gives(one)).max_by_key(|(_, one)| (!one.wanted, !one.seen, one.far)).map(|(at, _)| at)
}

/// A page of a chat that is open.
#[derive(Debug)]
struct Open {
    spot: u32,
    live: Live,
    sheet: Rc<Sheet>,
    terminal: u32,
    opened: Instant,
    /// How it is drawn: how large, how many points and how many pixels a unit
    /// of its own is, and in which colors.
    size: (i32, i32),
    zoom: f64,
    scale: f64,
    theme: Theme,
    /// Where its place is, and from when on that stands still.
    at: (i32, i32),
    rests: Instant,
    /// It stands over its picture, or did there.
    over: bool,
    stood: (i32, i32),
    seat: Option<Seat>,
    seen: bool,
    far: i32,
    /// When no frame had it any more.
    left: Option<Instant>,
    settles: Settles,
    takes: Takes,
    /// What the picture that was asked for is of.
    asked: Option<As>,
    keys: bool,
    link: Option<Instant>,
    /// The calls it waits for: it stays open for them.
    waits: Vec<f64>,
}

/// What the window does for a page.
#[derive(Debug, PartialEq)]
pub enum Asks {
    /// Opens a link that somebody pressed in a page of a Terminal's chat.
    Link(u32, String),
    /// Has the chat go to a part of a page in it, so far down that, in units
    /// of its own: of which Terminal, and the page's place.
    Part(u32, u32, f64),
    /// Has the Terminal in front whose page got the keys.
    Front(u32),
    /// Calls a tool of the MCP server that brought the page: in the chat of
    /// which Terminal, the page's place and number, the number of the call
    /// there, and what is called with what.
    Tool { terminal: u32, spot: u32, page: u32, call: f64, asks: J },
}

fn place(Rect { x, y, width, height }: Rect) -> Place {
    Place { x: x.into(), y: y.into(), width: width.into(), height: height.into() }
}

/// How many calls of a page may wait at once.
const CALLS: usize = 8;

/// What the script beside a page is told of a call.
fn answers(told: &J) -> String {
    format!("moonship.answers({})", quoted(&told.text()))
}

impl Open {
    fn drawn_as(&self) -> As {
        As { stamp: self.sheet.stamp.clone(), size: self.size, zoom: self.zoom, theme: self.theme }
    }

    fn pictured(&self) -> bool {
        let of = self.drawn_as();
        look(self.spot, |look| look.pictured(&of)).unwrap_or(false)
    }

    /// Has the page as its place in this frame is: as large, with text as
    /// large, and in the window's colors.
    fn follows(&mut self, want: &Want, points: f64, theme: &Theme, colors: &str, now: Instant) {
        self.terminal = want.terminal;
        (self.seen, self.far, self.left) = (want.seen, want.far, None);
        let (size, zoom) = ((want.at.width, want.at.height), want.scale / points);
        if self.zoom != zoom {
            self.live.zoom(zoom);
        }
        if self.theme != *theme {
            self.live.run(&format!("moonship.theme({})", quoted(colors)));
        }
        if (self.size, self.zoom) != (size, zoom) || self.theme != *theme {
            (self.size, self.zoom, self.scale, self.theme) = (size, zoom, want.scale, *theme);
            self.settles = Settles { still: false, by: now + CHANGES };
            self.takes.changes(true, now);
        }
        let at = (want.at.x, want.at.y);
        if self.at != at {
            (self.at, self.rests) = (at, now + STILL);
        }
    }

    /// Has the page over its picture in what is free of its place, or under
    /// it. There it stays where it was: it is moved for nobody.
    fn stands(&mut self, over: bool) {
        let free = self.seat.and_then(|seat| seat.free).filter(|_| over);
        let before = std::mem::replace(&mut self.over, free.is_some());
        if self.over {
            self.stood = self.at;
        } else if before {
            self.takes.hurries();
        }
        let whole = Rect { x: self.stood.0, y: self.stood.1, width: self.size.0, height: self.size.1 };
        self.live.stand(place(whole), free.map(place));
    }

    /// Takes in what the script beside the page says: what the window does
    /// for it, and whether a frame is to be drawn.
    fn hears(&mut self, says: &J, now: Instant) -> (Option<Asks>, bool) {
        let mut draws = false;
        if let Some(high) = says.num("high") {
            // One that was measured before its place became another width is
            // none of how it stands now.
            let wide = f64::from(self.size.0) / self.scale;
            if says.num("wide").is_none_or(|told| (told - wide).abs() < 2.) {
                draws = desk(|desk| desk.high(self.spot, &self.sheet.stamp, across(self.size.0, self.scale), high, now));
            }
        }
        if says.flag("still") && !self.settles.still {
            (self.settles.still, draws) = (true, true);
        }
        if says.flag("changed") {
            let used = says.flag("used");
            self.takes.changes(used, now);
            if used {
                look(self.spot, |look| look.used = Some(now));
            }
        }
        if let Some(ways) = says.num("ways") {
            self.live.scrolls(ways as u8);
        }
        if says.get("types").is_some() {
            self.live.types(says.flag("types"));
        }
        if let Some((asks, call)) = says.get("asks").and_then(|asks| Some((asks, asks.num("id")?))) {
            if self.waits.len() >= CALLS {
                let told = J::obj().with("id", call).with("error", "This page waits for other tools already.");
                self.live.run(&answers(&told));
                return (None, draws);
            }
            self.waits.push(call);
            return (Some(Asks::Tool { terminal: self.terminal, spot: self.spot, page: self.live.id(), call, asks: asks.clone() }), draws);
        }
        if let Some(at) = says.num("part").filter(|at| at.is_finite()) {
            return (Some(Asks::Part(self.terminal, self.spot, at)), draws);
        }
        let link = says.str("open").filter(|to| to.starts_with("https://") || to.starts_with("http://"));
        let link = link.filter(|_| self.link.is_none_or(|last| now.duration_since(last) >= LINKS));
        if link.is_some() {
            self.link = Some(now);
        }
        (link.map(|to| Asks::Link(self.terminal, to.to_owned())), draws)
    }
}

/// An open page as the system draws it, or what the control channel has in
/// its place.
#[derive(Debug)]
enum Live {
    Real(Page),
    Acts(Acts),
}

/// Keeps what a page would be told.
#[derive(Debug, Default)]
struct Acts {
    id: u32,
    stands: Option<(Place, Option<Place>)>,
    zoom: f64,
    runs: Vec<String>,
    scrolls: u8,
    types: bool,
    /// Its picture was asked for.
    asked: bool,
    presses: usize,
}

impl Live {
    fn id(&self) -> u32 {
        match self {
            Live::Real(page) => page.id(),
            Live::Acts(acts) => acts.id,
        }
    }

    fn stand(&mut self, whole: Place, sight: Option<Place>) {
        match self {
            Live::Real(page) => page.stand(whole, sight),
            Live::Acts(acts) => acts.stands = Some((whole, sight)),
        }
    }

    fn zoom(&mut self, zoom: f64) {
        match self {
            Live::Real(page) => page.zoom(zoom),
            Live::Acts(acts) => acts.zoom = zoom,
        }
    }

    fn run(&mut self, script: &str) {
        match self {
            Live::Real(page) => page.run(script),
            Live::Acts(acts) => acts.runs.push(script.to_owned()),
        }
    }

    fn picture(&mut self) {
        match self {
            Live::Real(page) => page.picture(PIXELS),
            Live::Acts(acts) => acts.asked = true,
        }
    }

    fn scrolls(&mut self, ways: u8) {
        match self {
            Live::Real(page) => page.scrolls(ways),
            Live::Acts(acts) => acts.scrolls = ways,
        }
    }

    fn types(&mut self, does: bool) {
        match self {
            Live::Real(page) => page.types(does),
            Live::Acts(acts) => acts.types = does,
        }
    }

    /// Hands the page the press the window is at, and says whether it is
    /// there to take it.
    fn takes_press(&mut self) -> bool {
        match self {
            Live::Real(page) => page.takes_press(),
            Live::Acts(acts) => {
                let there = acts.stands.is_some_and(|(_, sight)| sight.is_some());
                acts.presses += usize::from(there);
                there
            }
        }
    }

    /// Gives it a press that somebody made on its picture before it was there.
    fn takes_kept(&mut self, press: &web::Press) {
        match self {
            Live::Real(page) => page.takes_kept(press),
            Live::Acts(acts) => acts.presses += 1,
        }
    }
}

/// A press on the picture of a page that was not open.
#[derive(Debug)]
struct Pressed {
    spot: u32,
    /// What the page is given of it once it is there.
    press: Option<web::Press>,
    when: Instant,
    /// Where the page's place was then: it is none on another part of it.
    at: Option<(i32, i32)>,
}

/// The one way out for the pages of all windows, as long as one has it.
fn way_out() -> Option<Rc<Listener>> {
    DOOR.with_borrow_mut(|kept| {
        if let Some(there) = kept.upgrade().filter(|there| !there.closed()) {
            return Some(there);
        }
        let opened = door::for_drawn().map_err(|why| eprintln!("moonship: the pages agents draw have nothing from the web: {why}")).ok().map(Rc::new);
        *kept = opened.as_ref().map_or_else(Weak::new, Rc::downgrade);
        opened
    })
}

/// The pages open in a window.
#[derive(Default)]
pub struct Webs {
    number: u32,
    open: Vec<Open>,
    door: Option<Rc<Listener>>,
    /// The colors as a page has them, and of which theme.
    colors: Option<(Theme, Rc<str>)>,
    /// The last frame had a page.
    had: bool,
    /// When somebody scrolled last.
    scrolled: Option<Instant>,
    /// The place whose picture somebody pressed on.
    pressed: Option<Pressed>,
    /// The pointer is over a page.
    within: bool,
    /// When a frame is due that nothing else asks for, and when the window is
    /// woken for one.
    due: Option<Instant>,
    woken: Option<Instant>,
}

impl Webs {
    /// For a new window. The control channel's has cards alone, unless it is
    /// told otherwise.
    pub fn new(control: bool) -> Self {
        if BY.get().is_none() {
            BY.set(Some(if web::ready() && !control { By::System } else { By::Nobody }));
        }
        Self { number: desk(Desk::number), ..Self::default() }
    }

    fn colors(&mut self, theme: &Theme) -> Rc<str> {
        if let Some((_, colors)) = self.colors.as_ref().filter(|(of, _)| of == theme) {
            return colors.clone();
        }
        let colors: Rc<str> = colours::of(theme).into();
        self.colors = Some((*theme, colors.clone()));
        colors
    }

    /// Has the pages as the frame needs them that draws `over` over the
    /// window's views: each open one over its picture or under it, with its
    /// picture taken where it changed, and the nearest ones open.
    pub fn settle(&mut self, view: View, over: &[Mark<'_>], theme: &Theme) {
        let wants = desk(|desk| std::mem::take(&mut desk.wants));
        if !here() {
            self.open.clear();
            return;
        }
        if wants.is_empty() && self.open.is_empty() && !self.had {
            return;
        }
        self.had = !wants.is_empty();
        let (now, points) = (Instant::now(), view.size().2);
        desk(|desk| desk.drawn(self.number, &wants, now));
        let of = |spot: u32| wants.iter().find(|want| want.spot == spot);
        // One whose place is gone goes, as one does that is another page now.
        self.open.retain(|open| {
            let same = of(open.spot).is_none_or(|want| want.sheet.stamp == open.sheet.stamp);
            same && look(open.spot, |_| ()).is_some() && open.left.is_none_or(|left| now.duration_since(left) < LEFT)
        });
        let (seats, colors) = (seats(over), self.colors(theme));
        let mut later: Vec<Instant> = Vec::new();
        for open in &mut self.open {
            let Some(want) = of(open.spot) else {
                (open.seat, open.seen) = (None, false);
                open.stands(false);
                later.push(*open.left.get_or_insert(now) + LEFT);
                continue;
            };
            open.follows(want, points, theme, &colors, now);
            open.seat = seats.get(&open.spot).copied();
            debug_assert!(open.seat.is_none_or(|seat| seat.whole == want.at), "a page is drawn where it does not stand: {:?} and {:?}", open.seat, want.at);
            let settled = open.settles.done(now);
            // One that came to stand over its picture stays while its place
            // stands, whatever goes on in it.
            let shows = open.over || settled && (open.takes.failed >= FAILS || open.pictured());
            open.stands(shows && open.rests <= now);
            if open.over && let Some(pressed) = self.pressed.take_if(|pressed| pressed.spot == open.spot)
                && let Some(press) = pressed.press.filter(|_| pressed.at == Some(open.at))
            {
                open.live.takes_kept(&press);
            }
            if !open.over && open.rests > now {
                later.push(open.rests);
            }
            if !settled {
                later.push(open.settles.by);
                continue;
            }
            if open.takes.at().is_some_and(|at| at <= now) {
                open.takes.asks(now);
                open.asked = Some(open.drawn_as());
                open.live.picture();
                if matches!(open.live, Live::Acts(_)) {
                    view.waker().wake();
                }
            }
            later.extend(open.takes.at());
        }
        // The keys go back once what has them is no more than a picture, as
        // out of sight or under a card that asks something.
        if self.open.iter().any(|open| open.keys && open.seat.and_then(|seat| seat.free).is_none()) {
            self.gives_keys(view);
        }
        self.pressed = self.pressed.take().filter(|pressed| pressed.when.elapsed() < PRESSES).and_then(|pressed| {
            let at = of(pressed.spot).map(|want| (want.at.x, want.at.y))?;
            Some(Pressed { at: pressed.at.or(Some(at)), ..pressed })
        });
        if let Some((at, gives)) = self.next(&wants, points, theme, now) {
            let rests = self.scrolled.map_or(now, |at| at + STILL).max(now);
            if rests == now {
                if let Some(gives) = gives {
                    self.open.swap_remove(gives);
                }
                self.opens(view, &wants[at], theme, now);
            }
            // One in a frame: the next one has another.
            later.push(rests);
        }
        self.due = later.into_iter().min();
        self.wakes(view, now);
    }

    /// The page in `wants` to be opened, and the open one that makes room.
    fn next(&self, wants: &[Want], points: f64, theme: &Theme, now: Instant) -> Option<(usize, Option<usize>)> {
        let mut at = Vec::new();
        let mut claims = Vec::new();
        for (n, want) in wants.iter().enumerate() {
            if self.open.iter().any(|open| open.spot == want.spot) {
                continue;
            }
            let of = As { stamp: want.sheet.stamp.clone(), size: (want.at.width, want.at.height), zoom: want.scale / points, theme: *theme };
            if let Some(pictured) = look(want.spot, |look| (!look.stopped).then(|| look.pictured(&of))).flatten() {
                at.push(n);
                claims.push(Claim { seen: want.seen, far: want.far, pictured, pressed: self.pressed.as_ref().is_some_and(|pressed| pressed.spot == want.spot) });
            }
        }
        let stays = |open: &Open| Stays {
            wanted: open.left.is_none(),
            seen: open.seen,
            far: open.far,
            pictured: open.pictured(),
            used: !open.waits.is_empty() || look(open.spot, |look| look.used).flatten().is_some_and(|used| now.duration_since(used) < USED),
            keys: open.keys,
        };
        let open: Vec<Stays> = if claims.is_empty() { vec![] } else { self.open.iter().map(stays).collect() };
        next(&claims, &open).map(|(claim, gives)| (at[claim], gives))
    }

    fn opens(&mut self, view: View, want: &Want, theme: &Theme, now: Instant) {
        let (id, colors) = (desk(Desk::number), self.colors(theme));
        let (size, zoom) = ((want.at.width, want.at.height), want.scale / view.size().2);
        let live = if BY.get() == Some(By::StandIn) {
            Ok(Live::Acts(Acts { id, zoom, ..Acts::default() }))
        } else {
            self.door = way_out();
            let made = Made {
                html: &large::around(&want.sheet.html, want.sheet.runs),
                runs: want.sheet.runs,
                first: visuals::first(),
                beside: &format!("{}({}, {});", BESIDE.trim_end(), quoted(&colors), want.calls),
                door: self.door.as_ref().map_or(NOWHERE, |door| door.port()),
            };
            Page::open(view, id, &made, (size.0.into(), size.1.into()), zoom).map(Live::Real)
        };
        let live = match live {
            Ok(live) => live,
            Err(why) => {
                // Cards show them from now on, in every chat.
                eprintln!("moonship: cannot draw a page in a chat: {why}");
                BY.set(Some(By::Nobody));
                return view.request_frame();
            }
        };
        self.open.push(Open {
            spot: want.spot,
            live,
            sheet: want.sheet.clone(),
            terminal: want.terminal,
            opened: now,
            size,
            zoom,
            scale: want.scale,
            theme: *theme,
            at: (want.at.x, want.at.y),
            rests: now,
            over: false,
            stood: (want.at.x, want.at.y),
            seat: None,
            seen: want.seen,
            far: want.far,
            left: None,
            settles: Settles { still: false, by: now + OPENS },
            takes: Takes::new(now),
            asked: None,
            keys: false,
            link: None,
            waits: Vec::new(),
        });
    }

    /// Has the window woken for the frame that is due.
    fn wakes(&mut self, view: View, now: Instant) {
        let Some(due) = self.due else { return };
        if self.woken.is_none_or(|woken| due < woken) {
            let woken = due.max(now) + Duration::from_millis(1);
            self.woken = Some(woken);
            view.waker().wake_after(woken.duration_since(now));
        }
    }

    /// Draws a frame where one is due, and has what stands in for pages give
    /// the pictures it was asked for.
    pub fn tick(&mut self, view: View) {
        let now = Instant::now();
        let asked = |open: &mut Open| {
            let Live::Acts(acts) = &mut open.live else { return None };
            std::mem::take(&mut acts.asked).then_some((acts.id, open.size))
        };
        let asked: Vec<(u32, (i32, i32))> = self.open.iter_mut().filter_map(asked).collect();
        for (page, (width, height)) in asked {
            let (width, height) = (width.max(1) as usize, height.max(1) as usize);
            self.told(view, page, Web::Picture(Some(WebPicture { width, height, pixels: [0x33, 0x66, 0x99, 0xff].repeat(width * height) })));
        }
        self.woken = self.woken.filter(|woken| *woken > now);
        if self.due.is_some_and(|due| due <= now) {
            self.due = None;
            view.request_frame();
        }
        self.wakes(view, now);
    }

    /// Takes in what a page tells, by its number.
    pub fn told(&mut self, view: View, page: u32, tells: Web) -> Option<Asks> {
        let now = Instant::now();
        let at = self.open.iter().position(|open| open.live.id() == page)?;
        let open = &mut self.open[at];
        match tells {
            Web::Said(said) => {
                let (asks, draws) = open.hears(&J::parse(&said)?, now);
                if draws {
                    view.request_frame();
                } else if let Some(at) = open.takes.at().filter(|_| open.settles.done(now))
                    && self.due.is_none_or(|due| at < due)
                {
                    // It changed: a frame is drawn as its picture is taken.
                    self.due = Some(at);
                    self.wakes(view, now);
                }
                return asks;
            }
            Web::Loaded => open.settles.by = open.settles.by.min(now + LOADS),
            Web::Picture(picture) => {
                let of = open.asked.take()?;
                open.takes.came(picture.is_some(), now);
                if let Some(picture) = picture {
                    desk(|desk| desk.pictured(open.spot, picture, of));
                }
            }
            Web::Keys(has) => {
                open.keys = has;
                view.request_frame();
                return has.then_some(Asks::Front(open.terminal));
            }
            // It is opened again by the next frame, or its place says so.
            Web::Ended => {
                let open = self.open.swap_remove(at);
                look(open.spot, |look| look.ended(now.duration_since(open.opened)));
            }
        }
        view.request_frame();
        None
    }

    /// Hands the page at `spot` the press the window is at: whether it is
    /// there for that. One that is only a picture is opened next, and gets it
    /// once it stands there.
    pub fn press(&mut self, view: View, spot: u32) -> bool {
        view.request_frame();
        let page = self.open.iter_mut().find(|open| open.spot == spot).and_then(|open| Some((open.seat?, open)));
        let Some((seat, open)) = page else {
            self.pressed = Some(Pressed { spot, press: web::press_kept(), when: Instant::now(), at: None });
            return false;
        };
        // Where it is under its picture it comes over that first: its place
        // stands, as somebody pressed there.
        (open.rests, open.over, open.stood) = (Instant::now(), true, open.at);
        open.live.stand(place(seat.whole), Some(place(seat.free.unwrap_or(seat.sight))));
        open.live.takes_press()
    }

    /// Whether the pointer at a point of the window is over a page, and so
    /// the page's: whether it has just come there.
    pub fn enters(&mut self, x: f64, y: f64) -> Option<bool> {
        let on = |open: &Open| open.over && open.seat.and_then(|seat| seat.free).is_some_and(|free| free.contains(x, y));
        let within = self.open.iter().any(on);
        let before = std::mem::replace(&mut self.within, within);
        within.then_some(!before)
    }

    /// Somebody scrolls: no page is opened meanwhile.
    pub fn scrolled(&mut self) {
        self.scrolled = Some(Instant::now());
    }

    /// Whether a page has the keys.
    pub fn has_keys(&self) -> bool {
        self.open.iter().any(|open| open.keys)
    }

    /// Has the window itself have the keys again, where a page has them.
    pub fn gives_keys(&mut self, view: View) {
        web::take_keys_back(view);
        // The system tells nothing of what stands in for one.
        for open in self.open.iter_mut().filter(|open| matches!(open.live, Live::Acts(_))) {
            open.keys = false;
        }
    }

    /// Selects all of the page that has the keys.
    pub fn select_all(&mut self) {
        for open in self.open.iter_mut().filter(|open| open.keys) {
            open.live.run("moonship.all()");
        }
    }

    /// Tells the page numbered `page` what its call `call` gave: none where
    /// that page is not open any more, as another in its place asked nothing.
    pub fn tells(&mut self, page: u32, call: f64, told: J) {
        let Some(open) = self.open.iter_mut().find(|open| open.live.id() == page) else { return };
        if let Some(at) = open.waits.iter().position(|waits| *waits == call) {
            open.waits.remove(at);
            open.live.run(&answers(&told.with("id", call)));
        }
    }

    /// The open pages, for the control channel: the number of each, its
    /// place's and its Terminal's, whether it stands over its picture, and
    /// where, or under it, and whether it has the keys.
    pub fn describe(&self, out: &mut String) {
        for open in &self.open {
            let (how, at) = match open.seat {
                Some(seat) if open.over => ("over", seat.free.unwrap_or(NONE)),
                Some(seat) => ("under", seat.sight),
                None => ("away", NONE),
            };
            let _ = writeln!(out, "drawn-page {} {} t{} {how} {at} {}", open.live.id(), open.spot, open.terminal, if open.keys { "keys" } else { "-" });
        }
    }

    /// Who draws the pages from now on, for the control channel: what stands
    /// in for them, the system or nobody.
    pub fn drawn_by(&mut self, who: &str) -> Result<(), String> {
        BY.set(Some(match who {
            "on" => By::StandIn,
            "real" if web::ready() => By::System,
            "real" => return Err("nothing here draws a page".into()),
            "off" => By::Nobody,
            _ => return Err("the pages are drawn on, real or off".into()),
        }));
        self.open.clear();
        Ok(())
    }

    /// What stands in for `page` was told, for the control channel.
    pub fn acts(&self, page: u32) -> Option<String> {
        let acts = self.open.iter().find_map(|open| match &open.live {
            Live::Acts(acts) if acts.id == page => Some(acts),
            _ => None,
        })?;
        let runs: Vec<J> = acts.runs.iter().map(J::from).collect();
        let told = J::obj().with("runs", runs).with("zoom", acts.zoom).with("scrolls", usize::from(acts.scrolls));
        Some(told.with("types", acts.types).with("presses", acts.presses).text())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::theme::{DARK, LIGHT};

    fn ms(millis: u64) -> Duration {
        Duration::from_millis(millis)
    }

    #[test]
    fn a_page_is_as_high_as_it_says_and_none_grows_for_ever() {
        let (mut height, mut now) = (Height::default(), Instant::now());
        assert!(height.says("a", 700, 380.2, now));
        assert_eq!(height.high, Some(381.));
        assert!(!height.says("a", 700, 381., now));
        // Ten steps one right after another, and no more.
        for step in 1..=20 {
            now += ms(100);
            assert_eq!(height.says("a", 700, 381. + f64::from(step), now), step <= 10, "{step}");
        }
        assert_eq!(height.high, Some(391.));
        // It may be lower all the time, and grow again once it stood a while.
        assert!(height.says("a", 700, 200., now));
        assert!(!height.says("a", 700, 300., now + ms(100)));
        assert!(height.says("a", 700, 300., now + ms(700)));
        // At another width it is another height, as another page is.
        assert!(height.says("a", 500, 900., now + ms(701)));
        assert!(height.says("b", 500, 20., now + ms(702)));
        assert_eq!(height.high, Some(80.));
        assert!(height.says("b", 500, 1e9, now + ms(703)));
        assert_eq!(height.high, Some(4000.));
        for no in [f64::NAN, f64::INFINITY] {
            assert!(!height.says("b", 500, no, now + ms(2000)));
        }
    }

    fn rect(x: i32, y: i32, width: u16, height: u16, alpha: u8) -> Mark<'static> {
        Mark::Rect { x, y, width, height, radius: 0, color: [0, 0, 0, alpha] }
    }

    fn at(x: i32, y: i32, width: i32, height: i32) -> Rect {
        Rect { x, y, width, height }
    }

    #[test]
    fn a_page_stands_where_nothing_lies_over_it() {
        let page = Mark::Page { spot: 7, x: 100, y: -200, width: 600, height: 900 };
        let feed = Mark::Clip(Some(at(0, 100, 800, 1000)));
        let seat = |after: Vec<Mark<'static>>| {
            let marks = [vec![rect(100, 100, 600, 600, 255), feed.clone(), page.clone()], after].concat();
            seats(&marks)[&7]
        };
        // What is drawn before it is under it, and what is out of the feed is
        // not in sight.
        let all = at(100, 100, 600, 600);
        assert_eq!(seat(vec![]), Seat { whole: at(100, -200, 600, 900), sight: all, free: Some(all) });
        // Nor does what is clipped away lie over it, or cannot be seen.
        for nothing in [rect(0, 0, 800, 90, 255), rect(100, 100, 600, 600, 0), Mark::Picture { key: 1, x: 700, y: 100, width: 50, height: 600 }] {
            assert_eq!(seat(vec![nothing]).free, Some(all));
        }
        // It ends where a band at the foot begins, and beside a menu.
        assert_eq!(seat(vec![rect(0, 600, 800, 50, 20), rect(0, 650, 800, 450, 200)]).free, Some(at(100, 100, 600, 500)));
        let menu = Mark::Shadow { x: 480, y: 150, width: 200, height: 300, radius: 10, soft: 20, color: [0, 0, 0, 90] };
        assert_eq!(seat(vec![Mark::Clip(None), menu]).free, Some(at(100, 100, 360, 600)));
        // Of an edge the line alone lies there.
        let edge = |color| Mark::Edge { x: 50, y: 120, width: 700, height: 900, radius: 10, line: 2, color };
        assert_eq!(seat(vec![edge([0, 0, 0, 255])]).free, Some(at(100, 122, 600, 578)));
        // Where little of it is left it is a picture, as all of it is under
        // what covers the window.
        assert_eq!(seat(vec![rect(100, 100, 600, 420, 255)]).free, None);
        assert_eq!(seat(vec![Mark::Clip(None), rect(0, 0, 2000, 2000, 90)]).free, None);
        assert_eq!(seats(&[Mark::Clip(Some(at(0, 0, 800, 130))), Mark::Page { spot: 1, x: 0, y: 100, width: 600, height: 300 }])[&1].free, None);
    }

    #[test]
    fn a_picture_is_taken_of_every_change_and_ever_later_of_a_page_that_never_rests() {
        let begun = Instant::now();
        let mut takes = Takes::new(begun);
        assert_eq!(takes.at(), Some(begun));
        let mut taken = vec![];
        let mut now = begun;
        // It changes all the time, by itself.
        while now < begun + ms(60_000) {
            takes.changes(false, now);
            if takes.at().is_some_and(|at| at <= now) {
                taken.push(now.duration_since(begun).as_millis());
                takes.asks(now);
                takes.came(true, now);
            }
            now += ms(50);
        }
        assert!(taken.len() < 16, "{taken:?}");
        assert!(taken[..3].iter().all(|at| *at <= 1000), "{taken:?}");
        assert!(taken.windows(2).skip(8).all(|two| two[1] - two[0] >= 8000), "{taken:?}");
        // Somebody presses in it: that shows at once, and what comes of it.
        takes.changes(true, now);
        assert!(takes.at() <= Some(now + ms(250)));
    }

    #[test]
    fn a_page_at_rest_is_taken_twice_more_and_then_no_more() {
        let begun = Instant::now();
        let mut takes = Takes::new(begun);
        for due in [begun, begun + ms(1000), begun + ms(3000)] {
            assert_eq!(takes.at(), Some(due));
            takes.asks(due);
            takes.came(true, due + ms(10));
        }
        assert_eq!(takes.at(), None);
        // As it is not seen itself any more, a change of it is due at once.
        takes.changes(false, begun + ms(3020));
        assert_eq!(takes.at(), Some(begun + ms(3010) + takes.gap));
        takes.hurries();
        assert_eq!(takes.at(), Some(begun + ms(3020)));
    }

    #[test]
    fn a_picture_that_does_not_come_is_asked_for_again() {
        let mut now = Instant::now();
        let mut takes = Takes::new(now);
        takes.asks(now);
        for failed in 1..=3 {
            assert_eq!(takes.at(), Some(now + ms(5000)));
            now += ms(5000);
            takes.asks(now);
            assert_eq!(takes.failed, failed);
        }
        // One that never came is tried now and then.
        takes.came(false, now);
        assert_eq!((takes.failed, takes.at()), (4, Some(now + LATEST)));
        takes.asks(now + LATEST);
        takes.came(true, now + LATEST);
        assert_eq!(takes.failed, 0);
    }

    const FAR: Claim = Claim { seen: false, far: 2000, pictured: false, pressed: false };
    const NEAR: Claim = Claim { seen: true, far: 300, ..FAR };
    const STAYS: Stays = Stays { wanted: true, seen: true, far: 500, pictured: true, used: false, keys: false };

    #[test]
    fn what_is_in_sight_is_opened_first_and_one_with_a_picture_not_before_it_is() {
        assert_eq!(next(&[], &[]), None);
        assert_eq!(next(&[FAR, NEAR], &[]), Some((1, None)));
        assert_eq!(next(&[Claim { pictured: true, ..NEAR }, Claim { far: 900, ..NEAR }], &[]), Some((1, None)));
        assert_eq!(next(&[Claim { pictured: true, ..NEAR }, FAR], &[]), Some((0, None)));
        assert_eq!(next(&[FAR, Claim { far: 1500, ..FAR }], &[]), Some((1, None)));
        assert_eq!(next(&[NEAR, Claim { pressed: true, pictured: true, far: 900, ..NEAR }], &[]), Some((1, None)));
        assert_eq!(next(&[Claim { pictured: true, ..FAR }], &[]), None);
    }

    #[test]
    fn the_farthest_page_makes_room_unless_somebody_is_at_it() {
        let open = |change: fn(usize, &mut Stays)| {
            let mut all = [STAYS; OPEN];
            for (at, one) in all.iter_mut().enumerate() {
                one.far += at as i32;
                change(at, one);
            }
            all
        };
        let seen = Claim { pictured: true, ..NEAR };
        assert_eq!(next(&[seen], &open(|_, _| ())), Some((0, Some(3))));
        // The nearest ones stay as they are.
        assert_eq!(next(&[Claim { far: 800, ..seen }], &open(|_, _| ())), None);
        // One out of sight goes before any in sight, and one no frame has
        // before all.
        assert_eq!(next(&[Claim { far: 800, ..seen }], &open(|at, one| one.seen = at != 1)), Some((0, Some(1))));
        assert_eq!(next(&[FAR], &open(|at, one| (one.seen, one.wanted) = (at != 1, at != 2))), Some((0, Some(2))));
        // One that nobody has a picture of stays, and one somebody uses.
        assert_eq!(next(&[seen], &open(|at, one| one.pictured = at != 3)), Some((0, Some(2))));
        assert_eq!(next(&[seen], &open(|at, one| (one.used, one.keys) = (at > 1, at == 1))), Some((0, Some(0))));
        // What is not in sight yet has no page in sight closed for it.
        assert_eq!(next(&[FAR], &open(|_, _| ())), None);
        assert_eq!(next(&[FAR], &open(|at, one| one.seen = at != 0)), Some((0, Some(0))));
        // What somebody presses on is opened in any case.
        let pressed = Claim { pressed: true, far: 9000, ..seen };
        assert_eq!(next(&[pressed], &open(|at, one| (one.pictured, one.keys) = (false, at == 3))), Some((0, Some(2))));
    }

    fn sheet(stamp: &str) -> Sheet {
        Sheet { stamp: stamp.into(), html: String::new(), runs: true }
    }

    #[test]
    fn a_place_knows_how_high_its_page_stands_at_a_width() {
        let (one, other, now) = (Spot::new(), Spot::new(), Instant::now());
        let (first, second) = (sheet("a"), sheet("b"));
        assert_eq!(one.high(&first, 700), UNKNOWN);
        assert!(desk(|desk| desk.high(one.number(), "a", 700, 380., now)));
        assert!(!desk(|desk| desk.high(one.number(), "a", 700, 380., now)));
        assert_eq!(one.high(&first, 700), 380.);
        // The same page is as high in another place, until it is not there.
        assert_eq!(other.high(&first, 700), 380.);
        desk(|desk| desk.high(other.number(), "a", 700, 500., now));
        assert_eq!((one.high(&first, 700), other.high(&first, 700)), (380., 500.));
        // Until another width or another page says something it stands as it
        // did.
        assert_eq!((one.high(&first, 500), one.high(&second, 700)), (380., 380.));
        let gone = one.number();
        drop(one);
        assert!(!desk(|desk| desk.high(gone, "a", 700, 600., now)));
    }

    #[test]
    fn a_page_that_ends_twice_in_a_row_is_opened_only_when_somebody_says_so() {
        let spot = Spot::new();
        let ended = |after: u64| look(spot.number(), |look| look.ended(Duration::from_secs(after))).unwrap();
        ended(2);
        assert_eq!(spot.looks(), Looks::Waits);
        // The next one lived long: that counts as the first again.
        ended(600);
        assert_eq!(spot.looks(), Looks::Waits);
        ended(1);
        assert_eq!(spot.looks(), Looks::Stopped);
        spot.again();
        assert_eq!(spot.looks(), Looks::Waits);
        ended(1);
        assert_eq!(spot.looks(), Looks::Waits);
    }

    fn drawn_as(theme: Theme) -> As {
        As { stamp: "a".into(), size: (1, 1), zoom: 1., theme }
    }

    #[test]
    fn the_pictures_nobody_sees_any_more_have_so_much_room_and_the_oldest_go_first() {
        let now = Instant::now();
        let spots: Vec<Spot> = (0..4).map(|_| Spot::new()).collect();
        let want = |spot: &Spot| Want { spot: spot.number(), sheet: Rc::new(sheet("a")), terminal: 1, at: NONE, scale: 2., far: 0, seen: true, calls: false };
        // Each is a third of that room.
        let (width, height) = (1024, HELD / 4 / 1024 / 3 + 1);
        for spot in &spots {
            desk(|desk| desk.pictured(spot.number(), WebPicture { width, height, pixels: vec![0; width * height * 4] }, drawn_as(LIGHT)));
        }
        let there = || spots.iter().map(|spot| matches!(spot.looks(), Looks::Is { .. })).collect::<Vec<_>>();
        let all: Vec<Want> = spots.iter().map(want).collect();
        desk(|desk| desk.drawn(1, &all, now));
        // Another window's frame says nothing of these.
        desk(|desk| desk.drawn(2, &[], now + ms(1)));
        assert_eq!(there(), [true; 4]);
        // The last leaves first, then the first: two have room.
        desk(|desk| desk.drawn(1, &all[..3], now + ms(1)));
        desk(|desk| desk.drawn(1, &all[1..3], now + ms(2)));
        assert_eq!(there(), [true; 4]);
        desk(|desk| desk.drawn(1, &[], now + ms(3)));
        assert_eq!(there(), [false, true, true, false]);
    }

    #[test]
    fn a_picture_in_other_colors_is_none_of_how_the_page_is() {
        let spot = Spot::new();
        desk(|desk| desk.pictured(spot.number(), WebPicture { width: 1, height: 1, pixels: vec![0; 4] }, drawn_as(LIGHT)));
        let is = |theme| look(spot.number(), |look| look.pictured(&drawn_as(theme))).unwrap();
        assert!(is(LIGHT) && !is(DARK));
    }
}
