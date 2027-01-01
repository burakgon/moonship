//! A Terminal on the App's screen: its screen kept in step with the Core's
//! by a thread of its own, and what the user does to it with the mouse, the
//! wheel and the keyboard.

use std::cell::Cell;
use std::io::Read;
use std::os::fd::AsRawFd;
use std::os::unix::net::UnixStream;
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

use desktop::window::{self, MouseKind, View, Waker, modifiers};

mod copy_mode;

use super::find_bar::{FindBar, Says};
use super::keys;
use super::renderer;
use super::sidebar::Rect;
use super::text_field::TextField;
use crate::cli;
use crate::sys;
use crate::wire::{self, Queue, Reply, Request};

/// The times the Panes' threads took in what the Core sent, for the control
/// channel's `stats`.
pub static READS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// How long a program drawing a synchronized frame keeps the screen as it
/// was before it is drawn anyway.
const SYNC_TIMEOUT: Duration = Duration::from_millis(150);

/// A program that ends this soon after the user typed to it was ended by
/// them: Control-C, /exit, `exit`, q.
const ENDED_BY_TYPING: Duration = Duration::from_secs(3);

/// How long what a find counted stands before what was printed since is
/// counted too: this long at least, and this many times as long as the Core
/// took to count.
const RECOUNT: Duration = Duration::from_millis(250);
const RECOUNT_SHARE: u32 = 4;

/// What the thread that reads the screen's changes shares with the main
/// thread.
pub struct Live {
    connection: super::connection::Connection,
    pub screen: vt::Screen,
    /// Bytes of the screen the Core is still sending: nothing is drawn
    /// until they have all come.
    pub owed: u64,
    /// The screen changed since it was last drawn.
    pub changed: bool,
    /// The Terminal is gone.
    pub done: bool,
    /// The Core told that the Terminal's output ended, its program's or
    /// its own: what a lost stream or a frame not understood never tells.
    ended: bool,
    /// The text its program last set the clipboard to, still to be set.
    pub clipboard: Option<String>,
    /// How many times its thread has connected to a Core: a Core started
    /// anew, after a crash, is told the size of the cells again.
    connections: u64,
    /// The connection that supplied this screen. A redraw while waiting
    /// for a new Core must still use the previous Core's image serials.
    screen_connection: u64,
    /// During recovery the previous program may no longer be running.
    /// Don't accept any input until the replacement screen is complete.
    recovering: bool,
    /// Whether its screen came whole, once. From then on that is what is
    /// shown, and what its program asked for is known.
    stands: bool,
    /// The screen that is to take its place, while it is on its way.
    coming: Option<Coming>,
    /// The window no longer shows it: its thread stops.
    detached: bool,
    /// The stream its thread reads now, to end when it is no longer shown:
    /// the thread puts each new one here when it attaches again.
    stream: Option<UnixStream>,
    /// The number the screen's first row had when the Core sent it: the
    /// history counts rows from there.
    first: u64,
    /// The number of the first row kept since a program cleared the history,
    /// as `clear` does; 0 where none has.
    kept: u64,
    /// Rows of the history the Core sent, not yet shown.
    viewport: Option<Viewport>,
    /// What the Core answered a find, by the number it was asked by: where
    /// the text is, if anywhere further, and which match of how many.
    found: Option<FoundReply>,
    /// How many times the Core has sent the screen anew at another width:
    /// its lines are broken anew, and its rows numbered so. Sent anew at the
    /// same width, as when it is higher or lower or this fell behind, they
    /// keep their numbers.
    reflowed: u64,
    /// A new screen may also change pixel size or colors without moving
    /// the rows. Keep that separate from history row numbering.
    screens: u64,
    /// How many times the screen has changed: a change drawn is still one
    /// the history shown may not show yet.
    version: u64,
}

/// A screen the Core sends in place of the one there is: after a resize, or
/// to a window that fell behind. It tells its rows first, then its pictures,
/// which can be tens of megabytes, and only then what its program asked for:
/// until it is whole nothing may go by it, neither what is drawn nor whose
/// the wheel is. A window that fell behind under a fast wheel took it for one
/// of a program that leaves the wheel to the history, and stayed there.
struct Coming {
    screen: vt::Screen,
    /// The number of its first row.
    first: u64,
    /// The connection it comes by.
    connection: u64,
}

impl Live {
    /// Whether part of its screen is still on its way.
    pub fn incomplete(&self) -> bool { self.owed > 0 }

    /// Whether there is nothing to show yet, not even what was seen last.
    pub fn blank(&self) -> bool {
        self.incomplete() && !self.stands
    }

    /// Whether the screen on its way has another size than the one there is.
    /// Not where the way it comes by broke: nobody knows for how long.
    fn turns(&self) -> bool {
        let way = self.stream.is_some() && !self.recovering;
        way && self.coming.as_ref().is_some_and(|coming| coming.screen.size() != self.screen.size())
    }

    /// The screen that was on its way is whole: it takes the place of the one
    /// there was.
    fn turn(&mut self) {
        self.stands = true;
        let Some(coming) = self.coming.take() else { return };
        self.screens += 1;
        if coming.screen.size().0 != self.screen.size().0 {
            self.reflowed += 1;
            self.kept = 0;
        }
        (self.screen, self.first, self.screen_connection) = (coming.screen, coming.first, coming.connection);
    }

    pub fn subscription(&self) -> Option<Subscription> {
        let key = Subscription(self.connections, self.connection.interruptions());
        (!self.connection.stale() && self.stream.is_some() && !self.recovering && !self.detached && !self.done).then_some(key)
    }

    pub fn accepting(&self) -> Option<Subscription> {
        self.subscription().filter(|_| !self.blank())
    }

    /// Whether the way to it is interrupted: what is typed waits for the next
    /// Core of this computer, and is for nobody on another one until its
    /// screen is back.
    pub fn away(&self) -> bool {
        self.subscription().is_none() && !self.done && !self.ended && !self.detached
    }

    /// Whether what was typed by this key is for the program there still:
    /// also once the Terminal is shown no more, as long as the way to it was
    /// not interrupted since.
    pub fn takes(&self, typed: Subscription) -> bool {
        let there = self.stream.is_some() || self.detached;
        !self.connection.stale() && there && !self.recovering && !self.done && typed == Subscription(self.connections, self.connection.interruptions())
    }

    /// Whether its program is over: then it waits for nothing.
    pub fn over(&self) -> bool {
        self.ended
    }

    /// Whether its connection broke and its screen is not whole again.
    pub fn comes_back(&self) -> bool {
        (self.stream.is_none() || self.recovering) && !self.done && !self.ended
    }
    /// The number of the screen's first row now.
    fn top(&self) -> u64 {
        self.first + self.screen.history_total()
    }
}

pub type Shared = Arc<Mutex<Live>>;

/// Where text looked for is: its first and last cells, as (row, column),
/// rows numbered as the history numbers them.
pub type Place = ((u64, u32), (u64, u32));

/// What the Core answered a find request: which request, where the text
/// matched, and optionally `(index, total)` from the newest.
struct FoundReply {
    asked: u64,
    place: Option<Place>,
    count: Option<(u32, u32)>,
}

/// Which match the find bar shows and how many matches there are in all: a
/// Terminal's from 1, the newest, a chat's from the first that was said.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Count {
    pub index: u32,
    pub total: u32,
}

impl Count {
    /// How the control channel tells it: e.g. `"3 of 14"`.
    pub fn label(self) -> String {
        format!("{} of {}", self.index, self.total)
    }

    /// How the find card writes it: `"3 of 2,403"`.
    pub fn written(self) -> String {
        format!("{} of {}", thousands(self.index as usize), thousands(self.total as usize))
    }

    /// How it does in little room: `"12K of 248K"`.
    pub fn short(self) -> String {
        format!("{} of {}", short(self.index), short(self.total))
    }
}

/// A count in few letters: "812", "9.8K", "248K", "1.2M".
fn short(n: u32) -> String {
    let tenths = |n: f64| (n * 10.0).floor() / 10.0;
    match f64::from(n) {
        many if many >= 1_000_000.0 => format!("{}M", tenths(many / 1_000_000.0)),
        many if many >= 10_000.0 => format!("{}K", (many / 1000.0).floor()),
        many if many >= 1000.0 => format!("{}K", tenths(many / 1000.0)),
        _ => n.to_string(),
    }
}

/// A count with its thousands apart: "2,403".
pub(super) fn thousands(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, digit) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

/// The text the find bar looks for in a Pane's Terminal, and what it found.
#[derive(Debug, Default)]
pub struct Finding {
    pub text: TextField,
    /// Where the text was found last; none once it was found nowhere.
    pub place: Option<Place>,
    /// Where it was found before the screen's lines were broken anew, until
    /// it is found again.
    lost: Option<(u64, u32)>,
    /// Which match is shown and how many there are; none before a counted
    /// answer, when nothing was found, or under a Core that does not count.
    pub count: Option<Count>,
    /// Nothing was found.
    pub missing: bool,
    /// The number the find asked last was asked by, and what it asked.
    asked: u64,
    look: Option<Look>,
    /// The screen's lines broken anew as often as when it was found, and its
    /// version as it was asked last: what changed since is not counted.
    reflowed: u64,
    version: u64,
    /// When it was asked last, and when it was answered last and how long
    /// that took; and for when a wake is on its way to count again.
    asked_at: Option<Instant>,
    told: Option<(Instant, Duration)>,
    due: Option<Instant>,
}

/// A find asked of the Core: from where, which way, and whether to go
/// round from the far end if nothing is found that way.
#[derive(Debug, Clone, Copy)]
struct Look {
    from: (u64, u32),
    backwards: bool,
    round: bool,
    /// Asked by the window itself, to count what was printed since: what it
    /// finds is not scrolled to.
    quiet: bool,
}

/// The rows of a Terminal as the window saw them last: as often as their
/// lines had been broken anew by then, where among them the screen began,
/// and its size.
#[derive(Debug, Clone, Copy, Default)]
struct Laid {
    reflowed: u64,
    top: u64,
    size: (u16, u16),
}

/// A link a Pane underlines: one a program marked, by its number in the
/// screen shown; or a URL in the text, by its first and last cells, as
/// (row, column).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Marked {
    Link(vt::Link),
    Text((usize, usize), (usize, usize)),
}

impl Marked {
    /// Whether a cell, in `style`, at `row` and `col`, is the link's.
    pub fn covers(self, style: &vt::Style, row: usize, col: usize) -> bool {
        match self {
            Marked::Link(link) => link == style.link,
            Marked::Text(first, last) => (first..=last).contains(&(row, col)),
        }
    }
}

pub fn lock(live: &Shared) -> std::sync::MutexGuard<'_, Live> {
    live.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Subscription(u64, u64);

pub(super) enum Input {
    Physical(window::Key),
    Paste(String),
    Keys(Vec<u8>),
}

pub(super) enum PasteResult {
    Sent,
    Review(Subscription, Vec<Input>),
    Gone,
}

impl Input {
    pub(super) fn multiline_paste(&self) -> bool {
        matches!(self, Self::Paste(text) if text.contains(['\r', '\n']))
    }

    /// How many lines it pastes: what comes after the last line's end is one
    /// more, if anything does.
    pub(super) fn pasted_lines(&self) -> usize {
        let Self::Paste(text) = self else { return 0 };
        let text = text.replace("\r\n", "\n");
        text.split(['\r', '\n']).count() - usize::from(text.is_empty() || text.ends_with(['\r', '\n']))
    }

    pub(super) fn size(&self) -> usize {
        match self {
            Self::Physical(key) => key.characters.len() + key.text.len() + key.shifted.len() + key.base.len(),
            Self::Paste(text) => text.len(),
            Self::Keys(bytes) => bytes.len(),
        }
    }
}

/// Rows from `top` on, as bytes that draw them, and the oldest row the
/// history keeps.
pub struct Viewport {
    top: u64,
    start: u64,
    bytes: Vec<u8>,
}

/// How long the scroll bar stays out once the history stops moving, or
/// the pointer leaves it or lets go of it, and how long it then takes to
/// fade: as macOS's overlay scroll bars.
const SCROLLER_SHOWN: Duration = Duration::from_millis(1000);
const SCROLLER_FADE: Duration = Duration::from_millis(250);

/// The scroll bar's thumb, in points: its width, how far it keeps from the
/// Pane's edges, and its shortest; and the width along the Pane's right
/// edge where the pointer brings it out.
const SCROLLER_WIDTH: f64 = 6.0;
const SCROLLER_INSET: f64 = 3.0;
const SCROLLER_LEAST: f64 = 24.0;
const SCROLLER_GUTTER: f64 = 14.0;

/// The scroll bar's thumb while it is out: a rectangle in pixels, and how
/// opaque it is, from 0 to 1, as it fades.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Thumb {
    pub x: i32,
    pub y: i32,
    pub width: u16,
    pub height: u16,
    pub opacity: f64,
}

/// The history shown in place of the screen, from row `top` on.
struct Back {
    top: u64,
    start: u64,
    screen: vt::Screen,
}

/// A request for the Core, and the Pane its reply is for, if it brings one.
pub type Ask = (Request, Option<Asker>);

/// Who waits on a request's reply.
pub enum Asker {
    /// Remote input and its original screen subscription.
    Input(Shared, Subscription),
    /// A Pane, told what the Core answered.
    Pane(Shared),
    /// The window binds early input to the id returned by this exact request.
    Opened(mpsc::Sender<Result<u32, String>>),
    /// The window, which would close Terminal `id` once it hears what runs
    /// in it.
    Closing(u32, Foregrounds),
    /// A Pane's find bar, told where its find, by its number, found the text.
    Found(Shared, u64),
    /// A single request and reply. Dismissing the UI drops the receiver.
    Reply(mpsc::Sender<(Request, Reply)>),
    /// The window, which puts on the pasteboard the text of a Terminal
    /// selected whole, or of rows out of sight.
    Copied(Copied),
}

/// The text of a Terminal selected whole, or of rows out of sight, as the
/// Core told it, for the pasteboard; None inside if the Core could not tell
/// it, as one of before Select All cannot.
pub type Copied = Arc<Mutex<Option<Option<String>>>>;

/// What the Core told of the programs in Terminals the window would close,
/// by Terminal: the program's name and whether closing ends work; None
/// when the Core could not tell.
pub type Foregrounds = Arc<Mutex<Vec<(u32, Option<(String, bool)>)>>>;

/// A screen kept in step with the Core's. It keeps no history: that stays
/// in the Core.
fn screen(cols: u16, rows: u16) -> vt::Screen {
    let mut screen = vt::Screen::new(cols, rows);
    screen.set_history_lines(0);
    screen
}

/// What a press and a drag select: cells, or the words or the lines they
/// touch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Unit {
    Cells,
    Words,
    Lines,
    /// The whole Terminal: every row shown, and the history's too.
    All,
}

/// What is selected, by its rows' own numbers: it stays on its text while
/// output goes on under it and the history scrolls, seen or not.
#[derive(Debug, Clone, Copy)]
pub struct Selection {
    /// What the press touched, and what the pointer touches.
    anchor: Touched,
    head: Touched,
    unit: Unit,
    /// The rows its numbers are of.
    of: Rows,
    /// The button that draws it is still down.
    held: bool,
}

/// How long what is selected shows nothing before it is let go: a program
/// may clear its screen only to draw it anew.
const LET_GO: Duration = Duration::from_millis(250);

/// A selection held past its Pane's top or bottom: where the pointer is,
/// when the history last went on under it, and what of a row it has gone
/// since.
#[derive(Debug, Clone, Copy)]
struct Pulled {
    mouse: window::Mouse,
    at: Instant,
    gone: f64,
}

/// How many rows a second the history goes, on if positive, under a pointer
/// held so many rows past the edge: at a pace to stop at a row by there, and
/// the faster the further out.
pub(super) fn pull_pace(past: f64) -> f64 {
    if past == 0.0 { 0.0 } else { past.signum() * (12.0 + 14.0 * past.abs()).min(160.0) }
}

/// A row, and the first and last columns of what is touched there: of a
/// character, a word, or the line.
type Touched = (u64, usize, usize);

/// The rows a number is of. Another's of the same number has nothing to do
/// with it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Rows {
    /// The main screen's and its history's, as the history counts them,
    /// until its lines are broken anew at another width.
    Main(u64),
    /// The alternate screen's, which keeps none that leave it, by how many
    /// have; until it is sent anew.
    Alternate(u64),
}

impl Selection {
    /// Its first and last cells; None of a press that selects none.
    fn ends(&self) -> Option<((u64, usize), (u64, usize))> {
        let (a, b) = if self.anchor <= self.head { (self.anchor, self.head) } else { (self.head, self.anchor) };
        (self.unit != Unit::Cells || a != b).then_some(((a.0, a.1), (b.0, b.2)))
    }

    /// The first and last cells of it on a screen of `size` whose first row
    /// is `top` of `of`; None where it is not there.
    fn span(&self, (of, top): (Rows, u64), size: (u16, u16)) -> Option<((usize, usize), (usize, usize))> {
        if self.unit == Unit::All {
            return Some(((0, 0), (usize::from(size.1) - 1, usize::from(size.0) - 1)));
        }
        let (first, last) = self.ends().filter(|_| self.of == of)?;
        in_sight(first, last, top, size)
    }

    /// Whether nothing is left of its text: its rows were cleared, as by
    /// `clear`, or left the alternate screen, or that screen is no more. Not
    /// while it is drawn, nor where the Core still keeps rows of it.
    fn gone(&self, live: &Live) -> bool {
        let Some((first, last)) = self.ends().filter(|_| !self.held && self.unit != Unit::All) else { return false };
        let alternate = live.screen.modes().alt_screen;
        let (top, kept) = match self.of {
            Rows::Alternate(of) if alternate && of == live.screens => (live.screen.scrolled(), live.screen.scrolled()),
            Rows::Main(of) if of == live.reflowed && alternate => return false,
            Rows::Main(of) if of == live.reflowed => (live.top(), live.kept),
            _ => return true,
        };
        if last.0 < kept {
            return true;
        }
        first.0.max(kept) >= top && in_sight(first, last, top, live.screen.size()).is_some_and(|(a, b)| live.screen.blank_between(a, b))
    }
}

/// The first and last cells of a screen of `size` between two others, by the
/// numbers of their rows, the screen's first being `top`; None where none is.
fn in_sight(first: (u64, usize), last: (u64, usize), top: u64, (cols, rows): (u16, u16)) -> Option<((usize, usize), (usize, usize))> {
    let (cols, end) = (usize::from(cols), top + u64::from(rows));
    if last.0 < top || first.0 >= end {
        return None;
    }
    let from = if first.0 < top { (0, 0) } else { ((first.0 - top) as usize, first.1) };
    let to = if last.0 >= end { (usize::from(rows) - 1, cols - 1) } else { ((last.0 - top) as usize, last.1) };
    Some((from, to))
}

/// A Terminal shown in the window.
pub struct Pane {
    remote: bool,
    pub id: u32,
    pub live: Shared,
    requests: mpsc::Sender<Ask>,
    /// Where it is drawn, in pixels from the window's top left, and the
    /// room it has there.
    pub at: (usize, usize),
    pub room: (usize, usize),
    /// A cell's size in pixels, and pixels to a point.
    cell: (usize, usize),
    scale: f64,
    /// Our natural size on the current connection, even while another
    /// window controls the program. Hidden Panes withdraw their size.
    told: Option<(u64, wire::WindowSize)>,
    /// The screen we already answered, even across a slow Bridge. Pointer
    /// drags must not queue a resize per pixel.
    fitted_at: Option<u64>,
    /// This tab was selected in another window. Register our size for
    /// the next handoff without sending a legacy resize as we mount.
    following: bool,
    /// When the program began the synchronized frame it is drawing.
    synchronized: Option<Instant>,
    /// The cell the pointer was last reported in: motion is reported once
    /// a cell.
    reported: Option<(u16, u16)>,
    /// Scrolling not yet a whole line, down and across.
    scrolled: (f64, f64),
    selection: Option<Selection>,
    /// Since when nothing is left of what is selected.
    gone: Option<Instant>,
    /// The history shown in place of the screen, if it is scrolled back,
    /// and the row asked for last.
    back: Option<Back>,
    /// The link under the pointer with ⌘ held: underlined.
    pub link: Option<Marked>,
    wanted: Option<u64>,
    /// A tab we just reattached to. Its first screen carries the row
    /// numbers and tells us whether the program now uses another screen.
    restore_top: Option<u64>,
    /// The text its find bar looks for, while the bar is open; and where
    /// that is in the rows drawn, for all of it to be lit.
    finding: Option<Finding>,
    lit: Vec<renderer::Cells>,
    /// Its card is at the foot, as it would lie over what it found at the
    /// top.
    low: Cell<bool>,
    /// Where its rows were as they were drawn last.
    rows: Cell<Option<renderer::Grid>>,
    /// Its chat is shown in place of its Terminal: its find bar looks in
    /// the chat, and the Core is not asked.
    pub talk: bool,
    /// That chat was drawn over it last: nothing its program draws is seen,
    /// asks for a frame, or is waited for.
    pub covered: bool,
    /// Its agent sleeps: its last screen is there to be read and chosen
    /// from, and nothing goes to a program.
    pub asleep: bool,
    /// Where copy mode is reading and what it has selected, while on.
    copy: Option<copy_mode::CopyMode>,
    /// The screen's version when the history shown was asked for.
    seen: u64,
    /// When the user last typed to its program, or pasted or dropped what
    /// it was sent.
    typed: Option<Instant>,
    /// Decode physical keys and pastes with the modes of this Pane's complete screen.
    keyboard: keys::Keyboard,
    pending: Vec<Input>,
    waiting_on: Option<Subscription>,
    buffered: usize,
    since: Instant,
    /// The Core told that its Terminal's output ended.
    over: bool,
    /// The history's oldest row as the Core last told it, and the count of
    /// the times its lines had been broken anew then, which numbers the rows
    /// anew: the scroll bar measures the history from it.
    oldest: Option<(u64, u64)>,
    laid: Laid,
    /// When the scroll bar starts to fade, once out; and where its thumb is
    /// held, in pixels from the thumb's top, while it is dragged.
    scroller: Option<Instant>,
    gripped: Option<f64>,
    pulled: Option<Pulled>,
}

/// What was typed for a Terminal before its screen was there, for the Pane
/// that shows it next.
pub struct Typed {
    inputs: Vec<Input>,
    bytes: usize,
    since: Instant,
}

/// How long a Core may take for the first screen of a Terminal that opens a
/// window of its own, which is made as large as that is.
const ATTACHES: Duration = Duration::from_secs(10);
/// How long the window waits for a tab that is pressed, for its line and its
/// screen: as a rule they are there at once, and nothing else is seen before.
const COMES_AT_ONCE: Duration = Duration::from_millis(250);

/// Attaches to Terminal `id`: the stream its changes come on, and the
/// screen they come to.
pub fn attach(id: u32, connection: &super::connection::Connection) -> Result<(UnixStream, Shared), String> {
    match attaching(id, connection.stream(false), ATTACHES).map_err(|e| e.to_string())? {
        (stream, Some(first)) => attached(stream, &first, connection),
        (_, None) => Err("Moonship’s background program does not answer".into()),
    }
}

/// Asks for it on a line of its own. Its answer, where that comes `within`.
fn attaching(id: u32, line: std::io::Result<UnixStream>, within: Duration) -> std::io::Result<(UnixStream, Option<Vec<u8>>)> {
    let mut stream = line?;
    cli::for_output(&stream);
    wire::send(&mut stream, &Request::Attach { id }.encode())?;
    let mut comes = [sys::PollFd { fd: stream.as_raw_fd(), events: sys::POLLIN, revents: 0 }];
    let first = match sys::poll(&mut comes, within)? {
        0 => None,
        _ => Some(wire::receive(&mut stream, wire::MAX_FRAME)?),
    };
    Ok((stream, first))
}

fn attached(stream: UnixStream, first: &[u8], connection: &super::connection::Connection) -> Result<(UnixStream, Shared), String> {
    match Reply::decode(first) {
        Some(Reply::Attached { cols, rows, len }) => {
            let live = subscribed(Some(&stream), cols, rows, len, connection.clone());
            Ok((stream, live))
        }
        Some(Reply::Failed { reason }) => Err(reason),
        other => Err(format!("unexpected reply: {other:?}")),
    }
}

/// A line for a tab that comes in front, where one is to be had at once. It is
/// made beside the window, which would stand still for as long as its Core is
/// looked for otherwise, or lets nobody in.
fn line_at_once(connection: &super::connection::Connection) -> std::io::Result<UnixStream> {
    let (made, comes) = mpsc::channel();
    let connection = connection.clone();
    std::thread::spawn(move || made.send(connection.stream(false)));
    comes.recv_timeout(COMES_AT_ONCE).unwrap_or_else(|_| Err(std::io::ErrorKind::TimedOut.into()))
}

/// What a tab shows that comes in front. Nobody waits here for its Core: where
/// that does not answer at once, or there is no line, the reader goes on for
/// it, and installs the first screen as it does after a break. A remote split
/// starts all its subscriptions in the same round trip.
pub fn subscribe(id: u32, connection: &super::connection::Connection) -> Result<(Option<UnixStream>, Shared), String> {
    let (began, line) = (Instant::now(), line_at_once(connection));
    let within = if connection.remote() { Duration::ZERO } else { COMES_AT_ONCE.saturating_sub(began.elapsed()) };
    match attaching(id, line, within) {
        Ok((stream, Some(first))) => attached(stream, &first, connection).map(|(stream, live)| (Some(stream), live)),
        Ok((stream, None)) => {
            let live = subscribed(Some(&stream), 80, 24, u64::MAX, connection.clone());
            Ok((Some(stream), live))
        }
        Err(_) => Ok((None, subscribed(None, 80, 24, u64::MAX, connection.clone()))),
    }
}

fn next_connection() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

fn subscribed(stream: Option<&UnixStream>, cols: u16, rows: u16, owed: u64, connection: super::connection::Connection) -> Shared {
    let connections = next_connection();
    let live = Live {
        connection,
        screen: screen(cols, rows),
        owed,
        changed: true,
        done: false,
        ended: false,
        clipboard: None,
        connections,
        screen_connection: connections,
        recovering: false,
        stands: false,
        coming: None,
        detached: false,
        stream: stream.and_then(|stream| stream.try_clone().ok()),
        first: 0,
        kept: 0,
        viewport: None,
        found: None,
        reflowed: 0,
        screens: 0,
        version: 0,
    };
    Arc::new(Mutex::new(live))
}

/// What a test types into: a Terminal whose screen is there.
#[cfg(test)]
pub fn there(stream: &UnixStream, connection: super::connection::Connection) -> (Shared, Subscription) {
    let live = subscribed(Some(stream), 80, 24, 0, connection);
    let typed = lock(&live).subscription().unwrap();
    (live, typed)
}

/// Takes in the screen's changes until the Terminal is gone. When the Core
/// crashes, or there was no line to it, attaches to the one the Keeper starts
/// next, which sends the screen afresh.
pub fn read(mut stream: Option<UnixStream>, id: u32, live: &Shared, waker: &Waker) {
    let connection = lock(live).connection.clone();
    let mut inbox = Queue::default();
    let mut buf = vec![0; 64 * 1024];
    loop {
        let n = match stream.as_mut().map(|stream| stream.read(&mut buf)) {
            Some(Ok(n @ 1..)) => n,
            _ => {
                {
                    let mut shared = lock(live);
                    if shared.detached {
                        return;
                    }
                    shared.stream = None;
                }
                connection.screen_ready(false);
                waker.wake();
                inbox.clear();
                // The route can change again between opening the stream
                // and subscribing. An Attach is safe to repeat.
                let attached = loop {
                    let Some(mut next) = connection.reconnect(|| !lock(live).detached) else { break None };
                    cli::for_output(&next);
                    if wire::send(&mut next, &Request::Attach { id }.encode()).is_ok() {
                        break Some(next);
                    }
                    std::thread::sleep(std::time::Duration::from_millis(20));
                };
                match attached {
                    Some(next) => {
                        let mut shared = lock(live);
                        if shared.detached {
                            return;
                        }
                        shared.stream = next.try_clone().ok();
                        shared.connections = next_connection();
                        if connection.remote() {
                            shared.owed = u64::MAX;
                            shared.recovering = true;
                        }
                        drop(shared);
                        stream = Some(next);
                        continue;
                    }
                    None => break,
                }
            }
        };
        inbox.push(&buf[..n]);
        READS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        if take(&mut inbox, live, || waker.wake()) {
            return;
        }
    }
    lock(live).done = true;
    waker.wake();
}

/// Takes every whole frame from `inbox` into `live`, waking the window if
/// it must draw; returns whether the Terminal is done.
fn take(inbox: &mut Queue, live: &Shared, wake: impl FnOnce()) -> bool {
    // Part of a frame changes nothing: the screen is not even locked.
    if matches!(inbox.peek_frame(wire::MAX_FRAME), Ok(None)) {
        return false;
    }
    let mut live = lock(live);
    // Whole and changed, the screen has a frame on its way.
    let was_ready = live.changed && live.owed == 0;
    let (mut anew, mut copied) = (false, false);
    loop {
        let frame = match inbox.peek_frame(wire::MAX_FRAME) {
            Ok(Some(frame)) => frame,
            Ok(None) => break,
            Err(()) => {
                live.done = true;
                break;
            }
        };
        let len = frame.len();
        if let Some(bytes) = Reply::output(frame) {
            let live = &mut *live;
            let into = live.coming.as_mut().map_or(&mut live.screen, |coming| &mut coming.screen);
            let epoch = into.history_epoch();
            into.feed(bytes);
            let cleared = into.history_epoch() != epoch;
            // Answers to the program's queries come from the Core,
            // never from here; the clipboard it sets, from here: this
            // person's, whichever computer it runs on.
            for event in into.take_events() {
                if let vt::Event::Clipboard(text) = event {
                    live.clipboard = Some(text);
                    copied = true;
                }
            }
            if cleared && live.coming.is_none() {
                live.kept = live.top();
            }
            live.owed = live.owed.saturating_sub(bytes.len() as u64);
        } else {
            match Reply::decode(frame) {
                // The Core starts over: after a resize, or when this fell
                // behind. What there is stays until all of that is here.
                Some(Reply::Attached { cols, rows, len }) => {
                    live.stands |= live.owed == 0;
                    live.coming = Some(Coming { screen: screen(cols, rows), first: 0, connection: live.connections });
                    live.owed = len;
                    // The first is shown as nothing until it is whole.
                    if !live.stands {
                        live.turn();
                        live.stands = false;
                    }
                    anew = true;
                }
                Some(Reply::Numbered { first }) => {
                    let live = &mut *live;
                    *live.coming.as_mut().map_or(&mut live.first, |coming| &mut coming.first) = first;
                }
                Some(Reply::Done) => (live.done, live.ended) = (true, true),
                Some(Reply::Failed { .. }) => live.done = true,
                _ => {}
            }
        }
        inbox.consume_frame(len);
        if live.owed == 0 {
            live.turn();
        }
        // What is still on its way changes nothing of what there is.
        if live.coming.is_none() {
            live.changed = true;
            live.version += 1;
        }
    }
    // The window is woken as the screen becomes whole and changed; what
    // comes while a frame waits for the display is drawn with that frame.
    // Woken too when the Terminal ends, or the Core sends the screen anew;
    // and for what is copied, which waits for no frame: a covered window has
    // none, and the person is about to paste in the one that covers it.
    let done = live.done;
    if !was_ready && live.owed == 0 {
        live.recovering = false;
        live.connection.screen_ready(true);
    }
    let wake_now = (!was_ready && live.owed == 0) || done || anew || copied;
    drop(live);
    if wake_now {
        wake();
    }
    done
}

/// Takes in where find number `asked` found the text: nowhere if the Core
/// is of before Find, and refuses it.
pub fn found(live: &Shared, asked: u64, reply: &[u8]) {
    let (place, count) = match Reply::decode(reply) {
        Some(Reply::Found { place, count }) => (place, count),
        _ => (None, None),
    };
    lock(live).found = Some(FoundReply { asked, place, count });
}

/// Takes in a reply the Core sent for a Pane.
pub fn answered(live: &Shared, reply: &[u8]) {
    if let Some(Reply::Scrollback { top, start, bytes, .. }) = Reply::decode(reply) {
        lock(live).viewport = Some(Viewport { top, start, bytes });
    }
}

impl Pane {
    pub fn new(id: u32, live: Shared, requests: mpsc::Sender<Ask>, cell: (usize, usize), scale: f64) -> Pane {
        let remote = lock(&live).connection.remote();
        Pane {
            remote,
            id,
            live,
            requests,
            at: (0, 0),
            room: (0, 0),
            cell,
            scale,
            synchronized: None,
            reported: None,
            scrolled: (0.0, 0.0),
            selection: None,
            gone: None,
            back: None,
            link: None,
            wanted: None,
            restore_top: None,
            finding: None,
            lit: Vec::new(),
            low: Cell::new(false),
            rows: Cell::new(None),
            talk: false,
            covered: false,
            asleep: false,
            copy: None,
            seen: 0,
            told: None,
            typed: None,
            fitted_at: None,
            following: false,
            keyboard: keys::Keyboard::default(),
            pending: Vec::new(),
            waiting_on: None,
            buffered: 0,
            since: Instant::now(),
            over: false,
            oldest: None,
            laid: Laid::default(),
            scroller: None,
            pulled: None,
            gripped: None,
        }
    }

    /// Whether the user ended its program: the Core told that its output
    /// ended a moment after they typed to it. Told once, as it is first
    /// told.
    pub fn ended_by_user(&mut self) -> bool {
        if !lock(&self.live).ended || std::mem::replace(&mut self.over, true) {
            return false;
        }
        self.typed.is_some_and(|at| at.elapsed() < ENDED_BY_TYPING)
    }

    /// Takes in what its threads brought, showing history that came; then
    /// whether it must be drawn again, and whether the Terminal is gone.
    pub fn woken(&mut self, view: View) -> (bool, bool) {
        self.resume_reading_if_ready();
        let (changed, done, viewport, top, size, connections, found, reflowed, version, whole) = {
            let mut live = lock(&self.live);
            let changed = live.changed && live.owed == 0 && !self.covered;
            let version = if live.owed == 0 { live.version } else { self.seen };
            (changed, live.done, live.viewport.take(), live.top(), live.screen.size(), live.connections, live.found.take(), live.reflowed, version, live.owed == 0)
        };
        if !self.pending.is_empty() {
            self.flush_input();
        }
        let found = self.take_found(view, found, reflowed);
        if whole {
            self.lay_out(Laid { reflowed, top, size }, version, || view.request_frame());
            if let Some(rest) = self.recount(version, Instant::now()) {
                view.waker().wake_after(rest);
            }
        }
        if self.let_go(Instant::now()) {
            view.request_frame();
        }
        // Rejoining a Bridge offers our size, without taking it from
        // someone who has been working on the other computer.
        if let Some((told, size)) = self.told
            && told != connections
        {
            self.present(connections, size, None);
        }
        if let Some(viewport) = viewport
            && self.take_page(viewport, top, size, reflowed)
        {
            view.request_frame();
        }
        if self.copying() {
            let shared = self.live.clone();
            self.refresh_copy(&lock(&shared));
            self.copy_answered(view);
            return (changed || found, done);
        }
        self.refresh_history(top, size.1, version);
        (changed || found, done)
    }

    /// Shows a page of history the Core sent, while one is wanted and it
    /// is above the screen; whether it does. A page asked for before the
    /// one wanted now is shown too: the Core answers in order, so the one
    /// wanted comes after it, and meanwhile the history moves with the
    /// wheel though the Core answers slower than it turns.
    fn take_page(&mut self, viewport: Viewport, top: u64, size: (u16, u16), reflowed: u64) -> bool {
        self.oldest = Some((viewport.start, reflowed));
        if self.wanted.is_none() || viewport.top >= top {
            return false;
        }
        let mut screen = screen(size.0, size.1);
        screen.feed(&viewport.bytes);
        // Asked for rows the history no longer keeps, it got its oldest.
        if self.wanted.is_some_and(|wanted| wanted < viewport.start) {
            self.wanted = Some(viewport.start);
        }
        self.back = Some(Back { top: viewport.top, start: viewport.start, screen });
        true
    }

    /// Takes in that the screen is whole, its rows `laid` out so. A page of
    /// the history has the size the screen had as it was asked for: at
    /// another size it is asked for again, from the row it began with. Where
    /// the lines were broken anew too, all rows but the oldest have other
    /// numbers: what was shown, and what was found, is about as far down
    /// all of them as it was, and exactly where no line is longer than a
    /// row.
    fn lay_out(&mut self, laid: Laid, version: u64, request_frame: impl FnOnce()) {
        let before = std::mem::replace(&mut self.laid, laid);
        if before.size == laid.size || before.size.0 == 0 {
            return;
        }
        let oldest = self.oldest.map_or(0, |(oldest, _)| oldest);
        let down = |row: u64| row.saturating_sub(oldest) as f64;
        let all = |laid: Laid| down(laid.top + u64::from(laid.size.1));
        let anew = |row: u64| match before.reflowed == laid.reflowed || all(before) == 0. {
            true => row,
            false => oldest + (down(row) / all(before) * all(laid)).round() as u64,
        };
        if before.reflowed != laid.reflowed
            && let Some(place) = self.finding.as_mut().and_then(|finding| finding.lost.as_mut())
        {
            let cols = u32::from(laid.size.0);
            *place = (anew(place.0) + u64::from(place.1 / cols), place.1 % cols);
        }
        if let Some(wanted) = self.wanted.filter(|_| !self.copying()) {
            match anew(wanted) {
                to if to >= laid.top => self.leave_history_with(request_frame),
                to => self.want_at(to, version),
            }
        }
    }

    /// Notes, as a frame was drawn, whether anything is left of what is
    /// selected; how long to wait where that is new, to let it go then.
    pub fn watch_selection(&mut self, live: &Live, now: Instant) -> Option<Duration> {
        if !self.selection.is_some_and(|selection| selection.gone(live)) {
            self.gone = None;
            return None;
        }
        (self.gone.is_none()).then(|| {
            self.gone = Some(now);
            LET_GO + Duration::from_millis(2)
        })
    }

    /// Lets go of a selection that nothing has been left of for a while, so
    /// that its ground does not stay behind over blank rows; whether it did.
    fn let_go(&mut self, now: Instant) -> bool {
        if self.gone.is_none_or(|since| now < since + LET_GO) {
            return false;
        }
        self.gone = None;
        let live = lock(&self.live);
        let gone = live.owed == 0 && self.selection.is_some_and(|selection| selection.gone(&live));
        drop(live);
        if gone {
            self.selection = None;
        }
        gone
    }

    /// History shown with the screen's rows below it shows them as they
    /// are now: asked for again if the screen changed while a frame waited.
    pub fn drawn(&mut self, live: &Live) {
        if self.copying() {
            self.refresh_copy(live);
            return;
        }
        self.refresh_history(live.top(), live.screen.size().1, live.version);
    }

    /// Where the history shows rows of the live screen too, ask for it
    /// again on a change. A scroll may already have asked for another
    /// page. Refresh that one so a late answer cannot undo the scroll.
    fn refresh_history(&mut self, top: u64, rows: u16, version: u64) {
        if version != self.seen
            && let Some(back) = &self.back
            && back.top + u64::from(rows) > top
        {
            self.want_at(self.wanted.unwrap_or(back.top), version);
        }
    }

    /// The text its find bar looks for, while the bar is open.
    pub fn finding(&self) -> Option<&Finding> {
        self.finding.as_ref()
    }

    /// What the bar over it says, if it has one.
    pub fn says(&self) -> Option<Says<'_>> {
        if let Some(copy) = &self.copy {
            return Some(copy.says());
        }
        let finding = self.finding.as_ref()?;
        let acts = finding.place.is_some() || finding.count.is_some();
        Some(Says { name: "", text: Some(&finding.text), status: FindBar::status(finding), acts })
    }

    /// The text that is typed in that bar, if any is.
    pub fn sought(&mut self) -> Option<&mut TextField> {
        match &mut self.copy {
            Some(copy) => copy.sought(),
            None => self.finding.as_mut().map(|finding| &mut finding.text),
        }
    }

    /// Opens its find bar. All that an open one says is selected, for other
    /// text to be typed in its place.
    pub fn open_finding(&mut self, view: View) {
        self.leave_copy(view);
        match &mut self.finding {
            Some(finding) => finding.text.select_all(),
            None => {
                let reflowed = lock(&self.live).reflowed;
                self.finding = Some(Finding { reflowed, ..Finding::default() });
                self.low.set(false);
            }
        }
        view.request_frame();
    }

    /// Closes its find bar, leaving the history shown as it is.
    pub fn close_finding(&mut self, view: View) {
        if self.finding.take().is_some() {
            view.request_frame();
        }
    }

    /// Changes the text its find bar looks for, or moves in it, and looks
    /// for what it says then, if that is something else.
    pub fn edit_finding(&mut self, view: View, change: impl FnOnce(&mut TextField) -> bool) {
        let Some(finding) = &mut self.finding else { return };
        if change(&mut finding.text) {
            self.find_changed();
        }
        view.request_frame();
    }

    /// Looks for the text the bar has now: from where the text before it was
    /// found on, up, as it is typed; from the end if it was not.
    fn find_changed(&mut self) {
        let Some(finding) = &mut self.finding else { return };
        let from = finding.place.map_or((u64::MAX, 0), |((row, col), _)| (row, col + 1));
        if finding.text.value.trim().is_empty() {
            (finding.place, finding.count, finding.missing, finding.look) = (None, None, false, None);
            return;
        }
        self.look(Look { from, backwards: true, round: true, quiet: false });
    }

    /// Looks in its find bar for what is selected, as Terminal.app's,
    /// iTerm2's and Ghostty's ⌘E: the first row's text alone, as the bar
    /// holds one line, found where it is selected, so that Find Next goes
    /// on from there. Nothing selected, or only blanks: nothing.
    pub fn find_selected(&mut self, view: View) {
        if self.copying() {
            return self.find_copy(view);
        }
        if self.selects_all() {
            return;
        }
        let (text, from) = {
            let live = lock(&self.live);
            let shown = self.shown(&live);
            let Some((first, last)) = self.selection.and_then(|s| s.span(self.numbering(&live), shown.size())) else { return };
            let text = shown.text_between(first, last);
            let line = text.split('\n').next().unwrap_or_default().to_owned();
            let top = self.back.as_ref().map_or(live.top(), |back| back.top);
            // Up from just past its first cell: it is found first.
            (line, (top + first.0 as u64, first.1 as u32 + 1))
        };
        self.find_at(view, text, from);
    }

    /// Looks in its find bar for `text`, up from `from` on.
    pub fn find_at(&mut self, view: View, text: String, from: (u64, u32)) {
        if text.trim().is_empty() {
            return;
        }
        self.open_finding(view);
        let Some(finding) = &mut self.finding else { return };
        finding.text = TextField::new(text, true);
        (finding.place, finding.count, finding.missing) = (None, None, false);
        self.look(Look { from, backwards: true, round: true, quiet: false });
        view.request_frame();
    }

    /// Finds the text again: further up, `older`, else further down; round
    /// from the far end if it is not there.
    pub fn find_further(&mut self, older: bool) {
        let Some(finding) = &self.finding else { return };
        if finding.text.value.trim().is_empty() {
            return;
        }
        let from = match finding.place {
            Some(((row, col), _)) if older => (row, col),
            Some(((row, col), _)) => (row, col + 1),
            None if older => (u64::MAX, 0),
            None => (0, 0),
        };
        self.look(Look { from, backwards: older, round: true, quiet: false });
    }

    /// Asks the Core where the text is.
    fn look(&mut self, look: Look) {
        if self.talk {
            return;
        }
        let version = lock(&self.live).version;
        let Some(finding) = &mut self.finding else { return };
        finding.asked += 1;
        finding.look = Some(look);
        (finding.version, finding.asked_at) = (version, Some(Instant::now()));
        let (row, col) = look.from;
        let request = Request::Find { id: self.id, text: finding.text.value.clone(), row, col, backwards: look.backwards, count: true };
        let _ = self.requests.send((request, Some(Asker::Found(self.live.clone(), finding.asked))));
    }

    /// What was printed since the text was looked for may hold it too, or be
    /// where it was: it is looked for again from where it was found, and
    /// nothing is scrolled to. A program can print faster than a long
    /// history is looked through, so that what was counted stands a while:
    /// how long still, where the window is not woken for that yet.
    fn recount(&mut self, version: u64, now: Instant) -> Option<Duration> {
        let finding = self.finding.as_mut().filter(|_| !self.talk)?;
        if finding.look.is_some() || finding.version == version || finding.text.value.trim().is_empty() {
            return None;
        }
        if let Some((at, took)) = finding.told
            && let next = at + RECOUNT.max(took * RECOUNT_SHARE)
            && now < next
        {
            // A little later, as a timer may be a little early.
            let rest = next - now + Duration::from_millis(2);
            return (finding.due.replace(next) != Some(next)).then_some(rest);
        }
        let from = finding.place.map(|(first, _)| first).or(finding.lost.take()).map_or((u64::MAX, 0), |(row, col)| (row, col + 1));
        self.look(Look { from, backwards: true, round: true, quiet: true });
        None
    }

    /// Takes in what the Core answered the find asked last, if it did: shows
    /// the place found, or asks again round from the far end; whether the
    /// bar changed. A screen sent anew at another width numbers its rows
    /// anew, as its lines are laid out anew: a place found before is looked
    /// for again. At the same width they keep their numbers, higher or
    /// lower or as while a Terminal outruns the window, and a find that
    /// takes the Core a while is still answered.
    fn take_found(&mut self, view: View, found: Option<FoundReply>, reflowed: u64) -> bool {
        self.apply_found(found, reflowed, || view.request_frame())
    }

    /// What the chat in its place found: which match is shown of how many,
    /// and whether none is.
    pub fn found_in_chat(&mut self, (count, missing): (Option<(u32, u32)>, bool)) -> bool {
        let Some(finding) = &mut self.finding else { return false };
        let count = count.map(|(index, total)| Count { index, total });
        let changed = finding.count != count || finding.missing != missing;
        (finding.count, finding.missing, finding.place) = (count, missing, None);
        changed
    }

    fn apply_found(&mut self, found: Option<FoundReply>, reflowed: u64, request_frame: impl FnOnce()) -> bool {
        if self.talk {
            return false;
        }
        let Some(finding) = &mut self.finding else { return false };
        let mut changed = false;
        if std::mem::replace(&mut finding.reflowed, reflowed) != reflowed {
            finding.lost = finding.place.take().map(|(first, _)| first).or(finding.lost);
            let had_count = finding.count.take().is_some();
            changed = finding.lost.is_some() || had_count;
            // Counted again at once.
            (finding.told, finding.version) = (None, u64::MAX);
            // A find asked before may be answered in the rows' old numbers,
            // as its answer comes another way than the screen: it is asked
            // again, from the end, and its answer not heeded.
            if let Some(look) = finding.look {
                let from = if look.backwards { (u64::MAX, 0) } else { (0, 0) };
                self.look(Look { from, ..look });
                return true;
            }
        }
        let Some(FoundReply { place, count, .. }) = found.filter(|reply| reply.asked == finding.asked) else { return changed };
        let Some(look) = finding.look.take() else { return changed };
        let now = Instant::now();
        finding.told = Some((now, finding.asked_at.map_or(Duration::ZERO, |asked| now.saturating_duration_since(asked))));
        let before = (finding.place, finding.count, finding.missing);
        match place {
            Some(place) => {
                let count = count.filter(|&(index, total)| index > 0 && index <= total).map(|(index, total)| Count { index, total });
                (finding.place, finding.count, finding.missing) = (Some(place), count, false);
                if !look.quiet {
                    self.show_row_with(place.0.0, request_frame);
                    return true;
                }
            }
            // When the Core already counted zero matches across the whole
            // history, wrapping round from the far end would find nothing too.
            None if look.round && !matches!(count, Some((_, 0))) => {
                let look = match look {
                    // What was found is gone, and all before it: the nearest
                    // after it.
                    Look { quiet: true, .. } => Look { backwards: false, round: false, ..look },
                    Look { backwards: true, .. } => Look { from: (u64::MAX, 0), round: false, ..look },
                    _ => Look { from: (0, 0), round: false, ..look },
                };
                self.look(look);
                return true;
            }
            None => (finding.place, finding.count, finding.missing) = (None, None, true),
        }
        changed || !look.quiet || before != (finding.place, finding.count, finding.missing)
    }

    /// Scrolls the history so that row `row` is shown, in the middle if it
    /// was not: the screen if it is there. A page of the history goes on with
    /// the main screen's rows, so those of the alternate one are seen only
    /// where they are.
    fn show_row_with(&mut self, row: u64, request_frame: impl FnOnce()) {
        let (top, rows, alternate) = {
            let live = lock(&self.live);
            (live.top(), u64::from(live.screen.size().1), live.screen.modes().alt_screen)
        };
        if alternate && row >= top {
            return self.leave_history_with(request_frame);
        }
        let shown = self.wanted.unwrap_or(top);
        if (shown..shown + rows).contains(&row) {
            return;
        }
        match row.saturating_sub(rows / 2) {
            to if to >= top => self.leave_history_with(request_frame),
            to => self.want(to),
        }
    }

    /// Whether the Pane can be drawn now: its screen has come whole, and
    /// the program is not in the middle of a synchronized frame. Asks for
    /// another frame while it waits for one. A chat over it waits for none
    /// of this: it is drawn while the program is halfway through its own.
    ///
    /// While another screen is on its way in place of what there is, that
    /// stays, and the rest of the window goes on: many pictures or a narrow
    /// line take seconds. Only one of another size, as after a resize, is
    /// waited for a moment, so that nothing jumps.
    pub fn ready(&mut self, live: &Live, view: View) -> bool {
        self.ready_with(live, || view.request_frame())
    }

    fn ready_with(&mut self, live: &Live, request_frame: impl FnOnce()) -> bool {
        if self.covered {
            self.synchronized = None;
            return true;
        }
        if live.blank() {
            // The reader wakes the window once the rest has come.
            return false;
        }
        self.synchronized = match (live.screen.modes().synchronized || live.turns(), self.synchronized) {
            (true, None) => Some(Instant::now()),
            (true, since) => since,
            (false, _) => None,
        };
        if self.synchronized.is_some_and(|since| since.elapsed() < SYNC_TIMEOUT) {
            request_frame();
            return false;
        }
        true
    }

    /// The Pane as the renderer draws it: the history if it is scrolled
    /// back, else the screen, with what an input method composes.
    pub fn view<'a>(&'a self, live: &'a Live, composing: (&'a str, usize)) -> renderer::View<'a> {
        let shown = self.shown(live);
        let top = self.back.as_ref().map_or(live.top(), |back| back.top);
        let selection = self.copy_selection(top).or_else(|| {
            let (a, b) = self.selection?.span(self.numbering(live), shown.size())?;
            Some(renderer::Selection { top: 0, a: (a.0 as u64, a.1), b: (b.0 as u64, b.1), shape: vt::Shape::Cells })
        });
        let copy_cursor = self.copy_cursor(top, shown);
        let composing = if self.back.is_some() { ("", 0) } else { composing };
        // The images of the history shown are the screen's, which keeps
        // them above its top.
        let first = self.back.as_ref().map_or(0, |back| back.top as i64 - live.top() as i64);
        let (connection, pictures) = (live.screen_connection, (&live.screen, first));
        // What an input method composes goes to the find bar while it is open.
        let composing = if self.finding.is_some() || self.copying() { ("", 0) } else { composing };
        let found = self.found_cells(live);
        let grid = self.grid(shown);
        self.rows.set(Some(grid));
        renderer::View {
            id: self.id,
            connection,
            screen: shown,
            pictures,
            grid,
            covered: self.covered,
            cursor: !self.copying() && self.back.is_none(),
            focused: true,
            copy_cursor,
            composing,
            selection,
            link: self.link,
            found,
            lit: &self.lit,
        }
    }

    /// Looks where in the rows it draws next the text of its find is.
    pub fn light(&mut self, live: &Live) {
        let text = self.finding.as_ref().filter(|_| !self.talk).map_or("", |finding| &finding.text.value);
        self.lit = if text.trim().is_empty() {
            Vec::new()
        } else {
            let shown = self.shown(live);
            let top = shown.history_total();
            let cell = |(row, col): (u64, usize)| (row.saturating_sub(top) as usize, col);
            // What the alternate screen hides is not looked through, though a
            // page of the history goes on with it.
            let hidden = self.back.as_ref().filter(|_| live.screen.modes().alt_screen).map(|back| live.top().saturating_sub(back.top) as usize);
            let places = shown.find_shown(text).into_iter().map(|at| (cell(at.first), cell(at.last)));
            places.filter(|(first, _)| hidden.is_none_or(|row| first.0 < row)).collect()
        };
    }

    /// What its card is not to lie over, in pixels of the window: the match
    /// its find shows, and the line copy mode's cursor is in.
    fn keeps_clear(&self, live: &Live) -> Vec<Rect> {
        let shown = self.shown(live);
        let grid = self.grid(shown);
        let line = |row: usize, x: i32, end: i32| Rect { x, y: grid.y(row), width: end - x, height: grid.y(row + 1) - grid.y(row) };
        if self.copying() {
            let top = self.back.as_ref().map_or(live.top(), |back| back.top);
            let (x, width) = (self.at.0 as i32, self.room.0 as i32);
            return self.copy_cursor(top, shown).map(|cursor| line(cursor.row, x, x + width)).into_iter().collect();
        }
        let Some((first, last)) = self.found_cells(live) else { return Vec::new() };
        let cols = usize::from(shown.size().0);
        (first.0..=last.0)
            .map(|row| line(row, grid.x(if row == first.0 { first.1 } else { 0 }), grid.x(if row == last.0 { last.1 + 1 } else { cols })))
            .collect()
    }

    /// Whether its card is at the foot.
    pub fn card_low(&self) -> bool {
        self.low.get()
    }

    /// Puts its card, which `over` lays out at the top or at the foot, where
    /// it hides nothing of what it is about, now that `live` is drawn: it
    /// stays where it is until it would, and does not go where it would too.
    pub fn turn_card(&self, live: &Live, over: impl Fn(bool) -> FindBar) {
        let (low, clear) = (self.low.get(), self.keeps_clear(live));
        if over(low).covers(&clear) && !over(!low).covers(&clear) {
            self.low.set(!low);
        }
    }

    /// The first and last cells of the screen shown that the find bar found,
    /// as (row, column), if any are shown.
    fn found_cells(&self, live: &Live) -> Option<((usize, usize), (usize, usize))> {
        let ((first, first_col), (last, last_col)) = self.finding.as_ref().and_then(|f| f.place).or_else(|| self.copy_found())?;
        let top = self.back.as_ref().map_or(live.top(), |back| back.top);
        let cells = in_sight((first, first_col as usize), (last, last_col as usize), top, live.screen.size())?;
        // A Core of before looks behind the alternate screen, where rows of
        // the same numbers say something else.
        let behind = self.finding.is_some() && self.back.is_none() && live.screen.modes().alt_screen && !self.lit.contains(&cells);
        (!behind).then_some(cells)
    }

    /// The screen shown: the history if it is scrolled back, else the
    /// screen. What is selected and what links lead to are read from it.
    fn shown<'a>(&'a self, live: &'a Live) -> &'a vt::Screen {
        self.back.as_ref().map_or(&live.screen, |back| &back.screen)
    }

    /// Which rows are shown, and the number of the first.
    fn numbering(&self, live: &Live) -> (Rows, u64) {
        match &self.back {
            Some(back) => (Rows::Main(live.reflowed), back.top),
            None if live.screen.modes().alt_screen => (Rows::Alternate(live.screens), live.screen.scrolled()),
            None => (Rows::Main(live.reflowed), live.top()),
        }
    }

    /// What is selected, as text, as much of it as is in sight.
    pub fn selected(&self) -> Option<String> {
        if self.selects_all() {
            return None;
        }
        let live = lock(&self.live);
        let shown = self.shown(&live);
        self.selection.and_then(|s| s.span(self.numbering(&live), shown.size())).map(|(first, last)| shown.text_between(first, last))
    }

    /// What Copy takes of what it shows: nothing where that is blank, as Copy
    /// never empties the pasteboard.
    pub fn copies(&self) -> Option<String> {
        let text = if self.selects_all() { Some(self.shown_text()) } else { self.selected() };
        text.filter(|text| !text.is_empty())
    }

    /// What the Core is to be asked for what is selected, where that is not
    /// all in sight: the whole Terminal, or text that output or the wheel
    /// has scrolled away. What leaves the alternate screen no one keeps.
    pub fn selects_beyond(&self) -> Option<Request> {
        let selection = self.selection?;
        if self.selects_all() {
            return Some(Request::Text { id: self.id });
        }
        let live = lock(&self.live);
        let (of, top) = self.numbering(&live);
        let (first, last) = selection.ends().filter(|_| selection.of == of && matches!(of, Rows::Main(_)))?;
        let shown = top..top + u64::from(live.screen.size().1);
        if shown.contains(&first.0) && shown.contains(&last.0) {
            return None;
        }
        let at = |(row, col): (u64, usize)| (row, col as u32);
        Some(Request::CopyText { id: self.id, a: at(first), b: at(last), shape: vt::Shape::Cells })
    }

    /// Whether there is something to copy, in sight or not.
    pub fn selects(&self) -> bool {
        self.selects_beyond().is_some() || self.copies().is_some()
    }

    /// Selects the whole Terminal, its history too, which the Core keeps.
    pub fn select_all(&mut self, view: View) {
        self.leave_copy(view);
        self.selection = Some(Selection { anchor: (0, 0, 0), head: (0, 0, 0), unit: Unit::All, of: Rows::Main(0), held: false });
        view.request_frame();
    }

    /// Clears the history and what stands above its cursor, and with it what
    /// was selected there. A program on the alternate screen keeps both.
    pub fn clear_scrollback(&mut self, view: View) {
        self.leave_copy(view);
        self.leave_history(view);
        if !lock(&self.live).screen.modes().alt_screen {
            self.selection = None;
        }
        let _ = self.requests.send((Request::Clear { id: self.id }, None));
    }

    /// Whether the whole Terminal is selected: its text is the Core's to tell.
    pub fn selects_all(&self) -> bool {
        self.selection.is_some_and(|s| s.unit == Unit::All)
    }

    /// The text of what it shows: the screen, or the history shown.
    pub fn shown_text(&self) -> String {
        let live = lock(&self.live);
        self.shown(&live).all_text()
    }

    pub fn follow(&mut self) {
        self.following = true;
    }

    /// Fit to our own cells. A temporary fit of somebody else's screen
    /// never changes the size we offer to the program.
    pub fn fit(
        &mut self,
        room: (usize, usize),
        cell: (usize, usize),
        scale: f64,
        colors: vt::Colors,
        visible: bool,
    ) {
        (self.cell, self.scale, self.room) = (cell, scale, room);
        if !visible {
            self.withdraw();
            return;
        }
        let size = wire::WindowSize {
            cols: (room.0 / cell.0).clamp(1, vt::MAX_COLS as usize) as u16,
            rows: (room.1 / cell.1).clamp(1, vt::MAX_ROWS as usize) as u16,
            cell: (cell.0 as u16, cell.1 as u16),
            colors,
        };
        let connection = lock(&self.live).connections;
        if self.told != Some((connection, size)) {
            self.present(connection, size, None);
        }
    }

    fn present(&mut self, connection: u64, size: wire::WindowSize, claim: Option<u64>) {
        let intent = if claim.is_some() {
            wire::Presentation::Claim
        } else if self.following {
            wire::Presentation::Follow
        } else {
            wire::Presentation::Offer
        };
        let _ = self.requests.send((
            Request::Present {
                id: self.id,
                size: Some(size),
                intent,
            },
            None,
        ));
        self.told = Some((connection, size));
        self.fitted_at = claim;
        self.reported = None;
    }

    fn withdraw(&mut self) {
        if self.told.take().is_some() {
            let _ = self.requests.send((
                Request::Present {
                    id: self.id,
                    size: None,
                    intent: wire::Presentation::Offer,
                },
                None,
            ));
        }
    }

    /// A local interaction returns the program to this window. A redraw
    /// or an incoming screen alone must never cause a resize contest.
    pub fn reclaim_size(&mut self) {
        let Some((_, size)) = self.told else { return };
        self.following = false;
        let live = lock(&self.live);
        if self.fitted_at == Some(live.screens) {
            return;
        }
        // The first interaction claims even an identical grid. After
        // that, don't answer our own resize with another one. Older
        // Cores send a whole screen even if the size didn't change.
        if self.fitted_at.is_some()
            && live.owed == 0
            && live.screen.size() == (size.cols, size.rows)
            && live
                .screen
                .cell_pixels()
                .is_none_or(|cell| cell == size.cell)
            && live
                .screen
                .colors()
                .is_none_or(|colors| colors == size.colors)
        {
            self.fitted_at = Some(live.screens);
            return;
        }
        let (connection, screens) = (live.connections, live.screens);
        drop(live);
        self.present(connection, size, Some(screens));
    }

    fn grid(&self, screen: &vt::Screen) -> renderer::Grid {
        renderer::Grid::fit(self.at, self.room, self.cell, screen.size())
    }

    /// What is left in sight of the row that `bar`, over the Pane's foot,
    /// cuts in half: it is covered as well, so that whole rows end there.
    pub fn half_row(&self, bar: Rect) -> Option<Rect> {
        let top = self.rows.get()?.whole_over(bar.y);
        (top < bar.y).then(|| Rect { y: top, height: bar.y - top, ..bar })
    }

    fn mouse_position(&self, x: f64, y: f64) -> (u16, u16, u32, u32) {
        let live = lock(&self.live);
        let grid = self.grid(&live.screen);
        let (col, row) = grid.cell_at(x, y);
        let cell = live
            .screen
            .cell_pixels()
            .map(|(w, h)| (usize::from(w), usize::from(h)))
            .unwrap_or(self.cell);
        let (x, y) = grid.pixel_at(x, y, cell);
        (col, row, x, y)
    }

    /// The link at a point, as shown, on the screen or in the history
    /// scrolled back to: one a program marked, else a URL in the text; and
    /// where it leads. Scrolled back, a URL that reaches the last cell shown
    /// may go on in a row not shown: it is none, rather than part of one,
    /// which could lead elsewhere.
    pub fn link_at(&self, x: f64, y: f64) -> Option<(Marked, String)> {
        let live = lock(&self.live);
        let shown = self.shown(&live);
        let (col, row) = self.grid(shown).position(x, y);
        let (cols, rows) = shown.size();
        if !(0.0..f32::from(cols)).contains(&col) || !(0.0..f32::from(rows)).contains(&row) {
            return None;
        }
        let (row, col) = (row as usize, col as usize);
        let cell = shown.line(row).get(col)?;
        let corner = (usize::from(rows) - 1, usize::from(cols) - 1);
        match shown.link(cell) {
            Some(uri) => Some((Marked::Link(cell.style.link), uri.to_owned())),
            None => shown.url_at(row, col).filter(|url| self.back.is_none() || url.last != corner).map(|url| (Marked::Text(url.first, url.last), url.text)),
        }
    }

    /// What may name a file at a point, as shown, in the order to look for
    /// it. Scrolled back, one that reaches the last cell shown may go on in a
    /// row not shown, as a URL may.
    pub fn names_at(&self, x: f64, y: f64) -> Vec<vt::Url> {
        let live = lock(&self.live);
        let shown = self.shown(&live);
        let (col, row) = self.grid(shown).position(x, y);
        let (cols, rows) = shown.size();
        if !(0.0..f32::from(cols)).contains(&col) || !(0.0..f32::from(rows)).contains(&row) {
            return Vec::new();
        }
        let corner = (usize::from(rows) - 1, usize::from(cols) - 1);
        let mut names = shown.names_at(row as usize, col as usize);
        names.retain(|name| self.back.is_none() || name.last != corner);
        names
    }

    /// Gives the mouse to the program, if it tracks it and Shift is not
    /// held; else it selects.
    pub fn mouse(&mut self, view: View, mouse: window::Mouse) {
        if self.scroll_bar(view, &mouse) {
            return;
        }
        let modes = lock(&self.live).screen.modes();
        if self.asleep || modes.mouse == vt::MouseTracking::None || mouse.modifiers & modifiers::SHIFT != 0 {
            self.select(view, mouse);
            return;
        }
        let button = match mouse.button {
            0 => vt::MouseButton::Left,
            1 => vt::MouseButton::Right,
            2 => vt::MouseButton::Middle,
            3 => vt::MouseButton::Back,
            4 => vt::MouseButton::Forward,
            _ => return,
        };
        let (col, row, x, y) = self.mouse_position(mouse.x, mouse.y);
        let event = match mouse.kind {
            MouseKind::Down => vt::MouseEvent::Press(button),
            MouseKind::Up => vt::MouseEvent::Release(button),
            kind => {
                let pixels = modes.mouse_format == vt::MouseFormat::SgrPixels;
                if !pixels && self.reported == Some((col, row)) {
                    return;
                }
                vt::MouseEvent::Motion { held: (kind == MouseKind::Dragged).then_some(button) }
            }
        };
        self.reported = Some((col, row));
        let event = vt::Mouse {
            event,
            col,
            row,
            x,
            y,
            modifiers: keys::held(mouse.modifiers),
        };
        if let Some(bytes) = modes.mouse(event) {
            self.report(bytes);
        }
    }

    /// A press of the left button starts a selection, of cells, or of the
    /// words or lines it touches for a double or triple click; a drag moves
    /// its end, and so does a single press with Shift, as in Terminal.app,
    /// iTerm2 and Ghostty.
    fn select(&mut self, view: View, mouse: window::Mouse) {
        self.hold_past_edge(mouse);
        self.select_with(mouse, || view.request_frame());
    }

    /// Notes a selection dragged past the Pane's top or bottom, or that it
    /// no longer is. The alternate screen has no history to go on in.
    fn hold_past_edge(&mut self, mouse: window::Mouse) {
        let out = mouse.kind == MouseKind::Dragged && mouse.button == 0 && self.past_edge(mouse.y) != 0.0;
        let drawn = self.selection.is_some_and(|s| s.unit != Unit::All) && !lock(&self.live).screen.modes().alt_screen;
        let (at, gone) = self.pulled.map_or_else(|| (Instant::now(), 0.0), |pulled| (pulled.at, pulled.gone));
        self.pulled = (out && drawn).then_some(Pulled { mouse, at, gone });
    }

    /// How far a pointer at `y` is past the Pane's bottom, or, less than 0,
    /// past its top, in rows. Its last pixel is past it: a window may have
    /// none outside on that side.
    fn past_edge(&self, y: f64) -> f64 {
        let (top, bottom) = (self.at.1 as f64, (self.at.1 + self.room.1) as f64 - 1.0);
        let by = if y <= top { y - top - 1.0 } else if y >= bottom { y - bottom + 1.0 } else { 0.0 };
        by / self.cell.1.max(1) as f64
    }

    /// The rows the history is to go now under a selection held past the
    /// edge, on if positive: a frame that came late makes no leap.
    fn pulled_rows(&mut self, now: Instant) -> i64 {
        let Some(mut pulled) = self.pulled else { return 0 };
        let passed = now.saturating_duration_since(pulled.at).min(Duration::from_millis(100));
        pulled.gone += pull_pace(self.past_edge(pulled.mouse.y)) * passed.as_secs_f64();
        let rows = pulled.gone.trunc();
        pulled.gone -= rows;
        pulled.at = now;
        self.pulled = Some(pulled);
        rows as i64
    }

    /// Goes on with a selection held past the Pane's top or bottom, a frame
    /// at a time: the history goes under the pointer, and the selection's
    /// end with it, as in every text on the Mac.
    pub fn pull_on(&mut self, view: View) {
        let Some(Pulled { mouse, .. }) = self.pulled else { return };
        let rows = self.pulled_rows(Instant::now());
        if rows != 0 {
            self.scroll_back(view, -rows);
        }
        // The rows shown may have come since the pointer last moved.
        self.select_with(mouse, || {});
        let (top, start) = (lock(&self.live).top(), self.back.as_ref().map_or(0, |back| back.start));
        let shown = self.wanted.unwrap_or(top);
        if if self.past_edge(mouse.y) < 0.0 { shown > start } else { shown < top } {
            self.bring_out_scroller(view);
        }
    }

    fn select_with(&mut self, mouse: window::Mouse, request_frame: impl FnOnce()) {
        if mouse.button != 0 {
            return;
        }
        let live = lock(&self.live);
        let (shown, (of, top)) = (self.shown(&live), self.numbering(&live));
        let (col, row) = self.grid(shown).cell_at(mouse.x, mouse.y);
        let held = self.selection.filter(|s| s.unit != Unit::All);
        let extends = mouse.modifiers & modifiers::SHIFT != 0 && mouse.clicks == 1 && held.is_some_and(|s| s.of == of);
        let unit = match (mouse.kind, mouse.clicks) {
            (MouseKind::Down, _) if extends => held.map_or(Unit::Cells, |s| s.unit),
            (MouseKind::Down, 2) => Unit::Words,
            (MouseKind::Down, 3..) => Unit::Lines,
            (MouseKind::Down, _) => Unit::Cells,
            _ => held.map_or(Unit::Cells, |s| s.unit),
        };
        let (row, col) = (usize::from(row), usize::from(col));
        let (first, last) = match unit {
            Unit::Cells => shown.character_at(row, col),
            Unit::Words => shown.word_at(row, col),
            Unit::Lines | Unit::All => (0, usize::from(shown.size().0) - 1),
        };
        let touched = (top + row as u64, first, last);
        drop(live);
        match mouse.kind {
            MouseKind::Down if !extends => self.selection = Some(Selection { anchor: touched, head: touched, unit, of, held: true }),
            MouseKind::Down | MouseKind::Dragged => self.drag_to(touched, of),
            MouseKind::Up | MouseKind::Moved => {}
        }
        if let Some(selection) = &mut self.selection {
            selection.held = matches!(mouse.kind, MouseKind::Down | MouseKind::Dragged);
        }
        if mouse.kind != MouseKind::Moved {
            request_frame();
        }
    }

    /// Moves the end of the selection the pointer has, where the rows are
    /// still those it began in.
    fn drag_to(&mut self, touched: Touched, of: Rows) {
        match &mut self.selection {
            Some(selection) if selection.of == of => selection.head = touched,
            selection => *selection = None,
        }
    }

    /// Steps of the wheel for the program, a line each: a trackpad's points
    /// are counted in lines of the cells' height. What is in sight is what
    /// moves: the history where that is shown, whatever the program asks for.
    pub fn scroll(&mut self, view: View, scroll: window::Scroll) {
        if let Some(rows) = self.scroll_with(scroll, || view.request_frame()) {
            self.copy_scroll(view, rows);
        }
    }

    /// The same; how many rows copy mode is to go down, while it is on.
    fn scroll_with(&mut self, scroll: window::Scroll, request_frame: impl Fn()) -> Option<i64> {
        let modes = {
            let live = lock(&self.live);
            if live.blank() {
                return None;
            }
            live.screen.modes()
        };
        let lines = |delta: f64| if scroll.precise { delta * self.scale / self.cell.1 as f64 } else { delta };
        self.scrolled = (self.scrolled.0 + lines(scroll.dy), self.scrolled.1 + lines(scroll.dx));
        let (down, across) = (self.scrolled.0.trunc(), self.scrolled.1.trunc());
        self.scrolled = (self.scrolled.0 - down, self.scrolled.1 - across);
        if self.copying() {
            return (down != 0.0).then_some(-down as i64);
        }
        let back = self.back.is_some();
        let (col, row, x, y) = self.mouse_position(scroll.x, scroll.y);
        // Positive toward the top and the left of what is scrolled.
        let steps = [
            (if down > 0.0 { vt::Wheel::Up } else { vt::Wheel::Down }, down.abs() as usize),
            (if across > 0.0 { vt::Wheel::Left } else { vt::Wheel::Right }, across.abs() as usize),
        ];
        for (wheel, count) in steps {
            let event = vt::Mouse { event: vt::MouseEvent::Wheel(wheel), col, row, x, y, modifiers: keys::held(scroll.modifiers) };
            if count == 0 {
                continue;
            }
            match modes.mouse(event).filter(|_| !self.asleep && !back) {
                Some(bytes) => (0..count).for_each(|_| self.report(bytes.clone())),
                // The main screen's history scrolls instead.
                None if (back || !modes.alt_screen) && matches!(wheel, vt::Wheel::Up | vt::Wheel::Down) => {
                    let rows = count as i64 * if wheel == vt::Wheel::Up { 1 } else { -1 };
                    self.scroll_back_with(rows, &request_frame);
                    self.bring_out_scroller_with(&request_frame);
                }
                None => {}
            }
        }
        None
    }

    /// The scroll bar's thumb while it is out: while the wheel moves the
    /// history and a moment after, while the pointer is along the Pane's
    /// right edge, and while the thumb is held; then it fades. None on the
    /// alternate screen, without history, or before the Core has told
    /// where the history starts.
    pub fn thumb(&self, live: &Live, now: Instant) -> Option<Thumb> {
        let opacity = match (self.gripped, self.scroller) {
            (Some(_), _) => 1.0,
            (None, Some(until)) if now <= until => 1.0,
            (None, Some(until)) => 1.0 - (now - until).as_secs_f64() / SCROLLER_FADE.as_secs_f64(),
            (None, None) => return None,
        };
        if opacity <= 0.0 {
            return None;
        }
        let (x, y, width, height) = self.thumb_place(live)?;
        Some(Thumb { x: x as i32, y: y as i32, width: width as u16, height: height as u16, opacity })
    }

    /// Where the scroll bar's thumb is, in pixels, out or not: its track
    /// runs down the Pane's right edge, the thumb as long, of it, as the
    /// screen is of all the rows, and as far down as the rows shown are.
    fn thumb_place(&self, live: &Live) -> Option<(f64, f64, f64, f64)> {
        let (oldest, top) = (self.oldest_row(live)?, live.top());
        if live.screen.modes().alt_screen || top <= oldest {
            return None;
        }
        let rows = u64::from(live.screen.size().1);
        let shown = crate::between(self.wanted.or(self.back.as_ref().map(|back| back.top)).unwrap_or(top), oldest, top);
        let px = |points: f64| (points * self.scale).round();
        let track = self.room.1 as f64 - 2.0 * px(SCROLLER_INSET);
        let height = (track * rows as f64 / (top - oldest + rows) as f64).max(px(SCROLLER_LEAST)).min(track);
        let y = self.at.1 as f64 + px(SCROLLER_INSET) + (track - height) * (shown - oldest) as f64 / (top - oldest) as f64;
        let width = px(SCROLLER_WIDTH);
        Some((self.at.0 as f64 + self.room.0 as f64 - px(SCROLLER_INSET) - width, y, width, height))
    }

    /// The history's oldest row, unless its lines were broken anew since the
    /// Core told it.
    fn oldest_row(&self, live: &Live) -> Option<u64> {
        self.oldest.filter(|&(_, reflowed)| reflowed == live.reflowed).map(|(oldest, _)| oldest)
    }

    /// Brings the scroll bar out, or keeps it out, for a moment more.
    fn bring_out_scroller(&mut self, view: View) {
        self.bring_out_scroller_with(|| view.request_frame());
    }

    fn bring_out_scroller_with(&mut self, request_frame: impl FnOnce()) {
        self.scroller = Some(Instant::now() + SCROLLER_SHOWN);
        request_frame();
    }

    /// Takes what the mouse does to the scroll bar, as macOS's overlay one:
    /// the pointer along the Pane's right edge brings it out; out, a press
    /// on its thumb holds it, and the history follows it as it is dragged,
    /// and a press on its track above or below the thumb shows a screen
    /// more back or on. Whether it took the mouse from the Terminal.
    fn scroll_bar(&mut self, view: View, mouse: &window::Mouse) -> bool {
        if let Some(grip) = self.gripped {
            match mouse.kind {
                MouseKind::Dragged => self.drag_thumb(view, mouse.y - grip),
                MouseKind::Up => {
                    self.gripped = None;
                    self.bring_out_scroller(view);
                }
                _ => {}
            }
            return true;
        }
        let place = self.thumb_place(&lock(&self.live));
        let Some((_, y, _, height)) = place else { return false };
        let along = mouse.x >= self.at.0 as f64 + self.room.0 as f64 - SCROLLER_GUTTER * self.scale;
        let out = self.scroller.is_some_and(|until| Instant::now() <= until + SCROLLER_FADE);
        match mouse.kind {
            MouseKind::Moved if along => {
                self.bring_out_scroller(view);
                false
            }
            MouseKind::Down if along && out && mouse.button == 0 => {
                if (y..y + height).contains(&mouse.y) {
                    self.gripped = Some(mouse.y - y);
                } else {
                    self.page(view, if mouse.y < y { 1 } else { -1 });
                }
                self.bring_out_scroller(view);
                true
            }
            _ => false,
        }
    }

    /// Shows the rows the thumb, its top dragged to pixel `to`, stands for.
    fn drag_thumb(&mut self, view: View, to: f64) {
        let (place, oldest, top) = {
            let live = lock(&self.live);
            (self.thumb_place(&live), self.oldest_row(&live), live.top())
        };
        let (Some((_, _, _, height)), Some(oldest)) = (place, oldest) else { return };
        let px = |points: f64| (points * self.scale).round();
        let (start, track) = (self.at.1 as f64 + px(SCROLLER_INSET), self.room.1 as f64 - 2.0 * px(SCROLLER_INSET));
        let fraction = if track > height { ((to - start) / (track - height)).clamp(0.0, 1.0) } else { 1.0 };
        let row = oldest + ((top - oldest) as f64 * fraction).round() as u64;
        if row >= top {
            self.leave_history(view);
        } else if Some(row) != self.wanted {
            self.want(row);
        }
        view.request_frame();
    }

    /// Shows the history `pages` screens further back (forward if
    /// negative), from its oldest row at most, back to the screen at the
    /// end; nothing while the alternate screen is shown, as the wheel.
    pub fn page(&mut self, view: View, pages: i64) {
        let (rows, alternate) = {
            let live = lock(&self.live);
            (i64::from(live.screen.size().1), live.screen.modes().alt_screen)
        };
        if self.copying() {
            self.copy_scroll(view, pages.saturating_mul(rows).saturating_neg());
        } else if !alternate {
            self.scroll_back(view, pages.saturating_mul(rows).max(-i64::MAX));
        }
    }

    /// Shows the history `rows` rows further back (forward if negative),
    /// back to the screen at the end.
    fn scroll_back(&mut self, view: View, rows: i64) {
        self.scroll_back_with(rows, || view.request_frame());
    }

    fn scroll_back_with(&mut self, rows: i64, request_frame: impl FnOnce()) {
        let top = lock(&self.live).top();
        let from = self.wanted.unwrap_or(top);
        let start = self.back.as_ref().map_or(0, |back| back.start);
        let to = from.saturating_add_signed(-rows).max(start);
        if to >= top {
            self.leave_history_with(request_frame);
        } else if Some(to) != self.wanted {
            self.want(to);
        }
    }

    /// The row its program is at, counted from the first it ever had: none
    /// while that takes the whole screen for itself.
    pub(super) fn row(&self) -> Option<u64> {
        let live = lock(&self.live);
        (!live.blank() && !live.screen.modes().alt_screen).then(|| live.top() + live.screen.cursor().row as u64)
    }

    pub(super) fn reading_position(&self) -> Option<u64> {
        self.wanted.or(self.restore_top)
    }

    pub(super) fn restore_reading(&mut self, top: Option<u64>) {
        self.restore_top = top;
    }

    fn resume_reading_if_ready(&mut self) {
        let Some(row) = self.restore_top else { return };
        let version = {
            let live = lock(&self.live);
            if live.blank() {
                return;
            }
            self.restore_top = None;
            if row >= live.top() || live.screen.modes().alt_screen {
                return;
            }
            live.version
        };
        self.want_at(row, version);
    }

    fn want(&mut self, top: u64) {
        let version = lock(&self.live).version;
        self.want_at(top, version);
    }

    fn want_at(&mut self, top: u64, version: u64) {
        self.restore_top = None;
        self.wanted = Some(top);
        self.seen = version;
        let _ = self.requests.send((Request::Scrollback { id: self.id, top }, Some(Asker::Pane(self.live.clone()))));
    }

    /// Shows the screen again.
    pub fn leave_history(&mut self, view: View) {
        self.leave_history_with(|| view.request_frame());
    }

    fn leave_history_with(&mut self, request_frame: impl FnOnce()) {
        self.restore_top = None;
        let (wanted, back) = (self.wanted.take(), self.back.take());
        if wanted.is_some() || back.is_some() {
            request_frame();
        }
    }

    /// Hold input only for a live subscription that hasn't finished drawing.
    /// A disconnect, even if it heals before the next UI wake, invalidates it.
    pub(super) fn queue(&mut self, input: Input) -> bool {
        let (origin, modes, ready) = {
            let live = lock(&self.live);
            let origin = if self.remote {
                let Some(key) = live.subscription() else {
                    self.pending.clear();
                    self.keyboard = Default::default();
                    return false;
                };
                Some(key)
            } else {
                None
            };
            (origin, live.screen.modes(), !live.blank())
        };
        if !self.pending.is_empty() && self.waiting_on != origin {
            self.pending.clear();
            self.keyboard = Default::default();
        }
        if !ready && (self.remote || matches!(input, Input::Paste(_)) || !self.pending.is_empty()) {
            if self.pending.is_empty() {
                self.waiting_on = origin;
                self.buffered = 0;
                self.since = Instant::now();
            }
            let size = input.size();
            if self.remote && (self.pending.len() >= 1024 || self.buffered.saturating_add(size) > 8 << 20) {
                // Never append a Return to an incomplete paste.
                self.buffered = usize::MAX;
                return false;
            }
            self.buffered = self.buffered.saturating_add(size);
            self.pending.push(input);
            return true;
        }
        if !self.pending.is_empty() && !self.drain(origin, modes) {
            return false;
        }
        self.deliver(input, modes, origin)
    }

    pub fn key(&mut self, key: window::Key) -> bool {
        self.queue(Input::Physical(key))
    }

    pub fn send(&mut self, bytes: Vec<u8>) {
        if !bytes.is_empty() {
            self.queue(Input::Keys(bytes));
        }
    }

    pub fn paste(&mut self, text: String) {
        self.queue(Input::Paste(text));
    }

    /// Takes out what waits here for its screen, as another Pane is to show
    /// its Terminal. What was typed before the way there was interrupted is
    /// for nobody.
    pub fn take_typed(&mut self) -> Option<Typed> {
        let current = !self.remote || self.waiting_on.is_some_and(|typed| lock(&self.live).takes(typed));
        let inputs = std::mem::take(&mut self.pending);
        (current && !inputs.is_empty()).then_some(Typed { inputs, bytes: self.buffered, since: self.since })
    }

    /// Goes on with it, before anything is typed here.
    pub fn go_on_with(&mut self, typed: Typed) {
        let Typed { inputs, bytes, since } = typed;
        self.waiting_on = lock(&self.live).subscription().filter(|_| self.remote);
        (self.pending, self.buffered, self.since) = (inputs, bytes, since);
    }

    // An attached screen can be empty while the shell is still starting.
    // Unless the program asked for bracketed paste, even a trailing newline
    // could act as Return. Decide and encode with the same snapshot of modes.
    pub(super) fn paste_batch(&mut self, inputs: Vec<Input>, approved: Option<Subscription>) -> PasteResult {
        let (subscription, modes, ready, away) = {
            let live = lock(&self.live);
            (live.subscription(), live.screen.modes(), !live.blank(), live.away())
        };
        let Some(subscription) = subscription else {
            // The programs of this computer go on without its Core: what needs
            // no question waits for the next one, as what is typed does.
            if self.remote || !away || approved.is_some() || !ready || !modes.bracketed_paste {
                return PasteResult::Gone;
            }
            self.drain(None, modes);
            for input in inputs {
                self.deliver(input, modes, None);
            }
            return PasteResult::Sent;
        };
        if approved.is_none() && (!ready || !modes.bracketed_paste) {
            return PasteResult::Review(subscription, inputs);
        }
        if !ready || approved.is_some_and(|key| key != subscription) {
            return PasteResult::Gone;
        }
        let origin = self.remote.then_some(subscription);
        if !self.pending.is_empty() && (self.waiting_on != origin || !self.drain(origin, modes)) {
            return PasteResult::Gone;
        }
        for input in inputs {
            self.deliver(input, modes, origin);
        }
        PasteResult::Sent
    }

    fn flush_input(&mut self) {
        let modes = {
            let live = lock(&self.live);
            if self.remote && (self.waiting_on.is_none() || live.subscription() != self.waiting_on) {
                self.pending.clear();
                self.keyboard = Default::default();
                return;
            }
            if live.blank() {
                return;
            }
            live.screen.modes()
        };
        self.drain(self.waiting_on, modes);
    }

    fn drain(&mut self, origin: Option<Subscription>, modes: vt::Modes) -> bool {
        if self.remote && (self.buffered == usize::MAX || self.since.elapsed() > Duration::from_secs(3)) {
            self.pending.clear();
            self.keyboard = Default::default();
            return false;
        }
        for input in std::mem::take(&mut self.pending) {
            self.deliver(input, modes, origin);
        }
        true
    }

    fn deliver(&mut self, input: Input, modes: vt::Modes, origin: Option<Subscription>) -> bool {
        let bytes = match input {
            Input::Physical(key) => self.keyboard.bytes(&key, &modes),
            Input::Paste(text) => modes.paste(&text),
            Input::Keys(bytes) => bytes,
        };
        if bytes.is_empty() {
            return false;
        }
        self.typed = Some(Instant::now());
        self.write(bytes, origin);
        true
    }

    /// Mouse reports reflect the screen under the pointer and never wait.
    fn report(&self, bytes: Vec<u8>) {
        let origin = if self.remote {
            let Some(key) = lock(&self.live).accepting() else { return };
            Some(key)
        } else {
            None
        };
        self.write(bytes, origin);
    }

    fn write(&self, bytes: Vec<u8>, origin: Option<Subscription>) {
        if !bytes.is_empty() && !self.asleep {
            let origin = origin.map(|key| Asker::Input(self.live.clone(), key));
            let _ = self.requests.send((Request::Write { id: self.id, bytes }, origin));
        }
    }
}

impl Drop for Pane {
    /// Stops the thread that reads its changes: it is shown no more.
    fn drop(&mut self) {
        self.withdraw();
        let mut live = lock(&self.live);
        live.detached = true;
        if let Some(stream) = live.stream.take() {
            let _ = stream.shutdown(std::net::Shutdown::Both);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(super) fn test_live(owed: u64, changed: bool) -> Shared {
        Arc::new(Mutex::new(Live {
            connection: Default::default(),
            screen: screen(20, 5),
            owed,
            changed,
            done: false,
            ended: false,
            clipboard: None,
            connections: 1,
            screen_connection: 1,
            recovering: false,
            stands: false,
            coming: None,
            detached: false,
            stream: None,
            first: 0,
            kept: 0,
            viewport: None,
            found: None,
            reflowed: 0,
            screens: 0,
            version: 0,
        }))
    }

    fn attaching() -> (Pane, mpsc::Receiver<Ask>) {
        let live = test_live(u64::MAX, true);
        lock(&live).stream = Some(UnixStream::pair().unwrap().0);
        let (send, rx) = mpsc::channel();
        let mut pane = Pane::new(42, live, send, (8, 16), 1.);
        pane.remote = true;
        (pane, rx)
    }

    #[test]
    fn reattaching_waits_for_a_complete_normal_screen_unless_the_user_has_moved_on() {
        let (mut pane, rx) = attaching();
        pane.restore_reading(Some(42));
        pane.resume_reading_if_ready();
        assert_eq!(pane.reading_position(), Some(42));
        assert!(rx.try_recv().is_err());

        // A key returned us to live output before a slow Bridge answered.
        pane.leave_history_with(|| {});
        {
            let mut live = lock(&pane.live);
            live.owed = 0;
            live.first = 100;
        }
        pane.resume_reading_if_ready();
        assert_eq!(pane.reading_position(), None);
        assert!(rx.try_recv().is_err());

        // The program switched to an interactive alternate screen while hidden.
        lock(&pane.live).screen.feed(b"\x1b[?1049h");
        pane.restore_reading(Some(42));
        pane.resume_reading_if_ready();
        assert_eq!(pane.reading_position(), None);
        assert!(rx.try_recv().is_err());
        lock(&pane.live).screen.feed(b"\x1b[?1049l");
        pane.restore_reading(Some(42));
        pane.resume_reading_if_ready();
        pane.resume_reading_if_ready();
        assert_eq!(rx.try_recv().unwrap().0, Request::Scrollback { id: 42, top: 42 });
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn a_paste_uses_the_programs_mode_at_the_time_of_approval() {
        let (mut pane, rx) = attaching();
        lock(&pane.live).owed = 0;
        let paste = || vec![Input::Paste("a\nb".into())];
        let PasteResult::Review(key, held) = pane.paste_batch(paste(), None) else { panic!() };
        assert!(rx.try_recv().is_err());

        // The shell finished starting while the user was reading the card.
        lock(&pane.live).screen.feed(b"\x1b[?2004h");
        assert!(matches!(pane.paste_batch(held, Some(key)), PasteResult::Sent));
        assert!(matches!(pane.paste_batch(paste(), None), PasteResult::Sent));
        for _ in 0..2 {
            let (request, origin) = rx.try_recv().unwrap();
            assert_eq!(request, Request::Write { id: 42, bytes: b"\x1b[200~a\nb\x1b[201~".to_vec() });
            assert!(matches!(origin, Some(Asker::Input(_, current)) if current == key));
        }
        lock(&pane.live).screen.feed(b"\x1b[?2004l");
        assert!(matches!(pane.paste_batch(paste(), None), PasteResult::Review(..)));
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn remote_switch_decodes_keys_and_paste_only_after_the_right_screen_arrives() {
        let (mut pane, rx) = attaching();
        let active = lock(&pane.live).subscription().unwrap();
        pane.send(b"first".to_vec());
        pane.paste("a\nb".into());
        pane.key(window::Key { kind: Some(window::KeyKind::Down), code: 0x7e, ..Default::default() });
        pane.send(b"last".to_vec());
        let mut inbox = Queue::default();
        let part = b"\x1b[?2004h\x1b[?1h";
        inbox.push(&Reply::Attached { cols: 20, rows: 5, len: part.len() as u64 }.encode());
        inbox.push(&Reply::Output { bytes: part[..6].to_vec() }.encode());
        take(&mut inbox, &pane.live, || {});
        pane.flush_input();
        assert!(rx.try_recv().is_err());
        inbox.push(&Reply::Output { bytes: part[6..].to_vec() }.encode());
        take(&mut inbox, &pane.live, || {});
        pane.flush_input();
        pane.flush_input();
        for bytes in [&b"first"[..], b"\x1b[200~a\nb\x1b[201~", b"\x1bOA", b"last"] {
            let (request, origin) = rx.try_recv().unwrap();
            assert_eq!(request, Request::Write { id: 42, bytes: bytes.to_vec() });
            assert!(matches!(origin, Some(Asker::Input(live, key)) if key == active && Arc::ptr_eq(&live, &pane.live)));
        }
        assert!(rx.try_recv().is_err());
        // A resize on the same stream must not invalidate already encoded
        // bytes, and holds nothing up: what the program asked for is known.
        inbox.push(&Reply::Attached { cols: 30, rows: 5, len: 12 }.encode());
        take(&mut inbox, &pane.live, || {});
        assert_eq!(lock(&pane.live).subscription(), Some(active));
        assert_eq!(lock(&pane.live).accepting(), Some(active));
        pane.key(window::Key { kind: Some(window::KeyKind::Down), code: 0x7e, ..Default::default() });
        assert_eq!(rx.try_recv().unwrap().0, Request::Write { id: 42, bytes: b"\x1bOA".to_vec() });
    }

    #[test]
    fn pending_remote_input_cannot_cross_a_disconnect_or_go_to_a_later_terminal() {
        for transition in 0..7 {
            let (mut pane, rx) = attaching();
            let route = lock(&pane.live).connection.clone();
            route.follow(true);
            let before = lock(&pane.live).subscription().unwrap();
            pane.paste("old clipboard".into());
            pane.send(b"\r".to_vec());
            match transition {
                0 => lock(&pane.live).connections += 1,
                1 => { route.follow(false); route.follow(true); }
                2 => lock(&pane.live).done = true,
                3 => lock(&pane.live).detached = true,
                4 => lock(&pane.live).stream = None,
                5 => lock(&pane.live).recovering = true,
                _ => pane.since -= Duration::from_secs(4),
            }
            lock(&pane.live).owed = 0;
            pane.flush_input();
            if transition < 6 {
                assert_ne!(lock(&pane.live).subscription(), Some(before));
            }
            assert!(rx.try_recv().is_err());
            assert!(pane.pending.is_empty());
        }
        let (mut pane, rx) = attaching();
        lock(&pane.live).recovering = true;
        pane.send(b"offline".to_vec());
        lock(&pane.live).recovering = false;
        lock(&pane.live).owed = 0;
        pane.send(b"live".to_vec());
        assert_eq!(rx.try_recv().unwrap().0, Request::Write { id: 42, bytes: b"live".to_vec() });
        assert!(rx.try_recv().is_err());
    }

    /// The programs of this computer go on while its Core is away. What would
    /// run line by line is asked about first, and that needs the Terminal.
    #[test]
    fn what_is_typed_or_pasted_while_this_computers_core_is_away_waits_for_the_next_one() {
        let (mut pane, sent) = attaching();
        pane.remote = false;
        let paste = || vec![Input::Paste("a\nb".into())];
        {
            let mut live = lock(&pane.live);
            (live.owed, live.stream) = (0, None);
            live.screen.feed(b"\x1b[?2004h");
        }
        pane.send(b"typed".to_vec());
        assert!(matches!(pane.paste_batch(paste(), None), PasteResult::Sent));
        for bytes in [&b"typed"[..], b"\x1b[200~a\nb\x1b[201~"] {
            let (request, origin) = sent.try_recv().unwrap();
            assert_eq!(request, Request::Write { id: 42, bytes: bytes.to_vec() });
            assert!(origin.is_none());
        }
        lock(&pane.live).screen.feed(b"\x1b[?2004l");
        assert!(matches!(pane.paste_batch(paste(), None), PasteResult::Gone));
        // Its program is over, and another has its number next.
        lock(&pane.live).screen.feed(b"\x1b[?2004h");
        lock(&pane.live).done = true;
        assert!(matches!(pane.paste_batch(paste(), None), PasteResult::Gone));
        assert!(sent.try_recv().is_err());
    }

    /// What is typed right before its Terminal goes out of sight is for the
    /// program there still, unless the way to it was interrupted since.
    #[test]
    fn what_was_typed_is_for_a_terminal_that_is_shown_no_more() {
        let (mut pane, sent) = attaching();
        let route = lock(&pane.live).connection.clone();
        route.follow(true);
        lock(&pane.live).owed = 0;
        pane.send(b"begun".to_vec());
        let Ok((_, Some(Asker::Input(live, typed)))) = sent.try_recv() else { panic!("nothing was sent") };
        drop(pane);
        assert!(lock(&live).subscription().is_none() && lock(&live).takes(typed));
        route.follow(false);
        route.follow(true);
        assert!(!lock(&live).takes(typed));
    }

    /// What waits for its screen goes to the Pane that shows its Terminal
    /// next, unless the way there was interrupted since.
    #[test]
    fn what_waits_for_a_screen_goes_to_the_pane_that_shows_it_next() {
        let (mut pane, _) = attaching();
        pane.send(b"be".to_vec());
        pane.send(b"gun".to_vec());
        let typed = pane.take_typed().unwrap();
        assert!(pane.take_typed().is_none());
        let (mut next, sent) = attaching();
        next.go_on_with(typed);
        lock(&next.live).owed = 0;
        next.flush_input();
        for bytes in [&b"be"[..], b"gun"] {
            assert_eq!(sent.try_recv().unwrap().0, Request::Write { id: 42, bytes: bytes.to_vec() });
        }

        let (mut pane, _) = attaching();
        let route = lock(&pane.live).connection.clone();
        route.follow(true);
        pane.send(b"old".to_vec());
        route.follow(false);
        route.follow(true);
        assert!(pane.take_typed().is_none());
    }

    #[test]
    fn paste_waits_for_the_complete_screen_and_keys_stay_behind_it() {
        let live = test_live(8, true);
        let (send, requests) = mpsc::channel();
        let mut pane = Pane::new(7, live.clone(), send, (8, 16), 1.0);
        pane.paste("first\nsecond".into());
        pane.send(b"\r".to_vec());
        assert!(requests.try_recv().is_err());
        let mut inbox = Queue::default();
        inbox.push(&Reply::Output { bytes: b"\x1b[?2004h".to_vec() }.encode());
        take(&mut inbox, &live, || {});
        pane.flush_input();
        for bytes in [&b"\x1b[200~first\nsecond\x1b[201~"[..], b"\r"] {
            assert_eq!(requests.try_recv().unwrap().0, Request::Write { id: 7, bytes: bytes.to_vec() });
        }
    }

    #[test]
    fn a_partial_frame_does_not_wake_the_window() {
        let live = test_live(0, false);
        let mut inbox = Queue::default();
        let frame = Reply::Output { bytes: b"hello world".to_vec() }.encode();
        let mut wakes = 0;

        // Less than the four-byte length header.
        inbox.push(&frame[..2]);
        assert!(!take(&mut inbox, &live, || wakes += 1));
        assert_eq!(wakes, 0);

        // Header arrived, payload still incomplete.
        inbox.push(&frame[2..frame.len() - 1]);
        assert!(!take(&mut inbox, &live, || wakes += 1));
        assert_eq!(wakes, 0);
        assert!(!lock(&live).changed);
        assert_eq!(lock(&live).version, 0);

        // Final byte completes the frame.
        inbox.push(&frame[frame.len() - 1..]);
        assert!(!take(&mut inbox, &live, || wakes += 1));
        assert_eq!(wakes, 1);
        let shared = lock(&live);
        assert_eq!(shared.screen.all_text(), "hello world");
        assert!(shared.changed);
        assert_eq!(shared.version, 1);
    }

    /// A program that takes the wheel, as Claude Code does over the whole
    /// screen, in a Terminal with a history of a shell's. While its screen
    /// comes anew, which tells last what the program asked for, the wheel is
    /// still the program's: taken for the history's it left the window there,
    /// and nothing the program drew was seen until its tab was chosen anew.
    #[test]
    fn the_wheel_is_the_programs_while_its_screen_comes_anew() {
        let live = test_live(0, false);
        let (send, asked) = mpsc::channel();
        let mut pane = Pane::new(7, live.clone(), send, (10, 20), 1.0);
        pane.room = (200, 100);
        let mut inbox = Queue::default();
        let output = |bytes: &[u8]| Reply::Output { bytes: bytes.to_vec() }.encode();
        let up = || window::Scroll { dx: 0.0, dy: 2.0, precise: false, glide: Default::default(), x: 5.0, y: 5.0, modifiers: 0 };
        let wheel = |pane: &mut Pane| {
            assert_eq!(pane.scroll_with(up(), || ()), None);
            std::iter::from_fn(|| asked.try_recv().ok()).map(|(request, _)| request).collect::<Vec<_>>()
        };
        let told = || Vec::from([(); 2].map(|()| Request::Write { id: 7, bytes: b"\x1b[<64;1;1M".to_vec() }));
        let screen = b"a shell's row\x1b[?1049h\x1b[?1000h\x1b[?1006hone";
        inbox.push(&Reply::Attached { cols: 20, rows: 5, len: screen.len() as u64 }.encode());
        inbox.push(&Reply::Numbered { first: 300 }.encode());
        inbox.push(&output(screen));
        take(&mut inbox, &live, || {});
        assert_eq!(wheel(&mut pane), told());
        // The window fell behind: the screen comes anew, a piece at a time.
        inbox.push(&Reply::Attached { cols: 20, rows: 5, len: screen.len() as u64 }.encode());
        take(&mut inbox, &live, || {});
        assert_eq!(wheel(&mut pane), told());
        inbox.push(&Reply::Numbered { first: 300 }.encode());
        inbox.push(&output(&screen[..5]));
        take(&mut inbox, &live, || {});
        let half = || {
            let live = lock(&live);
            (live.incomplete(), live.screen.rows()[0].trim().to_owned())
        };
        assert_eq!((half(), wheel(&mut pane)), ((true, "one".to_owned()), told()));
        inbox.push(&output(&screen[5..]));
        take(&mut inbox, &live, || {});
        assert_eq!((half(), wheel(&mut pane), pane.wanted), ((false, "one".to_owned()), told(), None));
    }

    /// Where a page of the history is in sight, as a find shows one behind a
    /// program that takes the wheel, that moves the page, and at its end the
    /// program's screen is back. Before there is a screen it moves nothing.
    #[test]
    fn the_wheel_moves_the_history_where_that_is_in_sight() {
        let live = test_live(5, false);
        let (send, asked) = mpsc::channel();
        let mut pane = Pane::new(7, live.clone(), send, (10, 20), 1.0);
        pane.room = (200, 100);
        let turn = |dy: f64| window::Scroll { dx: 0.0, dy, precise: false, glide: Default::default(), x: 5.0, y: 5.0, modifiers: 0 };
        pane.scroll_with(turn(2.0), || ());
        assert!(asked.try_recv().is_err());
        {
            let mut live = lock(&live);
            live.screen.feed(b"\x1b[?1049h\x1b[?1000h\x1b[?1006hone");
            (live.owed, live.first) = (0, 40);
        }
        pane.want(20);
        asked.try_recv().unwrap();
        assert!(pane.take_page(Viewport { top: 20, start: 0, bytes: b"History".to_vec() }, 40, (20, 5), 0));
        pane.scroll_with(turn(3.0), || ());
        assert_eq!(asked.try_recv().unwrap().0, Request::Scrollback { id: 7, top: 17 });
        pane.scroll_with(turn(-30.0), || ());
        assert!(asked.try_recv().is_err() && pane.back.is_none() && pane.wanted.is_none());
        pane.scroll_with(turn(-1.0), || ());
        assert_eq!(asked.try_recv().unwrap().0, Request::Write { id: 7, bytes: b"\x1b[<65;1;1M".to_vec() });
    }

    /// What there is stays in sight while another screen is on its way in its
    /// place, and the window goes on: one of the same size is not waited for,
    /// one of another size for a moment, unless the way it comes by broke.
    #[test]
    fn a_screen_on_its_way_holds_the_window_up_for_a_moment_at_most() {
        let live = test_live(5, false);
        lock(&live).stream = Some(UnixStream::pair().unwrap().0);
        let mut pane = Pane::new(7, live.clone(), mpsc::channel().0, (10, 20), 1.0);
        let mut inbox = Queue::default();
        let mut comes = |reply: Reply| {
            inbox.push(&reply.encode());
            take(&mut inbox, &live, || ());
        };
        let ready = |pane: &mut Pane| {
            let mut again = false;
            (pane.ready_with(&lock(&live), || again = true), again)
        };
        let shown = || {
            let live = lock(&live);
            (live.screen.size(), live.screen.all_text())
        };
        // Nothing yet: the reader wakes the window.
        assert_eq!(ready(&mut pane), (false, false));
        comes(Reply::Output { bytes: b"hello".to_vec() });
        assert_eq!(ready(&mut pane), (true, false));
        comes(Reply::Attached { cols: 20, rows: 5, len: 5 });
        assert_eq!(ready(&mut pane), (true, false));
        comes(Reply::Attached { cols: 30, rows: 5, len: 5 });
        assert_eq!(ready(&mut pane), (false, true));
        pane.synchronized = Some(Instant::now() - SYNC_TIMEOUT);
        assert_eq!(ready(&mut pane), (true, false));
        pane.synchronized = None;
        lock(&live).stream = None;
        assert_eq!((ready(&mut pane), shown()), ((true, false), ((20, 5), "hello".to_owned())));
        comes(Reply::Output { bytes: b"again".to_vec() });
        assert_eq!((ready(&mut pane), shown()), ((true, false), ((30, 5), "again".to_owned())));
    }

    /// The computer goes away while a screen is on its way anew, as after a
    /// resize: what was seen last stays in sight, and nothing of the half
    /// that came.
    #[test]
    fn a_screen_cut_off_on_its_way_leaves_in_sight_what_was_seen_last() {
        let live = test_live(5, false);
        lock(&live).stream = Some(UnixStream::pair().unwrap().0);
        let mut inbox = Queue::default();
        let mut comes = |replies: &[Reply]| {
            replies.iter().for_each(|reply| inbox.push(&reply.encode()));
            assert!(!take(&mut inbox, &live, || ()));
        };
        let output = |bytes: &[u8]| Reply::Output { bytes: bytes.to_vec() };
        comes(&[output(b"hello")]);
        assert!(!lock(&live).blank());
        let seen = |live: &Shared| {
            let live = lock(live);
            (live.blank(), live.screen_connection, live.screen.all_text())
        };
        comes(&[Reply::Attached { cols: 30, rows: 5, len: 5 }, output(b"ag")]);
        assert_eq!(seen(&live), (false, 1, "hello".to_owned()));
        // What the thread that reads does as the stream ends.
        lock(&live).stream = None;
        assert_eq!(seen(&live), (false, 1, "hello".to_owned()));
        // It is back, and sends the screen from its beginning.
        {
            let mut live = lock(&live);
            live.stream = Some(UnixStream::pair().unwrap().0);
            (live.connections, live.owed, live.recovering) = (2, u64::MAX, true);
        }
        comes(&[Reply::Attached { cols: 30, rows: 5, len: 5 }, output(b"ag")]);
        assert_eq!(seen(&live), (false, 1, "hello".to_owned()));
        comes(&[output(b"ain")]);
        assert_eq!((seen(&live), lock(&live).coming.is_none()), ((false, 2, "again".to_owned()), true));
    }

    #[test]
    fn output_updates_screen_owed_and_clipboard_and_control_frames_still_decode() {
        let live = test_live(5, false);
        let mut inbox = Queue::default();
        let mut wakes = 0;

        // Output with OSC 52 clipboard ("hi" -> "aGk=") and more bytes than owed.
        let bytes = b"hello\x1b]52;c;aGk=\x07!".to_vec();
        inbox.push(&Reply::Output { bytes }.encode());
        inbox.push(&Reply::Numbered { first: 42 }.encode());
        // Malformed tag-6 frame (length says 5 bytes, only 2 present) is skipped cleanly.
        let mut bad = Vec::new();
        bad.extend_from_slice(&7u32.to_le_bytes());
        bad.push(6);
        bad.extend_from_slice(&5u32.to_le_bytes());
        bad.extend_from_slice(b"ab");
        inbox.push(&bad);
        inbox.push(&Reply::Output { bytes: b"ok".to_vec() }.encode());

        assert!(!take(&mut inbox, &live, || wakes += 1));
        assert_eq!(wakes, 1);
        {
            let shared = lock(&live);
            assert_eq!(shared.screen.all_text(), "hello!ok");
            assert_eq!(shared.owed, 0);
            assert_eq!(shared.clipboard.as_deref(), Some("hi"));
            assert_eq!(shared.first, 42);
            assert!(shared.changed);
            assert_eq!(shared.version, 4);
        }

        // Attached owes another screen: what there is stays, and is no newer,
        // until that is whole. At another width, its lines are broken anew.
        inbox.push(&Reply::Attached { cols: 10, rows: 3, len: 7 }.encode());
        assert!(!take(&mut inbox, &live, || wakes += 1));
        assert_eq!(wakes, 2);
        let there = |owed: u64| {
            let shared = lock(&live);
            assert_eq!((shared.owed, shared.screen.size(), shared.screen.all_text().as_str()), (owed, (20, 5), "hello!ok"));
            assert_eq!((shared.first, shared.reflowed, shared.screens, shared.version), (42, 0, 0, 4));
        };
        there(7);
        inbox.push(&Reply::Output { bytes: b"abc".to_vec() }.encode());
        assert!(!take(&mut inbox, &live, || wakes += 1));
        there(4);

        // More than it owes is what came after it, without underflowing.
        inbox.push(&Reply::Output { bytes: b"defghi".to_vec() }.encode());
        assert!(!take(&mut inbox, &live, || wakes += 1));
        {
            let shared = lock(&live);
            assert_eq!((shared.owed, shared.screen.size(), shared.screen.all_text().as_str()), (0, (10, 3), "abcdefghi"));
            assert_eq!((shared.first, shared.reflowed, shared.screens, shared.version), (0, 1, 1, 5));
        }

        // Done and Failed mark the pane done.
        inbox.push(&Reply::Done.encode());
        assert!(take(&mut inbox, &live, || wakes += 1));
        assert!(lock(&live).done);

        let live2 = test_live(0, false);
        inbox.push(&Reply::Failed { reason: "gone".into() }.encode());
        assert!(take(&mut inbox, &live2, || wakes += 1));
        assert!(lock(&live2).done);
    }

    #[test]
    fn an_oversized_frame_ends_the_pane_and_wakes_the_window() {
        let live = test_live(0, false);
        let mut inbox = Queue::default();
        let mut wakes = 0;
        let too_big = (wire::MAX_FRAME as u32) + 1;
        inbox.push(&too_big.to_le_bytes());

        assert!(take(&mut inbox, &live, || wakes += 1));
        assert_eq!(wakes, 1);
        assert!(lock(&live).done);
    }

    #[test]
    fn more_output_before_the_frame_draws_does_not_wake_again_and_clearing_changed_wakes_again() {
        let live = test_live(0, false);
        let mut inbox = Queue::default();
        let mut wakes = 0;

        // First output after a quiet spell wakes the window.
        inbox.push(&Reply::Output { bytes: b"first".to_vec() }.encode());
        assert!(!take(&mut inbox, &live, || wakes += 1));
        assert_eq!(wakes, 1);

        // More output arriving before the frame draws does not wake again.
        inbox.push(&Reply::Output { bytes: b" second".to_vec() }.encode());
        assert!(!take(&mut inbox, &live, || wakes += 1));
        assert_eq!(wakes, 1);
        assert_eq!(lock(&live).screen.all_text(), "first second");

        // Once the frame draws and clears changed, the next byte wakes at once.
        lock(&live).changed = false;
        inbox.push(&Reply::Output { bytes: b"!".to_vec() }.encode());
        assert!(!take(&mut inbox, &live, || wakes += 1));
        assert_eq!(wakes, 2);
        assert_eq!(lock(&live).screen.all_text(), "first second!");
    }

    #[test]
    fn a_program_typed_to_was_ended_by_the_user_only_once_the_core_tells_its_output_ended() {
        let typed_to = |live: &Shared| {
            let mut pane = Pane::new(7, live.clone(), mpsc::channel().0, (10, 20), 2.0);
            pane.send(b"\x03".to_vec());
            pane
        };
        // A frame not understood, or a refusal, ends what the Pane hears,
        // not its program, which may run on.
        let refused = Reply::Failed { reason: "no".to_owned() }.encode();
        for frame in [&[0xff; 4][..], &refused] {
            let live = test_live(0, false);
            let mut pane = typed_to(&live);
            let mut inbox = Queue::default();
            inbox.push(frame);
            assert!(take(&mut inbox, &live, || {}));
            assert!(!pane.ended_by_user());
        }
        // Its output ended, typed to a moment before: the user ended it,
        // which is told once.
        let live = test_live(0, false);
        let mut pane = typed_to(&live);
        let mut alone = Pane::new(8, live.clone(), mpsc::channel().0, (10, 20), 2.0);
        let mut inbox = Queue::default();
        inbox.push(&Reply::Done.encode());
        assert!(take(&mut inbox, &live, || {}));
        assert!(pane.ended_by_user());
        assert!(!pane.ended_by_user());
        // Not typed to, it ended on its own.
        assert!(!alone.ended_by_user());
    }

    #[test]
    fn owed_output_wakes_only_once_whole_and_attached_or_done_always_wake() {
        // While bytes of an attached screen are still owed, chunks do not wake
        // until owed reaches zero.
        let live = test_live(10, true);
        let mut inbox = Queue::default();
        let mut wakes = 0;

        inbox.push(&Reply::Output { bytes: b"1234".to_vec() }.encode());
        assert!(!take(&mut inbox, &live, || wakes += 1));
        assert_eq!(wakes, 0);

        inbox.push(&Reply::Output { bytes: b"567890".to_vec() }.encode());
        assert!(!take(&mut inbox, &live, || wakes += 1));
        assert_eq!(wakes, 1);

        // Even with changed false and bytes still owed, a partial owed chunk does not wake.
        {
            let mut shared = lock(&live);
            shared.changed = false;
            shared.owed = 6;
        }
        inbox.push(&Reply::Output { bytes: b"ab".to_vec() }.encode());
        assert!(!take(&mut inbox, &live, || wakes += 1));
        assert_eq!(wakes, 1);
        inbox.push(&Reply::Output { bytes: b"cdef".to_vec() }.encode());
        assert!(!take(&mut inbox, &live, || wakes += 1));
        assert_eq!(wakes, 2);

        // Attached wakes even when the screen was already ready and the new screen owes bytes.
        inbox.push(&Reply::Attached { cols: 10, rows: 3, len: 5 }.encode());
        assert!(!take(&mut inbox, &live, || wakes += 1));
        assert_eq!(wakes, 3);

        // Owed chunks after Attached wait until owed is 0.
        inbox.push(&Reply::Output { bytes: b"hi".to_vec() }.encode());
        assert!(!take(&mut inbox, &live, || wakes += 1));
        assert_eq!(wakes, 3);
        inbox.push(&Reply::Output { bytes: b"!!!".to_vec() }.encode());
        assert!(!take(&mut inbox, &live, || wakes += 1));
        assert_eq!(wakes, 4);

        // Done wakes even when the screen was already ready.
        inbox.push(&Reply::Done.encode());
        assert!(take(&mut inbox, &live, || wakes += 1));
        assert_eq!(wakes, 5);

        // An oversized frame while bytes are owed still sets done and wakes.
        let live2 = test_live(10, true);
        let mut wakes2 = 0;
        inbox.push(&((wire::MAX_FRAME as u32) + 1).to_le_bytes());
        assert!(take(&mut inbox, &live2, || wakes2 += 1));
        assert_eq!(wakes2, 1);
    }

    #[test]
    fn a_drag_during_page_delivery_must_not_select_unrelated_rows() {
        let (mut pane, live) = in_use();
        let page = |top| Viewport { top, start: 0, bytes: b"History".to_vec() };
        lock(&live).first = 267;
        pane.want(9);
        // A press on the screen, before the page comes that is drawn in its
        // place: the drag goes on in the page.
        press(&mut pane, (0, 0), 1);
        assert!(pane.take_page(page(9), 267, (20, 5), 0));
        drag(&mut pane, (0, 6));
        assert_eq!(pane.selection.unwrap().ends(), Some(((9, 6), (267, 0))));
        press(&mut pane, (0, 0), 1);
        drag(&mut pane, (0, 6));
        assert_eq!(pane.selected().as_deref(), Some("History"));
        // Refreshing the same visible page should not erase the selection.
        assert!(pane.take_page(page(9), 267, (20, 5), 0));
        assert_eq!(pane.selected().as_deref(), Some("History"));
        // In another page it is on its own row still, and in none of a page
        // that has not that row.
        assert!(pane.take_page(page(8), 267, (20, 5), 0));
        assert_eq!(pane.selected().as_deref(), Some(""));
        assert_eq!(pane.selection.unwrap().span((Rows::Main(0), 8), (20, 5)), Some(((1, 0), (1, 6))));
        assert!(pane.take_page(page(10), 267, (20, 5), 0));
        assert!(pane.selected().is_none());
    }

    /// The mouse on a cell of the rows shown, by its row and column.
    fn point(pane: &mut Pane, kind: MouseKind, (row, col): (usize, usize), clicks: usize) {
        let (x, y) = {
            let live = lock(&pane.live);
            let grid = pane.grid(pane.shown(&live));
            (f64::from(grid.x(col)) + 1., f64::from(grid.y(row)) + 1.)
        };
        pane.select_with(window::Mouse { kind, button: 0, x, y, clicks, modifiers: 0 }, || {});
    }

    fn press(pane: &mut Pane, at: (usize, usize), clicks: usize) {
        point(pane, MouseKind::Down, at, clicks);
    }

    fn drag(pane: &mut Pane, at: (usize, usize)) {
        point(pane, MouseKind::Dragged, at, 1);
    }

    /// A Pane in use, its Terminal 20 columns wide and five rows high.
    fn in_use() -> (Pane, Shared) {
        let live = test_live(0, false);
        let mut pane = Pane::new(7, live.clone(), mpsc::channel().0, (10, 20), 2.0);
        pane.room = (200, 100);
        (pane, live)
    }

    fn whole(a: (u64, u32), b: (u64, u32)) -> Option<Request> {
        Some(Request::CopyText { id: 7, a, b, shape: vt::Shape::Cells })
    }

    #[test]
    fn a_selection_stays_on_its_text_as_output_goes_on_and_the_core_tells_what_has_left_the_screen() {
        let (mut pane, live) = in_use();
        lock(&live).first = 100;
        lock(&live).screen.feed(b"one\r\ntwo and more\r\nthree\r\nfour\r\nfive");
        press(&mut pane, (1, 4), 2);
        drag(&mut pane, (2, 1));
        assert_eq!((pane.selected().as_deref(), pane.selects_beyond()), (Some("and more\nthree"), None));
        // Its first row has left the screen: what is in sight is lit, and all
        // of it is copied.
        lock(&live).screen.feed(b"\r\nsix\r\nseven");
        assert_eq!((pane.selected().as_deref(), pane.selects_beyond()), (Some("three"), whole((101, 4), (102, 4))));
        lock(&live).screen.feed(b"\r\neight\r\nnine");
        assert_eq!((pane.selected(), pane.selects_beyond()), (None, whole((101, 4), (102, 4))));
        assert!(pane.selects());
        // Sent anew, as when it fell behind, on a screen that counts its
        // rows from the start.
        let mut inbox = Queue::default();
        inbox.push(&Reply::Attached { cols: 20, rows: 5, len: 0 }.encode());
        inbox.push(&Reply::Numbered { first: 102 }.encode());
        inbox.push(&Reply::Output { bytes: b"three\r\nfour".to_vec() }.encode());
        take(&mut inbox, &live, || {});
        assert_eq!(pane.selected().as_deref(), Some("three"));
        // Of another height, the rows are the same; broken anew at another
        // width, none is.
        inbox.push(&Reply::Attached { cols: 20, rows: 3, len: 0 }.encode());
        inbox.push(&Reply::Numbered { first: 101 }.encode());
        inbox.push(&Reply::Output { bytes: b"two and more\r\nthree".to_vec() }.encode());
        take(&mut inbox, &live, || {});
        assert_eq!((pane.selected().as_deref(), pane.selects_beyond()), (Some("and more\nthree"), None));
        inbox.push(&Reply::Attached { cols: 12, rows: 3, len: 0 }.encode());
        inbox.push(&Reply::Numbered { first: 101 }.encode());
        inbox.push(&Reply::Output { bytes: b"two and more\r\nthree".to_vec() }.encode());
        take(&mut inbox, &live, || {});
        assert!(!pane.selects());
        drag(&mut pane, (0, 0));
        assert!(pane.selection.is_none());
    }

    #[test]
    fn a_selection_stays_on_its_text_as_the_history_scrolls_and_can_be_made_longer_there() {
        let (mut pane, live) = in_use();
        lock(&live).first = 10;
        lock(&live).screen.feed(b"row 10\r\nrow 11\r\nrow 12\r\nrow 13\r\nrow 14");
        let page = |top: u64| Viewport { top, start: 0, bytes: (top..top + 5).map(|row| format!("row {row}")).collect::<Vec<_>>().join("\r\n").into_bytes() };
        press(&mut pane, (0, 4), 2);
        drag(&mut pane, (1, 5));
        assert_eq!(pane.selected().as_deref(), Some("10\nrow 11"));
        // Three rows back, and on until it is out of sight.
        pane.want(7);
        assert!(pane.take_page(page(7), 10, (20, 5), 0));
        assert_eq!((pane.selected().as_deref(), pane.selects_beyond()), (Some("10\nrow 11"), None));
        pane.want(2);
        assert!(pane.take_page(page(2), 10, (20, 5), 0));
        assert_eq!((pane.selected(), pane.selects_beyond()), (None, whole((10, 4), (11, 5))));
        // A press with Shift there takes its end along: more than a screen.
        let at = |row: f64| window::Mouse { kind: MouseKind::Down, button: 0, x: 41., y: row * 20. + 1., clicks: 1, modifiers: modifiers::SHIFT };
        pane.select_with(at(1.), || {});
        assert_eq!(pane.selects_beyond(), whole((3, 4), (10, 5)));
        pane.leave_history_with(|| {});
        assert_eq!((pane.selected().as_deref(), pane.selects_beyond()), (Some("row 10"), whole((3, 4), (10, 5))));
    }

    #[test]
    fn a_selection_held_past_the_edge_takes_the_history_along_the_faster_the_further_out() {
        let (mut pane, live) = in_use();
        lock(&live).first = 100;
        lock(&live).screen.feed(b"one\r\ntwo\r\nthree\r\nfour\r\nfive");
        let at = |y: f64, kind| window::Mouse { kind, button: 0, x: 25., y, clicks: 1, modifiers: 0 };
        press(&mut pane, (3, 2), 1);
        pane.hold_past_edge(at(50., MouseKind::Dragged));
        assert!(pane.pulled.is_none(), "within the Pane nothing goes on");
        // A row past the top, then ten, then past the bottom: what a frame
        // takes of a row is not lost.
        pane.hold_past_edge(at(-19., MouseKind::Dragged));
        let began = pane.pulled.unwrap().at;
        let after = |pane: &mut Pane, ms| pane.pulled_rows(began + Duration::from_millis(ms));
        assert_eq!([20, 40, 60, 80, 120].map(|ms| after(&mut pane, ms)), [0, -1, 0, -1, -1]);
        pane.hold_past_edge(at(-199., MouseKind::Dragged));
        assert_eq!(after(&mut pane, 220), -15);
        // A frame that came late makes no leap.
        assert_eq!(after(&mut pane, 9220), -15);
        pane.hold_past_edge(at(118., MouseKind::Dragged));
        assert!(after(&mut pane, 9320) > 0);
        // Let go, back within the Pane, or where there is no history: no more.
        pane.hold_past_edge(at(118., MouseKind::Up));
        assert!(pane.pulled.is_none() && after(&mut pane, 9420) == 0);
        lock(&live).screen.feed(b"\x1b[?1049h");
        pane.hold_past_edge(at(-19., MouseKind::Dragged));
        assert!(pane.pulled.is_none());
    }

    #[test]
    fn a_selection_is_not_shown_on_the_other_screen() {
        let (mut pane, live) = in_use();
        lock(&live).screen.feed(b"a shell's line");
        press(&mut pane, (0, 2), 2);
        assert_eq!(pane.selected().as_deref(), Some("shell"));
        lock(&live).screen.feed(b"\x1b[?1049h\x1b[Hof an editor");
        assert!(!pane.selects());
        // One made there moves up with its text, and what has left that
        // screen no one can tell.
        press(&mut pane, (0, 3), 3);
        drag(&mut pane, (1, 0));
        lock(&live).screen.feed(b"\r\ntwo\x1b[5;1H\r\n");
        assert_eq!((pane.selected().as_deref(), pane.selects_beyond()), (Some("two"), None));
        lock(&live).screen.feed(b"\x1b[?1049l");
        assert!(!pane.selects());
    }

    /// Text selected and then cleared is let go a moment later, that no
    /// ground stays over blank rows; what is drawn anew in its place is not,
    /// nor what the Core still keeps, nor a selection still being drawn.
    #[test]
    fn a_selection_is_let_go_once_its_text_was_cleared() {
        let up = |pane: &mut Pane| point(pane, MouseKind::Up, (0, 0), 1);
        let began = Instant::now();
        let (later, after) = (began + LET_GO / 2, began + LET_GO);
        let draw = |pane: &mut Pane, live: &Shared, text: &str, now| {
            let mut inbox = Queue::default();
            inbox.push(&Reply::Output { bytes: text.as_bytes().to_vec() }.encode());
            take(&mut inbox, live, || {});
            pane.watch_selection(&lock(live), now).is_some()
        };
        let rows = "\x1b[Hone\r\ntwo\r\nthree";
        let clear = "\x1b[H\x1b[2J\x1b[3J";
        let selected = |rows: &str| {
            let (mut pane, live) = in_use();
            lock(&live).first = 100;
            draw(&mut pane, &live, rows, began);
            press(&mut pane, (1, 0), 3);
            (pane, live)
        };

        let (mut pane, live) = selected(rows);
        assert!(!draw(&mut pane, &live, clear, began) && !pane.let_go(after), "it is still drawn");
        up(&mut pane);
        assert!(draw(&mut pane, &live, "\x1b[H$ ", began) && !draw(&mut pane, &live, "l", later), "noted once");
        assert!(!pane.let_go(later) && pane.selection.is_some());
        assert!(pane.let_go(after) && pane.selection.is_none());

        // Drawn anew at once, it stays.
        let (mut pane, live) = selected(rows);
        up(&mut pane);
        assert!(draw(&mut pane, &live, "\x1b[2J", began) && !draw(&mut pane, &live, rows, later));
        assert!(!pane.let_go(after) && pane.selected().as_deref() == Some("two"));

        // Its first row has gone to the history, which the Core keeps: only
        // clearing that too lets it go.
        let (mut pane, live) = selected(rows);
        drag(&mut pane, (2, 0));
        up(&mut pane);
        assert!(!draw(&mut pane, &live, "\x1b[5;1H\r\n\r\n\x1b[2J", began));
        assert_eq!(pane.selects_beyond(), whole((101, 0), (102, 19)));
        assert!(draw(&mut pane, &live, "\x1b[3J", began) && pane.let_go(after));

        // What a program wrote on the alternate screen goes with it; the
        // main screen's comes back.
        let (mut pane, live) = selected(rows);
        up(&mut pane);
        assert!(!draw(&mut pane, &live, "\x1b[?1049h\x1b[Hof an editor", began));
        assert!(!draw(&mut pane, &live, "\x1b[?1049l", began) && pane.selected().as_deref() == Some("two"));
        draw(&mut pane, &live, "\x1b[?1049h\x1b[Hof an editor", began);
        press(&mut pane, (0, 3), 2);
        up(&mut pane);
        assert_eq!(pane.selected().as_deref(), Some("an"));
        assert!(draw(&mut pane, &live, "\x1b[?1049l", began) && pane.let_go(after));
    }

    #[test]
    fn a_wide_character_is_selected_whole_whichever_half_the_pointer_is_on() {
        let (mut pane, live) = in_use();
        // In columns 0, 1 and 2, 3 and 4, 5 and 6, and 7.
        lock(&live).screen.feed("a梨😀梨b".as_bytes());
        press(&mut pane, (0, 2), 1);
        assert!(!pane.selects());
        drag(&mut pane, (0, 1));
        assert!(!pane.selects(), "both halves of one");
        drag(&mut pane, (0, 3));
        assert_eq!(pane.selected().as_deref(), Some("梨😀"));
        assert_eq!(pane.selection.unwrap().ends(), Some(((0, 1), (0, 4))));
        press(&mut pane, (0, 5), 1);
        drag(&mut pane, (0, 4));
        assert_eq!((pane.selected().as_deref(), pane.selection.unwrap().ends()), (Some("😀梨"), Some(((0, 3), (0, 6)))));
    }

    #[test]
    fn a_page_asked_for_before_the_wheel_turned_on_is_shown_until_the_last_comes() {
        let live = test_live(0, false);
        let (tx, _rx) = mpsc::channel();
        let mut pane = Pane::new(7, live.clone(), tx, (10, 20), 2.0);
        let page = |top| Viewport { top, start: 2, bytes: Vec::new() };
        let shown = |pane: &Pane| (pane.back.as_ref().map(|back| back.top), pane.wanted);
        // With no page wanted, one that comes late is not shown.
        assert!(!pane.take_page(page(8), 10, (20, 5), 0));
        assert_eq!(shown(&pane), (None, None));
        // The wheel went to row 8 and on to row 7 before the Core
        // answered: each page is shown as it comes, the last one last.
        pane.want(8);
        pane.want(7);
        assert!(pane.take_page(page(8), 10, (20, 5), 0));
        assert_eq!(shown(&pane), (Some(8), Some(7)));
        assert!(pane.take_page(page(7), 10, (20, 5), 0));
        assert_eq!(shown(&pane), (Some(7), Some(7)));
        // Rows the history no longer keeps: it got its oldest, which is
        // what is wanted from then on.
        pane.want(0);
        assert!(pane.take_page(page(2), 10, (20, 5), 0));
        assert_eq!(shown(&pane), (Some(2), Some(2)));
        // The screen's own rows are no page of history.
        assert!(!pane.take_page(page(10), 10, (20, 5), 0));
        assert_eq!(shown(&pane), (Some(2), Some(2)));
        assert_eq!(pane.oldest, Some((2, 0)));
    }

    #[test]
    fn output_refreshes_the_page_asked_for_even_before_it_arrives() {
        let live = test_live(0, true);
        let (tx, rx) = mpsc::channel();
        let mut pane = Pane::new(7, live.clone(), tx, (10, 20), 2.0);
        lock(&live).first = 10;
        // The wheel moved from row 8 to 9. Output changed the live
        // screen before the Core sent the page starting at row 9.
        pane.back = Some(Back { top: 8, start: 0, screen: screen(20, 5) });
        pane.want(9);
        let _ = rx.try_recv().unwrap();
        lock(&live).version += 1;
        pane.drawn(&lock(&live));
        assert_eq!(rx.try_recv().unwrap().0, Request::Scrollback { id: 7, top: 9 });
        assert_eq!(pane.wanted, Some(9));
    }

    #[test]
    fn drawing_while_scrolled_back_refreshes_live_rows_that_changed_before_the_frame() {
        let live = test_live(0, false);
        let (tx, rx) = mpsc::channel();
        let mut pane = Pane::new(7, live.clone(), tx, (10, 20), 2.0);
        // Screen has 5 rows, top is row 10; scrolled back 2 rows to row 8 so
        // rows 10..13 of the live screen show below row 9 of history.
        {
            let mut shared = lock(&live);
            shared.first = 10;
            shared.version = 3;
        }
        pane.back = Some(Back { top: 8, start: 0, screen: screen(20, 5) });
        pane.seen = 2;

        // Live screen changed since history was requested: drawing asks again.
        {
            let shared = lock(&live);
            pane.drawn(&shared);
        }
        assert_eq!(pane.seen, 3);
        let (req, _) = rx.try_recv().expect("expected Scrollback refresh");
        assert_eq!(req, Request::Scrollback { id: 7, top: 8 });

        // Drawing again with no further change asks for nothing.
        {
            let shared = lock(&live);
            pane.drawn(&shared);
        }
        assert!(rx.try_recv().is_err());

        // Scrolled far enough back that no live rows show: drawing asks for nothing.
        pane.back = Some(Back { top: 5, start: 0, screen: screen(20, 5) });
        lock(&live).version = 4;
        {
            let shared = lock(&live);
            pane.drawn(&shared);
        }
        assert!(rx.try_recv().is_err());
    }

    /// Types `text` in the find bar, in place of what it says.
    fn look_for(pane: &mut Pane, text: &str) {
        pane.finding.as_mut().unwrap().text = TextField::new(text.into(), false);
        pane.find_changed();
    }

    #[test]
    fn finding_tracks_match_count_wraps_around_and_handles_older_core_replies() {
        let live = test_live(0, false);
        let (tx, rx) = mpsc::channel();
        let mut pane = Pane::new(7, live.clone(), tx, (10, 20), 2.0);
        pane.finding = Some(Finding::default());

        // Typing asks the Core for a counted find from the end.
        look_for(&mut pane, "apple");
        let (req, asker) = rx.try_recv().expect("expected Find request");
        assert_eq!(req, Request::Find { id: 7, text: "apple".into(), row: u64::MAX, col: 0, backwards: true, count: true });
        let asked = match asker {
            Some(Asker::Found(_, asked)) => asked,
            _ => panic!("expected Asker::Found"),
        };

        // Counted match reply stores place and 1-based count.
        let p1 = ((4, 0), (4, 4));
        let p2 = ((2, 3), (2, 7));
        let reply = Reply::Found { place: Some(p1), count: Some((1, 2)) }.encode();
        found(&live, asked, &reply[4..]);
        let got = lock(&live).found.take();
        assert!(pane.apply_found(got, 0, || {}));
        let f = pane.finding().unwrap();
        assert_eq!(f.place, Some(p1));
        assert_eq!(f.count, Some(Count { index: 1, total: 2 }));
        assert!(!f.missing);

        // Stale reply with an older request number is ignored.
        let stale = Reply::Found { place: None, count: Some((0, 0)) }.encode();
        found(&live, asked - 1, &stale[4..]);
        let got = lock(&live).found.take();
        assert!(!pane.apply_found(got, 0, || {}));
        assert_eq!(pane.finding().unwrap().count, Some(Count { index: 1, total: 2 }));

        // Find Next steps backwards; a None reply with total > 0 wraps around.
        pane.find_further(true);
        let (req, asker) = rx.try_recv().expect("expected Find Next");
        assert_eq!(req, Request::Find { id: 7, text: "apple".into(), row: 4, col: 0, backwards: true, count: true });
        let asked = match asker {
            Some(Asker::Found(_, asked)) => asked,
            _ => panic!("expected Asker::Found"),
        };
        let reply = Reply::Found { place: None, count: Some((0, 2)) }.encode();
        found(&live, asked, &reply[4..]);
        let got = lock(&live).found.take();
        assert!(pane.apply_found(got, 0, || {}));
        let (wrap_req, wrap_asker) = rx.try_recv().expect("expected wrap-around Find");
        assert_eq!(wrap_req, Request::Find { id: 7, text: "apple".into(), row: u64::MAX, col: 0, backwards: true, count: true });
        let wrap_asked = match wrap_asker {
            Some(Asker::Found(_, asked)) => asked,
            _ => panic!("expected Asker::Found"),
        };
        let reply = Reply::Found { place: Some(p2), count: Some((2, 2)) }.encode();
        found(&live, wrap_asked, &reply[4..]);
        let got = lock(&live).found.take();
        assert!(pane.apply_found(got, 0, || {}));
        assert_eq!(pane.finding().unwrap().count, Some(Count { index: 2, total: 2 }));

        // Zero matches reported by the Core marks missing without wrapping around.
        look_for(&mut pane, "apples");
        let (_, asker) = rx.try_recv().expect("expected Find for apples");
        let asked = match asker {
            Some(Asker::Found(_, asked)) => asked,
            _ => panic!("expected Asker::Found"),
        };
        let reply = Reply::Found { place: None, count: Some((0, 0)) }.encode();
        found(&live, asked, &reply[4..]);
        let got = lock(&live).found.take();
        assert!(pane.apply_found(got, 0, || {}));
        assert!(rx.try_recv().is_err(), "zero total should not trigger a wrap-around Find");
        let f = pane.finding().unwrap();
        assert_eq!(f.place, None);
        assert_eq!(f.count, None);
        assert!(f.missing);

        // Older Core (count: None) still highlights matches without a count.
        look_for(&mut pane, "apple");
        let (_, asker) = rx.try_recv().expect("expected Find");
        let asked = match asker {
            Some(Asker::Found(_, asked)) => asked,
            _ => panic!("expected Asker::Found"),
        };
        let reply = Reply::Found { place: Some(p1), count: None }.encode();
        found(&live, asked, &reply[4..]);
        let got = lock(&live).found.take();
        assert!(pane.apply_found(got, 0, || {}));
        let f = pane.finding().unwrap();
        assert_eq!(f.place, Some(p1));
        assert_eq!(f.count, None);
        assert!(!f.missing);

        // Blank text clears place, count and missing.
        look_for(&mut pane, "   ");
        let f = pane.finding().unwrap();
        assert_eq!(f.place, None);
        assert_eq!(f.count, None);
        assert!(!f.missing);
    }

    #[test]
    fn a_find_is_still_answered_when_the_screen_comes_anew_at_its_size_and_asked_again_at_another_size() {
        let live = test_live(0, false);
        let (tx, rx) = mpsc::channel();
        let mut pane = Pane::new(7, live.clone(), tx, (10, 20), 2.0);
        pane.finding = Some(Finding::default());
        look_for(&mut pane, "apple");
        let asked = match rx.try_recv().expect("expected a Find").1 {
            Some(Asker::Found(_, asked)) => asked,
            _ => panic!("expected Asker::Found"),
        };

        // Fallen behind a Terminal's output, the window is sent its screen
        // anew at its size while the Core counts: the count is still taken.
        let mut inbox = Queue::default();
        inbox.push(&Reply::Attached { cols: 20, rows: 5, len: 0 }.encode());
        take(&mut inbox, &live, || {});
        let place = ((4, 0), (4, 4));
        found(&live, asked, &Reply::Found { place: Some(place), count: Some((1, 2)) }.encode()[4..]);
        let (got, reflowed) = {
            let mut shared = lock(&live);
            (shared.found.take(), shared.reflowed)
        };
        assert!(pane.apply_found(got, reflowed, || {}));
        assert!(rx.try_recv().is_err(), "a find asked again");
        assert_eq!(pane.finding().unwrap().place, Some(place));
        assert_eq!(pane.finding().unwrap().count, Some(Count { index: 1, total: 2 }));

        // Sent at another size, its rows may be numbered anew: what was
        // found is forgotten, and a find on its way asked again from the end.
        pane.find_further(true);
        rx.try_recv().expect("expected Find Next");
        inbox.push(&Reply::Attached { cols: 10, rows: 5, len: 0 }.encode());
        take(&mut inbox, &live, || {});
        let reflowed = lock(&live).reflowed;
        assert!(pane.apply_found(None, reflowed, || {}));
        let (again, _) = rx.try_recv().expect("expected the Find asked again");
        assert_eq!(again, Request::Find { id: 7, text: "apple".into(), row: u64::MAX, col: 0, backwards: true, count: true });
        assert_eq!(pane.finding().unwrap().place, None);
        assert_eq!(pane.finding().unwrap().count, None);
    }

    /// A Pane whose find is open on a screen 20 columns wide and has found
    /// "apple" in row 4 as the first of two; what it asks comes out of the
    /// receiver, and its last answer was told just now.
    fn found_apple() -> (Pane, Shared, mpsc::Receiver<Ask>) {
        let live = test_live(0, false);
        let (tx, rx) = mpsc::channel();
        let mut pane = Pane::new(7, live.clone(), tx, (10, 20), 2.0);
        pane.finding = Some(Finding::default());
        look_for(&mut pane, "apple");
        assert!(answer(&mut pane, &live, &rx, Some(4), Some((1, 2))).1);
        (pane, live, rx)
    }

    /// The Core answers the find asked last with a match at the start of
    /// `row`: what was asked, whether the card changed, and whether the Pane
    /// moved to it.
    fn answer(pane: &mut Pane, live: &Shared, rx: &mpsc::Receiver<Ask>, row: Option<u64>, count: Option<(u32, u32)>) -> (Request, bool, bool) {
        let (request, asker) = rx.try_recv().expect("a Find asked");
        let Some(Asker::Found(_, asked)) = asker else { panic!("not a Find: {request:?}") };
        found(live, asked, &Reply::Found { place: row.map(|row| ((row, 0), (row, 4))), count }.encode()[4..]);
        let (got, reflowed) = {
            let mut shared = lock(live);
            (shared.found.take(), shared.reflowed)
        };
        let mut moved = false;
        let changed = pane.apply_found(got, reflowed, || moved = true);
        (request, changed, moved)
    }

    fn asks(row: u64, col: u32, backwards: bool) -> Request {
        Request::Find { id: 7, text: "apple".into(), row, col, backwards, count: true }
    }

    #[test]
    fn what_is_printed_while_a_find_is_open_is_counted_and_nothing_is_scrolled_to() {
        let (mut pane, live, rx) = found_apple();
        let now = Instant::now();
        let print = || lock(&live).version += 1;
        // Nothing printed: nothing to count, however long it stands.
        assert_eq!(pane.recount(0, now + Duration::from_secs(60)), None);
        // Printed at once after an answer: the window is to be woken for it
        // once, however much is printed until then.
        print();
        let rest = pane.recount(1, now).expect("a wake to count again");
        assert!(rest <= RECOUNT + Duration::from_millis(2), "{rest:?}");
        print();
        assert_eq!(pane.recount(2, now), None);
        assert!(rx.try_recv().is_err(), "a find asked too soon");
        // By then it is asked from the match shown, which is found again: the
        // count is the one thing that is new, and the Pane stays.
        let later = now + Duration::from_secs(1);
        assert_eq!(pane.recount(2, later), None);
        assert_eq!(pane.recount(2, later), None);
        lock(&live).first = 100;
        assert_eq!(answer(&mut pane, &live, &rx, Some(4), Some((2, 3))), (asks(4, 1, true), true, false));
        assert_eq!(pane.finding().unwrap().count, Some(Count { index: 2, total: 3 }));
        assert!(rx.try_recv().is_err(), "a page of history asked for");
        // The same again is no change to draw.
        print();
        pane.recount(3, later + Duration::from_secs(1));
        assert_eq!(answer(&mut pane, &live, &rx, Some(4), Some((2, 3))), (asks(4, 1, true), false, false));
        // Where the match and all before it are gone, the nearest after it.
        print();
        pane.recount(4, later + Duration::from_secs(2));
        answer(&mut pane, &live, &rx, None, Some((0, 1)));
        assert_eq!(answer(&mut pane, &live, &rx, Some(9), Some((1, 1))), (asks(4, 1, false), true, false));
        assert_eq!(pane.finding().unwrap().place, Some(((9, 0), (9, 4))));
        // And where there is none any more it says so, and finds it again
        // once it is printed.
        print();
        pane.recount(5, later + Duration::from_secs(3));
        assert_eq!(answer(&mut pane, &live, &rx, None, Some((0, 0))), (asks(9, 1, true), true, false));
        assert!(pane.finding().unwrap().missing);
        print();
        pane.recount(6, later + Duration::from_secs(4));
        assert_eq!(answer(&mut pane, &live, &rx, Some(12), Some((1, 1))), (asks(u64::MAX, 0, true), true, false));
        assert_eq!((pane.finding().unwrap().count, pane.finding().unwrap().missing), (Some(Count { index: 1, total: 1 }), false));
        // A person's own find goes on its way, and is scrolled to.
        pane.find_further(true);
        assert_eq!(pane.recount(7, later + Duration::from_secs(9)), None);
        assert_eq!(answer(&mut pane, &live, &rx, Some(3), Some((2, 2))), (asks(12, 0, true), true, false));
        assert!(matches!(rx.try_recv(), Ok((Request::Scrollback { id: 7, .. }, _))));
        // An empty field, or a chat's, asks nothing.
        look_for(&mut pane, "");
        assert_eq!(pane.recount(8, later + Duration::from_secs(12)), None);
        look_for(&mut pane, "apple");
        rx.try_iter().for_each(drop);
        pane.talk = true;
        assert_eq!(pane.recount(9, later + Duration::from_secs(15)), None);
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn a_long_count_is_made_again_only_after_many_times_as_long() {
        let (mut pane, live, _rx) = found_apple();
        let now = Instant::now();
        pane.finding.as_mut().unwrap().told = Some((now, Duration::from_millis(200)));
        lock(&live).version += 1;
        let rest = pane.recount(1, now).unwrap();
        assert!(rest >= Duration::from_millis(200) * RECOUNT_SHARE, "{rest:?}");
        assert_eq!(pane.recount(1, now + Duration::from_millis(200) * (RECOUNT_SHARE - 1)), None);
        assert!(pane.finding.as_ref().unwrap().look.is_none());
        pane.recount(1, now + rest);
        assert!(pane.finding.as_ref().unwrap().look.is_some());
    }

    #[test]
    fn a_screen_of_another_height_keeps_what_was_found_and_one_of_another_width_has_it_counted_anew() {
        let (mut pane, live, rx) = found_apple();
        let mut inbox = Queue::default();
        let mut size = |cols: u16, rows: u16| {
            inbox.push(&Reply::Attached { cols, rows, len: 0 }.encode());
            take(&mut inbox, &live, || {});
            let shared = lock(&live);
            (shared.reflowed, shared.version)
        };
        // Higher or lower, its rows keep their numbers.
        let (reflowed, _) = size(20, 9);
        assert!(!pane.apply_found(None, reflowed, || {}));
        assert_eq!(pane.finding().unwrap().count, Some(Count { index: 1, total: 2 }));
        // Its lines laid out anew have others: what was found is forgotten,
        // and looked for again at once, about where it was, with no answer
        // to wait for.
        pane.lay_out(Laid { reflowed, top: 6, size: (20, 9) }, 1, || {});
        let (reflowed, version) = size(12, 9);
        assert!(pane.apply_found(None, reflowed, || {}));
        assert_eq!((pane.finding().unwrap().place, pane.finding().unwrap().count), (None, None));
        pane.lay_out(Laid { reflowed, top: 21, size: (12, 9) }, version, || {});
        assert_eq!(pane.recount(version, Instant::now()), None);
        assert_eq!(answer(&mut pane, &live, &rx, Some(8), Some((1, 2))), (asks(8, 1, true), true, false));
        assert_eq!(pane.finding().unwrap().place, Some(((8, 0), (8, 4))));
    }

    #[test]
    fn a_page_of_the_history_is_asked_for_again_at_another_size_about_where_it_was() {
        let live = test_live(0, false);
        let (tx, rx) = mpsc::channel();
        let mut pane = Pane::new(7, live, tx, (10, 20), 2.0);
        let page = |top: u64| Viewport { top, start: 40, bytes: format!("row {top}").into_bytes() };
        pane.lay_out(Laid { reflowed: 0, top: 235, size: (20, 5) }, 1, || {});
        pane.want(90);
        assert!(pane.take_page(page(90), 235, (20, 5), 0));
        while rx.try_recv().is_ok() {}
        // Nothing but its height changed: from the same row on.
        let asked = |pane: &mut Pane, laid: Laid| {
            pane.lay_out(laid, 2, || {});
            let asked = rx.try_recv().ok().map(|(request, _)| request);
            assert!(rx.try_recv().is_err());
            asked
        };
        let want = |top: u64| Some(Request::Scrollback { id: 7, top });
        assert_eq!(asked(&mut pane, Laid { reflowed: 0, top: 236, size: (20, 5) }), None, "as it is");
        assert_eq!(asked(&mut pane, Laid { reflowed: 0, top: 231, size: (20, 10) }), want(90));
        // Its two hundred rows broken into four hundred, a quarter down.
        assert_eq!(asked(&mut pane, Laid { reflowed: 1, top: 433, size: (10, 9) }), want(140));
        // Wider and higher, with no line longer than a row: from the same
        // row on, though the screen begins higher up.
        assert_eq!(asked(&mut pane, Laid { reflowed: 2, top: 412, size: (90, 30) }), want(140));
        // What is on the screen now is shown there.
        assert_eq!(asked(&mut pane, Laid { reflowed: 3, top: 43, size: (900, 30) }), None);
        assert!(pane.wanted.is_none() && pane.back.is_none());
    }

    #[test]
    fn the_find_card_goes_to_the_foot_only_where_it_hides_what_was_found() {
        let (mut pane, live, _rx) = found_apple();
        // Forty columns of twelve rows, 200 by 120 points: the card lies
        // over rows 1 to 4 at the top and 7 to 10 at the foot, from the
        // third column on.
        lock(&live).screen = screen(40, 12);
        (pane.at, pane.room) = ((0, 0), (400, 240));
        let says = |low: bool| {
            let text = TextField::default();
            FindBar::new(Rect { x: 0, y: 0, width: 400, height: 240 }, low, &Says { name: "", text: Some(&text), status: None, acts: false }, 2.)
        };
        let mut low = |row: u64, col: u32| {
            pane.finding.as_mut().unwrap().place = Some(((row, col), (row, col + 1)));
            pane.turn_card(&lock(&live), says);
            pane.card_low()
        };
        // Over it, and beside it.
        assert!(!low(0, 14));
        assert!(!low(2, 0));
        // Under it it would hide it; and it stays at the foot until it hides
        // what was found there.
        assert!(low(2, 14));
        assert!(low(0, 14));
        assert!(low(5, 14));
        assert!(!low(8, 14));
        // What is not in the rows shown is nothing to hide.
        assert!(!low(400, 14));
    }

    #[test]
    fn a_match_behind_the_alternate_screen_is_not_shown_on_it() {
        let (mut pane, live, _rx) = found_apple();
        lock(&live).screen.feed(b"\x1b[5;1Happle\x1b[?1049h\x1b[2;3Happle");
        let mut shown = |row: u64, col: u32| {
            pane.finding.as_mut().unwrap().place = Some(((row, col), (row, col + 4)));
            pane.light(&lock(&live));
            let live = lock(&live);
            pane.view(&live, ("", 0)).found
        };
        assert_eq!(shown(4, 0), None);
        assert_eq!(shown(1, 2), Some(((1, 2), (1, 6))));
    }

    #[test]
    fn a_match_on_the_alternate_screen_is_shown_there_and_one_before_it_on_its_page() {
        let (mut pane, live, rx) = found_apple();
        lock(&live).first = 10;
        lock(&live).screen.feed(b"\x1b[?1049h\x1b[2;1Happle");
        // One in the history shows the page around it, which goes on with
        // the first rows the alternate screen hides.
        pane.find_further(true);
        assert!(answer(&mut pane, &live, &rx, Some(9), Some((2, 2))).1);
        assert_eq!(pane.wanted, Some(7));
        assert!(pane.take_page(Viewport { top: 7, start: 0, bytes: b"apple\r\n8\r\napple\r\n10\r\napple".to_vec() }, 10, (20, 5), 0));
        pane.light(&lock(&live));
        assert_eq!(pane.view(&lock(&live), ("", 0)).found, Some(((2, 0), (2, 4))));
        assert_eq!(pane.lit, [((0, 0), (0, 4)), ((2, 0), (2, 4))], "what is hidden is not among those counted");
        // The page ends with row 11, but not with that one of the program's.
        while rx.try_recv().is_ok() {}
        pane.find_further(false);
        let (_, changed, moved) = answer(&mut pane, &live, &rx, Some(11), Some((1, 2)));
        assert!(changed && moved && pane.wanted.is_none() && pane.back.is_none());
        pane.light(&lock(&live));
        assert_eq!(pane.view(&lock(&live), ("", 0)).found, Some(((1, 0), (1, 4))));
    }

    #[test]
    fn all_of_what_was_looked_for_is_lit_in_the_rows_drawn() {
        let (mut pane, live, _rx) = found_apple();
        lock(&live).screen.feed(b"apple pie\r\nan Apple\r\n\xe6\xa2\xa8 apple");
        let lit = |pane: &mut Pane| {
            pane.light(&lock(&live));
            pane.lit.clone()
        };
        assert_eq!(lit(&mut pane), [((0, 0), (0, 4)), ((1, 3), (1, 7)), ((2, 3), (2, 7))]);
        // In a page of the history those of that page.
        let mut page = screen(20, 5);
        page.feed(b"\r\nno pear, an apple");
        pane.back = Some(Back { top: 2, start: 0, screen: page });
        assert_eq!(lit(&mut pane), [((1, 12), (1, 16))]);
        pane.back = None;
        look_for(&mut pane, " ");
        assert_eq!(lit(&mut pane), []);
        pane.finding = None;
        assert_eq!(lit(&mut pane), []);
    }
}
