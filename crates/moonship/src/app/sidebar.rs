//! The Sidebar: every Terminal with its Helpers, as the Core tells it,
//! drawn down the left of the App's window; and which of them the Main
//! area beside it shows.

mod activity;
pub(super) mod documents;
mod compact;
mod navigation;
pub use navigation::Tool;
mod helpers;
mod projects;
pub use projects::Target as ProjectTarget;
mod tabs;
mod status;
pub(super) mod machines;

use std::borrow::Cow;
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use desktop::window::Waker;

use super::glyphs::{Glyphs, Style};
use super::alerts::Heard;
use super::icons::{self, Icon};
use super::renderer::{Align, Mark};
use super::theme::{Rgb, Rgba, Theme};
use super::workspaces::Making;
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

/// A button: at the Sidebar's head, beside the window's own, or at the end
/// of the header of the card keys go to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button {
    Tool(Tool),
    Terminals,
    NewTerminal,
    Commands,
    Computers,
    Unread,
    /// Opens a shell beside Terminal `id`: to its right, as ⌘D does, or
    /// below it, as ⇧⌘D does.
    Right(u32),
    Browser(u32),
    Review(u32),
    Workspaces(u32),
    Below(u32),
    /// Closes Terminal `id`, as ⌘W does: asking first if that would end a
    /// program's work. From its card, or from its row.
    Close(u32),
    RowClose(u32),
    NewHelper(u32),
    Agents(u32),
    Mode(u32),
    Send(u32),
    Stop(u32),
    Peek(u32),
    More(u32, usize),
    Fold(u32),
    Hide(u32),
    Detach(u32),
    /// Review an update and its installation options.
    Update,
}

impl Button {
    fn icon(self) -> Icon {
        match self {
            Button::Tool(tool) => tool.icon(),
            Button::Terminals => Icon::List,
            Button::NewTerminal => Icon::Plus,
            Button::Computers => Icon::Computers,
            Button::Commands => Icon::Palette,
            Button::Unread => Icon::Search,
            Button::Update => Icon::Plus,
            Button::NewHelper(_) => Icon::NewHelper,
            Button::Browser(_) => Icon::Browser,
            Button::Review(_) => Icon::Branch,
            Button::Workspaces(_) => Icon::Down,
            Button::Hide(_) => Icon::Down,
            Button::Detach(_) => Icon::Detach,
            Button::Agents(_) | Button::Mode(_) | Button::Send(_) | Button::Stop(_) | Button::Fold(_) | Button::Peek(_) | Button::More(..) => unreachable!("custom drawing"),
            Button::Right(_) => Icon::PaneRight,
            Button::Below(_) => Icon::PaneBelow,
            Button::Close(_) | Button::RowClose(_) => Icon::Close,
        }
    }

    /// What `describe` calls it: a card's, after its Terminal.
    fn name(self) -> String {
        match self {
            Button::Tool(tool) => format!("nav-{}", tool.label().to_lowercase().replace(' ', "-")),
            Button::Terminals => "terminals".into(),
            Button::NewTerminal => "new-terminal".into(),
            Button::Computers => "computers".into(),
            Button::Commands => "commands".into(),
            Button::Unread => "unread".into(),
            Button::NewHelper(id) => format!("{id}.new-helper"),
            Button::Agents(id) => format!("{id}.agents"),
            Button::Mode(id) => format!("{id}.mode"),
            Button::Send(id) => format!("{id}.send"),
            Button::Stop(id) => format!("{id}.stop"),
            Button::Peek(id) => format!("{id}.peek"),
            Button::More(id, _) => format!("{id}.more"),
            Button::Fold(id) => format!("{id}.fold"),
            Button::Hide(id) => format!("{id}.hide"),
            Button::Detach(id) => format!("{id}.detach"),
            Button::Browser(id) => format!("{id}.browser"),
            Button::Review(id) => format!("{id}.changes"),
            Button::Workspaces(id) => format!("{id}.workspaces"),
            Button::Right(id) => format!("{id}.right"),
            Button::Below(id) => format!("{id}.below"),
            Button::Close(id) => format!("{id}.close"),
            Button::RowClose(id) => format!("{id}.row-close"),
            Button::Update => "update".into(),
        }
    }
}

/// The head's buttons, from its end.
const BUTTONS: [Button; 2] = [Button::Commands, Button::Computers];

/// How many requests to look at a Terminal the Bar keeps waiting for: the
/// oldest goes first.
const ASKED: usize = 64;

/// A divider between two parts of a row or a column the Main area shows.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Divider {
    rect: Rect,
    /// The last Terminal of the part before it, and the side of that part
    /// it is on: right in a row, down in a column. The Core finds the
    /// divider by them: the innermost on that side of the Terminal, which
    /// for the part's last Terminal is this one, as any row or column
    /// inside the part holding it holds it in its last part.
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
        // Where the part before it ends, in the room the parts share.
        let end = (along - f64::from(self.origin + self.gap * self.index) - f64::from(self.gap) / 2.0).round() as i64;
        self.ending(self.reachable(end))
    }

    /// What to ask the Core to move the divider `by` pixels down or right,
    /// or up or left: none if it can go no further that way.
    pub fn by(&self, by: i32) -> Option<Request> {
        let end = self.reachable(i64::from(self.now) + i64::from(by));
        (end != i64::from(self.now)).then(|| self.ending(end))
    }

    /// Where the part before the divider can end nearest `end`: never
    /// nearer the next divider, or the edge, than a Pane's least.
    fn reachable(&self, end: i64) -> i64 {
        let (low, high) = (i64::from(self.low + self.least), i64::from(self.high - self.least));
        if low <= high { end.clamp(low, high) } else { i64::from(self.now) }
    }

    /// What to ask the Core for the part before the divider to end at
    /// `end`, in the room the parts share.
    fn ending(&self, end: i64) -> Request {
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

/// The design's sizes, in points.
mod size {
    /// The Sidebar's width, as it starts; above its rows, the room the
    /// window's buttons take; the margin its rows keep from its sides.
    pub const WIDTH: f64 = 260.0;
    pub const HEAD: f64 = MARGIN + HEADER + MAIN_TOP;
    /// The least and the most the Sidebar's edge makes it: the least keeps
    /// the head's things apart, the most is as far past the start as
    /// Herdr's most is past its own.
    pub const LEAST_WIDTH: f64 = 220.0;
    pub const MOST_WIDTH: f64 = 360.0;
    /// Where the window's own buttons end, at the left of the head, and the
    /// room they keep from the window's left after them.
    pub const LIGHTS: f64 = 78.0;
    pub const PAD: f64 = 10.0;
    /// A button at the head, a square centered on the line the window's
    /// buttons are.
    pub const BUTTON: f64 = 26.0;
    pub const BUTTON_LINE: f64 = 16.0;
    /// A row: as high as a title alone, or a title with a message under
    /// it; the room between two rows, its corners and its margin.
    pub const ROW: f64 = 36.0;
    pub const ROW_TALL: f64 = 52.0;
    pub const ROW_GAP: f64 = 2.0;
    pub const ROW_RADIUS: f64 = 8.0;
    pub const ROW_X: f64 = 6.0;
    /// The square a row's icon is drawn on, its corners, and the room after
    /// it.
    pub const TILE: f64 = 26.0;
    pub const TILE_RADIUS: f64 = 7.0;
    pub const TILE_GAP: f64 = 6.0;
    /// The Status's dot, on the square's lower right corner and this far
    /// past it, in a ring of what is under the row.
    pub const DOT: f64 = 9.0;
    pub const DOT_OUT: f64 = 2.0;
    pub const DOT_RING: f64 = 2.0;
    /// A title's baseline, and a message's under it.
    pub const TITLE_BASE: f64 = 22.5;
    pub const MESSAGE_BASE: f64 = 39.0;
    /// The least room between a title and its folder, and the least a
    /// folder is written in.
    pub const FOLDER_GAP: f64 = 8.0;
    pub const FOLDER_LEAST: f64 = 28.0;
    /// The rule after the pinned rows, with its margins above and below.
    pub const RULE: f64 = 13.0;
    /// The box a Split's rows share: how far it reaches round them, its
    /// corners, and the room above and below it.
    pub const GROUP: f64 = 4.0;
    pub const GROUP_RADIUS: f64 = 12.0;
    pub const GROUP_GAP: f64 = 2.0;
    /// The Attention strip: its card's padding, corners and margin below
    /// it; its heading's line and baseline; an entry's line, baseline and
    /// margins, and its Status's dot; the capsule its Status is written in,
    /// and the room each side of the word.
    pub const STRIP_PAD: f64 = 6.0;
    pub const STRIP_RADIUS: f64 = 12.0;
    pub const STRIP_GAP: f64 = 10.0;
    pub const STRIP_HEAD: f64 = 22.0;
    pub const STRIP_HEAD_BASE: f64 = 15.0;
    pub const ENTRY: f64 = 28.0;
    pub const ENTRY_BASE: f64 = 18.5;
    pub const ENTRY_X: f64 = 8.0;
    pub const ENTRY_DOT: f64 = 8.0;
    pub const PILL: f64 = 18.0;
    pub const PILL_X: f64 = 7.0;
    /// The Main area: its margin from the window's edges, and between two
    /// cards, its Terminals'; their corners; the header at the top of
    /// each, with its margin, its icon and its baseline; the margins
    /// round a Terminal's cells.
    pub const MARGIN: f64 = 8.0;
    /// With the Sidebar put away, the strip above the Main area: the
    /// window's buttons sit on its middle line.
    pub const STRIP: f64 = 2.0 * BUTTON_LINE;
    pub const GUTTER: f64 = 8.0;
    pub const CARD_RADIUS: f64 = 9.0;
    pub const HEADER: f64 = 34.0;
    pub const HEADER_X: f64 = 12.0;
    pub const HEADER_BASE: f64 = 21.5;
    /// A button in a header, a square on its middle line, and the margin
    /// after the last: its icon is as far from the card's edge as the
    /// header's own is at its start.
    pub const CARD_BUTTON: f64 = 26.0;
    pub const CARD_BUTTON_END: f64 = 7.0;
    /// The button that closes a row's Terminal, a square on its title's
    /// line, and the margin after it; the corners of a button's fill under
    /// the pointer.
    pub const ROW_BUTTON: f64 = 22.0;
    pub const ROW_BUTTON_END: f64 = 4.0;
    pub const BUTTON_RADIUS: f64 = 6.0;
    /// The least room a card's title keeps while the Panes' buttons show,
    /// as a folder cut short does.
    pub const TITLE_LEAST: f64 = 28.0;
    pub const MAIN_X: f64 = 12.0;
    pub const MAIN_TOP: f64 = 7.0;
    pub const MAIN_BOTTOM: f64 = 10.0;
    /// The least a divider dragged leaves a Pane, across or down.
    pub const LEAST: f64 = 80.0;
}

/// What the Core has told of the Sidebar: shared by the thread that hears
/// it and the window that draws it.
#[derive(Default)]
pub struct Told {
    sidebar: Sidebar,
    /// The Core sent a complete layout, as it does after a handoff.
    snapshot: bool,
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
pub fn follow(told: &Shared, waker: &Waker, route: &super::connection::Connection, restore: bool) {
    // A fresh route already awaits its first sidebar. Counting the start
    // as a disconnect would discard input queued before this thread ran.
    let mut next = route.stream(false).ok().or_else(||route.reconnect(||true));
    // Order Restore and Sidebar on one connection. GPU setup and opening
    // the initial window do not have to wait for a preliminary round trip.
    if restore && route.remote()
        && let Some(s) = &mut next
    {
        let _ = wire::send(s, &Request::Restore { argv: vec![], cwd: String::new(), env: vec![] }.encode());
    }
    while let Some(mut stream) = next.take() {
        if !route.track(&stream) { return; }
        if wire::send(&mut stream, &Request::Sidebar.encode()).is_ok() {
            while let Ok(message) = wire::receive(&mut stream, wire::MAX_FRAME) {
                let mut told = lock(told);
                match Reply::decode(&message) {
                    Some(Reply::Sidebar(sidebar)) => {
                        route.follow(true);
                        // What a Terminal that is gone was, goes with it.
                        told.facts.retain(|&id, _| sidebar.contains(id));
                        told.sidebar = sidebar;
                        told.snapshot = true;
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
        route.follow(false);
        waker.wake();
        next = route.reconnect(|| true);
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

/// A Terminal the Main area shows: its card, the header at the card's
/// top, and the room for its cells under it.
#[derive(Debug, Clone, Copy)]
pub struct Shown {
    pub id: u32,
    pub header: Rect,
    pub room: Rect,
    /// All of its part of the Main area: its card.
    pub(super) part: Rect,
}

/// A Terminal's row, where it is laid out.
#[derive(Debug, Clone, Copy)]
struct Line {
    id: u32,
    rect: Rect,
    /// It is one of a Split's rows: the Split's place among the Sidebar's.
    split: Option<usize>,
    depth: usize,
}

/// Selecting another window's existing row should show its screen
/// without taking over the size of its terminals.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Update {
    Refresh,
    Follow,
}

/// The Sidebar as the window has it: what the Core last told, where each
/// row is drawn, and the Terminal keys go to, whose row the Main area
/// shows.
pub struct Bar {
    machines: machines::List,
    pub section: Option<Tool>,
    pub making: Option<Making>,
    pub inspector_hidden: bool,
    pub inspector_width: f64,
    pub projects: super::projects::Projects,
    places: Vec<projects::Place>,
    tabs: tabs::Strip,
    documents: Vec<documents::Document>,
    pub(super) inspector_section: Option<Tool>,
    pub(super) console_chats: HashSet<u32>,
    // Like the sidebar, reading positions belong to one live computer
    // in one window. Never hold an inactive screen or subscription here.
    reading: HashMap<u32, u64>,
    pub(super) history: [bool; 2],
    pub(super) chat_titles: HashMap<u32,String>,
    pub(super) chat_questions: HashMap<u32,String>,
    pub(super) chat_revision: Option<u64>,
    told: Shared,
    /// The Sidebar is put away: the Main area takes the window, under a
    /// strip the window's buttons sit in.
    hidden: bool,
    /// The window is in native full screen: its title bar and traffic lights
    /// hide, so the head buttons center on the card header's line, dragging
    /// is off, and a hidden Sidebar needs no top strip.
    full_screen: bool,
    /// How wide the user made the Sidebar, in points.
    width: f64,
    sidebar: Sidebar,
    activity_revision: u64,
    facts: HashMap<u32, Facts>,
    /// The focus the Core last told: a change to it is followed, so that
    /// whoever moves it, the App shows it.
    told_focus: Option<u32>,
    /// The Terminals the App asked the Core to look at, oldest first, that
    /// it has not told back yet. One told back is no news, and neither is
    /// one asked for before it: keys went on from there, to what is still
    /// to come back.
    asked: VecDeque<u32>,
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
    folded: HashSet<u32>,
    scroll: f64,
    scroll_max: f64,
    reveal: Option<u32>,
    /// What the Main area shows, and the dividers between them.
    pub browsers: super::browser_pane::Browsers,
    browser_agents: String,
    shown: Vec<Shown>,
    dividers: Vec<Divider>,
    /// The Pane zoomed to fill the Main area, and the Split's Terminals when
    /// it was zoomed: App state alone, cleared when focus or that Split
    /// changes.
    zoomed: Option<(u32, Vec<u32>)>,
    rule: Option<Rect>,
    /// The window's size and pixels to a point, as last laid out.
    size: (usize, usize),
    scale: f64,
    drag: Option<Drag>,
    /// Where the pointer is, while nothing is pressed and no card is shown
    /// over the window, and the card and the row it came to there: they
    /// show their buttons while they are still under it.
    pointer: Option<(f64, f64)>,
    came_to: (Option<u32>, Option<u32>),
    /// Where each row is drawn, gliding to where it is laid out, and when
    /// they last moved.
    drawn: HashMap<u32, (f64, f64)>,
    glided: Option<Instant>,
    /// The rows as they lie without a Terminal being dragged: the middle of
    /// each, and whether it is pinned. The room left where it would go.
    slots: Vec<(f64, bool)>,
    room: Option<Rect>,
    /// The step of its turn a working Agent's arc is drawn at.
    spin: u8,
    /// The user's home folder, and for each Terminal whose folder is known,
    /// what its row calls that folder and how wide that is, in pixels.
    home: String,
    folders: HashMap<u32, (String, i32)>,
    /// For each Terminal with a row, its name, and how wide that is in its
    /// row and in its card's header, in pixels.
    names: HashMap<u32, (String, i32, i32)>,
    numbered: HashSet<u32>,
    /// Names and folders need measuring only when Facts or scale change.
    measured: bool,
    /// How wide each Status's name is written, in pixels: idle, working,
    /// blocked, done, error.
    words: [i32; 5],
    /// And in the list's head: the button for a new workspace in full, the
    /// one that opens a folder, and the wider of the two headings.
    create: i32,
    open: i32,
    heading: i32,
    /// And what the agents' rows say.
    said: activity::Widths,
    /// A notice uses the slot that normally shows the installed release.
    update: Option<(&'static str, String, bool)>,
}

impl Bar {
    pub fn new(told: Shared) -> Bar {
        Bar {
            machines: machines::List::default(),
            section: None,
            making: None,
            inspector_hidden: false,
            inspector_width: 248.,
            projects: Default::default(),
            places: Vec::new(),
            tabs: Default::default(),
            documents: Vec::new(),
            console_chats: HashSet::new(),
            reading: HashMap::new(),
            history: [false; 2],
            inspector_section: None,
            chat_titles: HashMap::new(),
            chat_questions: HashMap::new(),
            chat_revision: None,
            told,
            hidden: false,
            full_screen: false,
            width: size::WIDTH,
            sidebar: Sidebar::default(),
            activity_revision: 0,
            facts: HashMap::new(),
            told_focus: None,
            asked: VecDeque::new(),
            focus: None,
            looked: None,
            strip: None,
            entries: Vec::new(),
            lines: Vec::new(),
            folded: HashSet::new(),
            scroll: 0.0,
            scroll_max: 0.0,
            reveal: None,
            browsers: Default::default(),
            browser_agents: String::new(),
            shown: Vec::new(),
            dividers: Vec::new(),
            zoomed: None,
            rule: None,
            size: (0, 0),
            scale: 1.0,
            drag: None,
            pointer: None,
            came_to: (None, None),
            drawn: HashMap::new(),
            glided: None,
            slots: Vec::new(),
            room: None,
            spin: 0,
            // As the system finds it, through any link on the way: as a
            // program's folder is told.
            home: std::env::var("HOME").ok().and_then(|home| std::fs::canonicalize(home).ok()).map(|home| home.to_string_lossy().into_owned()).unwrap_or_default(),
            folders: HashMap::new(),
            names: HashMap::new(),
            numbered: HashSet::new(),
            measured: false,
            words: [0; 5],
            create: 0,
            open: 0,
            heading: 0,
            said: activity::Widths::default(),
            update: None,
        }
    }

    pub fn read_notes(&mut self) {
        if std::mem::take(&mut self.machines.unread) {
            super::releases::mark_read();
        }
    }

    /// Shows where an update stands, or nothing: whether that changes
    /// what shows.
    pub fn show_update(&mut self, shown: Option<(&'static str, String, bool)>) -> bool {
        if self.update == shown { return false; }
        self.update = shown;
        true
    }

    fn version_slot(&self) -> Option<Rect> {
        (!self.shelved()).then_some(self.machines.version)
    }

    /// Measures each Terminal's name and what its row calls its folder, as
    /// they change, and the Statuses' names, once.
    pub fn measure(&mut self, glyphs: &mut Glyphs) {
        if self.measured {
            return;
        }
        self.measured = true;
        self.names.retain(|id, _| self.facts.contains_key(id));
        for &id in self.facts.keys() {
            if self.names.get(&id).is_some_and(|(known, ..)| *known == self.pane_title(id)) {
                continue;
            }
            let name = self.pane_title(id).into_owned();
            let mut width = |style| (glyphs.width(&name, style) * self.scale).ceil() as i32;
            let (row, header) = (width(Style::Title), width(Style::Heading));
            self.names.insert(id, (name, row, header));
        }
        if self.words[0] == 0 {
            for (word, name) in self.words.iter_mut().zip(STATUS_LABELS) {
                *word = (glyphs.width(name, Style::Note) * self.scale).ceil() as i32;
            }
            let mut wide = |text, style| (glyphs.width(text, style) * self.scale).ceil() as i32;
            self.create = wide(Tool::NewWorkspace.label(), Style::Title);
            self.open = wide(navigation::OPEN, Style::Caption);
            self.heading = wide("Projects", Style::Caption).max(wide("Terminals", Style::Caption));
        }
        let agents: Vec<_> = self.facts.keys().map(|&id| self.tab_summary(id)).collect();
        let wide = |text: &str, style| (glyphs.width(text, style) * self.scale).ceil() as i32;
        self.said.measure(agents.iter().chain(self.machines.tabs()), wide);
        let facts = &self.facts;
        self.folders.retain(|id, _| facts.get(id).is_some_and(|facts| !facts.folder.is_empty()));
        for facts in self.facts.values().filter(|facts| !facts.folder.is_empty()) {
            let name = folder_name(&facts.folder, &self.home);
            if self.folders.get(&facts.id).is_none_or(|(shown, _)| *shown != name) {
                let width = (glyphs.width(&name, Style::Note) * self.scale).ceil() as i32;
                self.folders.insert(facts.id, (name, width));
            }
        }
    }

    /// Where a row drawn at `rect` shows its Terminal's folder, on its
    /// title's line at its end, and what it calls it: in what room its
    /// title leaves, if that is enough for a short name.
    fn folder(&self, id: u32, rect: Rect) -> Option<(Rect, &str)> {
        let px = |points: f64| (points * self.scale).round() as i32;
        let end = rect.x + rect.width - px(size::ROW_X + 4.0);
        let title = self.names.get(&id).map_or(0, |&(_, width, _)| width);
        let (name, width) = self.folder_in(id, end - self.text_x(rect) - title - px(size::FOLDER_GAP))?;
        let base = rect.y + self.title_base(id);
        Some((Rect { x: end - width, y: base - px(13.0), width, height: px(17.0) }, name))
    }

    /// The folder menu leaves room for the leading part of the title.
    fn header_workspace(&self, shown: &Shown, end: i32) -> Option<(Button, Rect)> {
        let px = |points: f64| (points * self.scale).round() as i32;
        let header = shown.header;
        if self.tab_header(shown) || self.tabs.local || self.conversation(shown.id) || header.height < px(22.) {
            return None;
        }
        let text = self.header_text_x(header);
        let gap = px(size::FOLDER_GAP);
        let name = self.names.get(&shown.id)?.2;
        let room = end - text - name.min(px(size::TITLE_LEAST)) - gap - px(30.);
        let (_, width) = self.folder_in(shown.id, room.min(px(150.)))?;
        let width = width + px(30.);
        let x = (text + name + gap).min(end - width);
        Some((Button::Workspaces(shown.id), Rect {x, y:header.y+(header.height-px(22.))/2,width,height:px(22.)}))
    }

    /// What a Terminal's folder is called, and how wide it is written in
    /// `room` pixels: whole if it fits, else cut short, or left out if the
    /// room is too little for that.
    fn folder_in(&self, id: u32, room: i32) -> Option<(&str, i32)> {
        let (name, width) = self.folders.get(&id)?;
        let fits = *width <= room || room >= (size::FOLDER_LEAST * self.scale).round() as i32;
        fits.then_some((name.as_str(), (*width).min(room)))
    }

    /// Where a row drawn at `rect` starts its title and message.
    fn text_x(&self, rect: Rect) -> i32 {
        rect.x + ((size::ROW_X + size::TILE + size::TILE_GAP) * self.scale).round() as i32
    }

    /// How far down a Terminal's row its title's baseline is: in the
    /// middle of a row with a title alone, above the message in another.
    fn title_base(&self, id: u32) -> i32 {
        let middle = if self.message(id).is_empty() { size::ROW / 2.0 + 4.5 } else { size::TITLE_BASE };
        (middle * self.scale).round() as i32
    }

    /// The square a row drawn at `rect` draws its icon on: at its start,
    /// in the middle of its height.
    fn tile(&self, rect: Rect) -> Rect {
        let px = |points: f64| (points * self.scale).round() as i32;
        let side = px(size::TILE);
        Rect { x: rect.x + px(size::ROW_X), y: rect.y + (rect.height - side) / 2, width: side, height: side }
    }

    /// Where a row drawn at `rect` shows its Agent's Status: a dot on its
    /// square's lower right corner.
    fn badge(&self, rect: Rect) -> Rect {
        let px = |points: f64| (points * self.scale).round() as i32;
        let (tile, side) = (self.tile(rect), px(size::DOT));
        let out = px(size::DOT_OUT);
        Rect { x: tile.x + tile.width - side + out, y: tile.y + tile.height - side + out, width: side, height: side }
    }

    /// Draws a working Agent's arc at a step of its turn.
    pub fn spin(&mut self, step: u8) {
        self.spin = step % icons::TURN;
    }

    /// Whether the window shows a working Agent's arc, which turns: in its
    /// row, or in the header of its card.
    pub fn spinning(&self) -> bool {
        let height = self.size.1 as i32;
        self.lines.iter().any(|line| line.rect.y < height && line.rect.y + line.rect.height > 0 && self.working(line.id))
            || self.shown.iter().any(|shown| self.working(shown.id))
    }

    /// Whether an Agent reported it is working: shown by an arc that
    /// turns, as long as it works.
    fn working(&self, id: u32) -> bool {
        self.agent(id).is_some_and(|facts| facts.status == "working" && !facts.inferred)
    }

    /// Where a working Agent's arc is drawn, in a row drawn at `rect`: in
    /// the middle of its square, in place of its icon.
    fn spinner(&self, rect: Rect) -> Rect {
        let px = |points: f64| (points * self.scale).round() as i32;
        let (width, height) = icons::size(Icon::Spinner(0));
        let (tile, width, height) = (self.tile(rect), px(width), px(height));
        Rect { x: tile.x + (tile.width - width) / 2, y: tile.y + (tile.height - height) / 2, width, height }
    }

    /// Where the head's buttons sit vertically: aligned with the window's
    /// traffic lights, or centered on the card header's line in full screen
    /// where the title bar hides.
    fn button_line(&self) -> f64 {
        if self.full_screen { size::MARGIN + size::HEADER / 2.0 } else { size::BUTTON_LINE }
    }

    /// Where a button of the head is: at its end, on the line of the
    /// window's own buttons.
    fn head_buttons(&self) -> impl Iterator<Item = Button> {
        BUTTONS
            .into_iter()
            .filter(|b| !self.shelved() && (*b != Button::Computers || self.width >= 174.0))
    }

    fn button(&self, button: Button) -> Rect {
        let px = |points: f64| (points * self.scale).round() as i32;
        let (square, index) = (px(size::BUTTON), BUTTONS.iter().position(|&b| b == button).unwrap_or(0) as i32);
        let end = self.side() - px(size::PAD) - index * square;
        Rect { x: end - square, y: px(self.button_line()) - square / 2, width: square, height: square }
    }

    /// Where the Sidebar ends and the Main area starts, in pixels from the
    /// window's left. Preserve the requested width while temporarily
    /// leaving room for the terminal on a smaller display.
    fn side(&self) -> i32 {
        (self.width.min(self.most_width()) * self.scale).round() as i32
    }

    /// The most the Sidebar can be made, in points, in the window as it
    /// is: never so wide it leaves the Main area less than a Pane's least.
    fn most_width(&self) -> f64 {
        match self.size.0 {
            0 => size::MOST_WIDTH,
            window => (window as f64 / self.scale - size::MARGIN - compact::WORKING_WIDTH).clamp(size::LEAST_WIDTH, size::MOST_WIDTH),
        }
    }

    /// How wide the Sidebar is drawn, in points.
    pub fn width(&self) -> f64 {
        f64::from(self.side()) / self.scale
    }

    /// Makes the Sidebar `width` points wide, or as near as the least, the
    /// most and the window let it be: whether its edge moved.
    pub fn set_width(&mut self, width: f64) -> bool {
        let side = self.side();
        self.width = width.round().clamp(size::LEAST_WIDTH, self.most_width());
        self.side() != side
    }

    /// Makes the Sidebar as wide as it starts: whether its edge moved.
    pub fn reset_width(&mut self) -> bool {
        let side = self.side();
        self.width = size::WIDTH;
        self.side() != side
    }

    /// The Sidebar's edge, which a drag makes it as wide as: the margin
    /// between its rows and the Main area, the window's height down.
    fn edge(&self) -> Option<Rect> {
        let side = self.side();
        let margin = (size::PAD * self.scale).round() as i32;
        (!self.shelved()).then(|| Rect { x: side - margin, y: 0, width: margin, height: self.size.1 as i32 })
    }

    /// Whether a pixel of the window is on the Sidebar's edge.
    pub fn edge_at(&self, x: f64, y: f64) -> bool {
        self.edge().is_some_and(|edge| edge.contains(x, y))
    }

    /// Sets whether the window is in native full screen: whether that
    /// changed.
    pub fn set_full_screen(&mut self, full_screen: bool) -> bool {
        if self.full_screen == full_screen {
            return false;
        }
        self.full_screen = full_screen;
        true
    }

    /// Puts the Sidebar away, or shows it again, from the next layout on.
    pub fn hide(&mut self, hidden: bool) {
        self.hidden = hidden;
    }

    /// Whether the Sidebar is put away.
    pub fn hidden(&self) -> bool {
        self.hidden
    }

    /// The button at a pixel of the window, of those shown: at the head,
    /// in a card's header, or in the row under the pointer.
    pub fn button_at(&self, x: f64, y: f64) -> Option<Button> {
        if let Some(button) = self.status_button(x, y) {
            return Some(button);
        }
        if let Some((tool, _)) = self.empty_projects().into_iter().flatten().find(|(_, r)| r.contains(x, y)) {
            return Some(Button::Tool(tool));
        }
        if self.compact() && let Some((button, _)) = self.compact_actions().find(|(_, rect)| rect.contains(x, y)) {
            return Some(button);
        }
        let mut head = self.head_buttons().map(|button| (button, self.button(button)));
        let row = self.pointed_row().filter(|_| !self.project_mode()).map(|line| (Button::RowClose(line.id), self.row_close(line.id, line.rect)));
        if self.version_slot().is_some_and(|r| r.contains(x,y)) {
            return Some(Button::Update);
        }
        if !self.shelved() && let Some((button, _)) = self.navigation().find(|(_, r)| r.contains(x, y)) {
            return Some(button);
        }
        if self.owns(x) {
            if self.in_head(y) {
                return head.find(|(_, rect)| rect.contains(x, y)).map(|(button, _)| button);
            }
            if y >= f64::from(self.list_bottom()) { return None; }
            if self.unread_button().is_some_and(|r| r.contains(x, y)) {
                return Some(Button::Unread);
            }
            if let Some((button, _)) = row.filter(|(_, rect)| rect.contains(x, y)) {
                return Some(button);
            }
            let line = self.lines.iter().find(|line| y >= f64::from(line.rect.y) && y < f64::from(line.rect.y + line.rect.height))?;
            if self.project_mode() { return None; }
            return self.fold_rect(line).filter(|rect| rect.contains(x, y)).map(|_| Button::Fold(line.id));
        }
        if self.tabs.bounds.is_some_and(|r| r.contains(x, y)) {
            return self.tabs.actions.iter().find_map(|(button, r)| r.contains(x, y).then_some(*button));
        }
        let shown = self.shown.iter().rev().find(|shown| shown.part.contains(x, y))?;
        if !shown.header.contains(x, y) && !self.conversation(shown.id) {
            return None;
        }
        self.visible_buttons(shown).into_iter().find(|(_, rect)| rect.contains(x, y)).map(|(button, _)| button)
            .filter(|button| !self.fixed_mode(*button))
    }

    fn fixed_mode(&self, button: Button) -> bool {
        use crate::consult::Mode;
        matches!(button, Button::Mode(id) if matches!(self.mode(id), Some(Mode::Reply | Mode::ReplyTask)))
    }

    fn mode(&self, id: u32) -> Option<crate::consult::Mode> {
        crate::consult::Mode::split(&self.facts.get(&id)?.title).map(|(_, mode)| mode)
    }

    /// The pointer is at a pixel of the window, or where the Sidebar minds
    /// it nowhere: whether what that shows changes, the buttons of the card
    /// and the row under it, and the button it is over.
    pub fn point_at(&mut self, at: Option<(f64, f64)>) -> bool {
        let grip = |point: Option<(f64,f64)>| point.and_then(|(x,y)| self.browsers.slots.iter().find(|s| s.divider.contains(x,y)).map(|s| s.id));
        let place = |p:Option<(f64,f64)>| p.and_then(|(x,y)| self.project_hover(x,y));
        let tab = |p:Option<(f64,f64)>| p.and_then(|(x,y)| self.tab_at(x,y));
        let moved = grip(self.pointer) != grip(at) || place(self.pointer) != place(at) || tab(self.pointer) != tab(at);
        let over = self.pointer.and_then(|(x, y)| self.machine_at(x, y));
        let before = self.pointed();
        self.pointer = at;
        self.came_to = (self.card_under(), self.row_under().map(|line| line.id));
        moved || self.pointed() != before || over != at.and_then(|(x, y)| self.machine_at(x, y))
    }

    fn pointed(&self) -> (Option<u32>, Option<u32>, Option<Button>) {
        let button = self.pointer.and_then(|(x, y)| self.button_at(x, y));
        (self.pointed_card(), self.pointed_row().map(|line| line.id), button)
    }

    /// The card under the pointer, if the pointer came to it: one laid out
    /// anew under a pointer that did not move shows no buttons until it
    /// does, as one that slid there may be about to be clicked for another.
    fn pointed_card(&self) -> Option<u32> {
        self.card_under().filter(|&id| self.came_to.0 == Some(id) && self.popup().is_none_or(|popup| popup.id == id))
    }

    /// The row under the pointer, if the pointer came to it.
    fn pointed_row(&self) -> Option<Line> {
        self.row_under().filter(|line| self.came_to.1 == Some(line.id))
    }

    fn card_under(&self) -> Option<u32> {
        let (x, y) = self.pointer?;
        self.shown.iter().rev().find(|shown| shown.part.contains(x, y)).map(|shown| shown.id)
    }

    fn row_under(&self) -> Option<Line> {
        let (x, y) = self.pointer?;
        if !self.owns(x) || self.in_head(y) || y >= f64::from(self.list_bottom()) {
            return None;
        }
        self.lines.iter().find(|line| line.rect.contains(x, y)).copied()
    }

    /// Where a row drawn at `rect` shows the button that closes its
    /// Terminal: at its end, in the middle of its title's line, where its
    /// folder is written while the pointer is elsewhere.
    fn row_close(&self, id: u32, rect: Rect) -> Rect {
        let px = |points: f64| (points * self.scale).round() as i32;
        let side = px(size::ROW_BUTTON);
        let middle = rect.y + self.title_base(id) - px(4.5);
        Rect { x: rect.x + rect.width - px(size::ROW_BUTTON_END) - side, y: middle - side / 2, width: side, height: side }
    }

    /// A button's icon in the middle of its square, in the secondary color;
    /// under the pointer, in the label's, on a faint fill.
    fn button_mark(&self, button: Button, at: Rect, theme: &Theme, marks: &mut Vec<Mark<'_>>) {
        let px = |points: f64| (points * self.scale).round() as i32;
        let chrome = &theme.chrome;
        let over = !self.fixed_mode(button) && self.pointer.is_some_and(|(x, y)| at.contains(x, y));
        if over {
            let (width, height, radius) = (at.width.max(0) as u16, at.height.max(0) as u16, px(size::BUTTON_RADIUS) as u16);
            marks.push(Mark::Rect { x: at.x, y: at.y, width, height, radius, color: chrome.tile });
        }
        let [r, g, b] = match button {
            Button::Browser(id) if self.browsers.visible(id) => chrome.status[1],
            Button::Close(_) | Button::RowClose(_) if over => chrome.status[4],
            _ if over => chrome.label,
            _ => chrome.secondary,
        };
        if button == Button::Terminals {
            self.compact_switcher(at, over, theme, marks);
            return;
        }
        if button == Button::Tool(Tool::NewWorkspace) {
            self.compact_create(at, over, theme, marks);
            return;
        }
        if let Button::Workspaces(id) = button {
            let mut p = super::card::Paint { marks, scale:self.scale };
            if !over { p.fill(at, 7., chrome.group); }
            let folder = self.folders.get(&id).map_or("", |(name, _)| name.as_str());
            p.text(Rect { x:at.x+px(8.), width:at.width-px(28.), ..at },folder,Style::Note, Align::Start, [r,g,b]);
            p.icon(Rect { x:at.x+at.width-px(21.), width:px(18.), ..at },Icon::Down,[r,g,b]);
            return;
        }
        if matches!(button, Button::Review(_)) && at.width > at.height {
            let mut p = super::card::Paint { marks, scale: self.scale };
            p.icon(Rect { width:px(24.),..at }, Icon::Branch, [r,g,b]);
            p.text(Rect { x:at.x+px(23.), width:at.width-px(23.),..at }, "Changes", Style::Message, Align::Start, [r,g,b]);
            return;
        }
        if let Button::Agents(id) = button {
            let mut p = super::card::Paint { marks, scale:self.scale };
            if !over && self.selection() == Some(id) { p.fill(p.inset(at,0.,1.),7.,chrome.group); }
            p.icon(Rect { width:px(22.),..at }, Icon::Agent, if theme.is_dark() { [172, 189, 249] } else { [69, 92, 160] });
            p.text(Rect { x:at.x+px(21.), width:at.width-px(21.),..at },"New task", Style::Message, Align::Start, chrome.label);
            return;
        }
        if let Button::Mode(id) = button {
            let label = {
                use crate::consult::Mode;
                match self.mode(id) {
                    Some(Mode::Task) => "Task · Edits allowed ⇥",
                    Some(Mode::Reply) => "Reply · Advice only",
                    Some(Mode::ReplyTask) => "Reply · Edits allowed",
                    Some(Mode::Ask) => "Ask · Advice only  ⇥",
                    _ => "Ask / Task   ⇥",
                }
            };
            let h = px(22.0);
            let rect = Rect { y: at.y + (at.height - h) / 2, height: h, ..at };
            if !self.fixed_mode(button) {
                marks.push(super::card::filled(rect, 6.0, self.scale, [r, g, b, 0x18]));
            }
            marks.push(Mark::Label {
                text: Cow::Borrowed(label), style: Style::Note, x: at.x, y: at.y + at.height / 2 + px(4.0),
                width: at.width as u16, align: Align::Center, color: chrome.label,
            });
            return;
        }
        let (icon, (w, h)) = (button.icon(), icons::size(button.icon()));
        marks.push(Mark::Icon { icon, x: at.x + (at.width - px(w)) / 2, y: at.y + (at.height - px(h)) / 2, color: [r, g, b, 255] });
    }

    /// Where a card's header starts its name: after its icon.
    fn header_text_x(&self, header: Rect) -> i32 {
        let px = |points: f64| (points * self.scale).round() as i32;
        header.x + px(size::HEADER_X) + px(icons::size(Icon::Prompt).0 + 8.0)
    }

    /// Where the buttons of a card's header go, from its end: closing its
    /// Terminal, then a Pane below it and one to its right, each a square
    /// on the header's middle line. They keep their room in every card,
    /// shown or not, so that nothing moves as the focus does. A header too
    /// low for them has none; in one too narrow, the Panes' go first, as
    /// long as the title keeps its least, and × once its icon is reached.
    fn card_buttons(&self, shown: &Shown) -> Vec<(Button, Rect)> {
        let px = |points: f64| (points * self.scale).round() as i32;
        let (header, side) = (shown.header, px(size::CARD_BUTTON));
        if self.tab_header(shown) {
            return self.tabs.actions.clone();
        }
        if header.height < side {
            return Vec::new();
        }
        let text_x = self.header_text_x(header);
        let mut end = header.x + header.width - px(size::CARD_BUTTON_END);
        let mut buttons = Vec::new();
        let id = shown.id;
        let actions: &[Button] = if self.parent(id).is_some() {
            &[Button::Hide(id), Button::Browser(id), Button::Detach(id), Button::NewHelper(id), Button::Review(id)]
        } else if self.tabs.local && !self.conversation(id) {
            &[
                Button::Close(id),
                Button::Below(id),
                Button::Right(id),
                Button::NewTerminal,
                Button::Browser(id),
                Button::NewHelper(id),
            ]
        } else {
            &[Button::Close(id), Button::Browser(id), Button::Below(id), Button::Right(id), Button::NewHelper(id), Button::Review(id)]
        };
        let reserve = if self.children(id).is_empty() { 0 } else { px(42.0) };
        for &button in actions {
            if matches!(button, Button::Browser(_)) && (!self.machines.is_local() || !desktop::browser::available()) {
                continue;
            }
            let least = match button {
                Button::Close(_) | Button::Hide(_) => text_x,
                _ => text_x + px(size::TITLE_LEAST) + px(size::FOLDER_GAP) + reserve,
            };
            if end - side < least {
                break;
            }
            let width = if matches!(button, Button::Review(_)) && end - px(88.) >= text_x + px(264.) + reserve {
                px(88.)
            } else { side };
            buttons.push((button, Rect { x: end - width, y: header.y + (header.height - side) / 2, width, height: side }));
            end -= width;
        }
        let width = px(142.0);
        if self.conversation(id) && self.console_chats.contains(&id) && end - width >= text_x + px(90.0) + reserve {
            buttons.push((Button::Mode(id), Rect { x: end - width - px(4.0), y: header.y + (header.height - side) / 2, width, height: side }));
        } else if !self.tabs.local && end - px(92.0) >= text_x + px(136.0) + reserve {
            buttons.push((Button::Agents(id), Rect { x: end - px(92.0), y: header.y + (header.height - side) / 2, width: px(88.0), height: side }));
        }
        buttons
    }

    /// The buttons the cards show: those of the card keys go to, and of the
    /// one under the pointer.
    fn card_buttons_shown(&self) -> Vec<(Button, Rect)> {
        self.shown.iter().flat_map(|shown| self.visible_buttons(shown)).collect()
    }

    /// Whether a press at a pixel of the window, on none of the head's
    /// buttons, moves the window, as its title bar would: the Sidebar's
    /// head; the margin above the Main area's cards; the header of a
    /// Terminal alone there, which no drag takes out of a Split.
    pub fn moves_window(&self, x: f64, y: f64) -> bool {
        if self.full_screen {
            return false;
        }
        let px = |points: f64| points * self.scale;
        let main = self.main_area();
        let head = x < f64::from(main.x) && y < px(size::HEAD);
        let margin = x >= f64::from(main.x) && y < f64::from(main.y);
        let alone = self.browsers.slots.is_empty() && matches!(self.shown.as_slice(), [shown] if shown.header.contains(x, y));
        head || margin || alone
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

    /// The Pane whose header is at a pixel of the window: by its header,
    /// unless it moves the window, it is dragged out of its Split.
    pub fn header_at(&self, x: f64, y: f64) -> Option<u32> {
        self.shown.iter().find(|shown| shown.header.contains(x, y)).map(|shown| shown.id)
    }

    /// Starts dragging a pane by its row, which
    /// keeps where it was taken hold of, or by its Pane's header, its row
    /// taken hold of in the middle.
    pub fn start_drag(&mut self, id: u32, press: (f64, f64), at: (f64, f64), by_row: bool) {
        let rect = match self.lines.iter().find(|line| line.id == id) {
            Some(line) => line.rect,
            None if !by_row => Rect {
                width: ((self.width - 2.0 * size::PAD) * self.scale).round() as i32,
                height: (size::ROW * self.scale).round() as i32,
                ..Rect::default()
            },
            None => return,
        };
        let grab = if by_row {
            (press.0 - f64::from(rect.x), press.1 - f64::from(rect.y))
        } else {
            (f64::from(rect.width) / 2.0, f64::from(rect.height) / 2.0)
        };
        let home = self.groups().iter().position(|(_, ids)| ids.as_slice() == [id]);
        let pinned = self.sidebar.pinned.iter().any(|&pin| self.sidebar.helpers.root(pin) == id);
        self.drag = Some(Drag { id, grab, size: (rect.width, rect.height), at, drop: None, home, pinned });
        // Its row leaves its place: where the others lie without it.
        self.lay_out(self.size, self.scale);
        self.drag_to(at);
    }

    /// The pointer dragging a pane is at `at` now.
    pub fn drag_to(&mut self, at: (f64, f64)) {
        let Some(drag) = self.drag else { return };
        let drop = self.drop_at(&drag, at);
        self.drag = Some(Drag { at, drop, ..drag });
        self.lay_out(self.size, self.scale);
    }

    pub fn dragging(&self) -> bool {
        self.drag.is_some()
    }

    pub fn cancel_drag(&mut self) -> bool {
        if self.drag.take().is_none() {
            return false;
        }
        self.lay_out(self.size, self.scale);
        true
    }

    /// Only Terminal moves go to the Core. The optional selection redraws
    /// a local move immediately, even when the Terminal was already focused.
    pub fn end_drag(&mut self) -> (Vec<Request>, Option<u32>) {
        let Some(drag) = self.drag.take() else { return (Vec::new(), None) };
        let id = drag.id;
        if !self.project_mode() && self.owns(drag.at.0) && !matches!(drag.drop, Some(Drop::Pane { .. })) {
            self.drawn.insert(id, (drag.at.0 - drag.grab.0, drag.at.1 - drag.grab.1));
        }
        let anchor = self.browsers.anchor(id);
        let mut requests = Vec::new();
        let mut select = None;
        match drag.drop {
            Some(Drop::Row { at }) if let Some(anchor) = anchor => {
                self.browsers.detach(anchor, at as usize - 1);
                select = Some(id);
            }
            Some(Drop::Pane { target, side, .. }) if let Some(anchor) = anchor => {
                self.browsers.beside(anchor, target, side);
                select = Some(id);
            }
            Some(Drop::Row { at }) => {
                // A standalone browser occupies a visual slot but no Core row.
                let mut groups = self.groups();
                if let Some((from, (_, members))) = groups.iter().enumerate().find(|(_, (_, ids))| ids.contains(&id)) {
                    let other = members.iter().copied().find(|&m| m != id && self.browsers.anchor(m).is_none());
                    let position = from + usize::from(at as usize <= from + 1);
                    if self.browsers.leave_behind(id, other, position) {
                        select = Some(id);
                    }
                }
                for (_, members) in &mut groups {
                    members.retain(|&key| key != id);
                }
                groups.retain(|(_, members)| !members.is_empty());
                let at = 1 + groups
                    .iter()
                    .take(at as usize - 1)
                    .filter(|(_, members)| members.iter().any(|&m| self.browsers.anchor(m).is_none()))
                    .count() as u32;
                if self.sidebar.rows.contains(&Node::Terminal(id)) {
                    requests.push(Request::Move { id, at });
                } else {
                    requests.push(Request::Tab { id, at });
                }
            }
            Some(Drop::Pane { target, side, .. }) => {
                if let Some(browser) = self.browsers.anchor(target) {
                    let host = self.browsers.host(browser);
                    if self.browsers.tab(browser) {
                        let mut at = 1;
                        for (_, members) in self.groups() {
                            if members.contains(&target) {
                                break;
                            }
                            if members.iter().any(|&m| m != id && self.browsers.anchor(m).is_none()) {
                                at += 1;
                            }
                        }
                        requests.push(Request::Tab { id, at });
                    } else if host != id {
                        requests.push(Request::Join { id, target: host, side: side_code(side) });
                    }
                    let opposite = match side {
                        Side::Left => Side::Right,
                        Side::Right => Side::Left,
                        Side::Up => Side::Down,
                        Side::Down => Side::Up,
                    };
                    self.browsers.beside(browser, id, opposite);
                    select = Some(id);
                } else {
                    requests.push(Request::Join { id, target, side: side_code(side) });
                    requests.push(Request::Focus { id });
                }
            }
            None => {}
        }
        self.lay_out(self.size, self.scale);
        (requests, select)
    }

    /// Preview the same four drop zones on both kinds of pane.
    fn drop_on_pane(&self, id: u32, (x, y): (f64, f64)) -> Option<Drop> {
        let (target, part) = if let Some(slot) = self.browsers.slots.iter().rev().find(|s| s.frame.contains(x, y)) {
            (self.browsers.key(slot.id)?, slot.frame)
        } else {
            let shown = self.shown.iter().find(|shown| shown.part.contains(x, y) && self.parent(shown.id).is_none())?;
            (shown.id, shown.part)
        };
        if id == target {
            return None;
        }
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
        let zone =
            Rect { x: half.x + inset, y: half.y + inset, width: (half.width - 2 * inset).max(0), height: (half.height - 2 * inset).max(0) };
        Some(Drop::Pane { target, side, zone })
    }

    /// Where a Terminal dragged goes, let go of at a pixel of the window.
    fn drop_at(&self, drag: &Drag, (x, y): (f64, f64)) -> Option<Drop> {
        if self.project_mode() {
            // A workspace row represents a location, never a move or
            // split target. Dropping on a header only reorders tabs.
            if self.owns(x) {
                return None;
            }
            if self.tabs.bounds.is_some_and(|head| head.contains(x, y)) {
                return self.tab_slot(drag, (x, y)).map(|(at, _)| Drop::Row { at });
            }
            return self
                .drop_on_pane(drag.id, (x, y))
                .filter(|d| matches!(*d,Drop::Pane{target,..} if self.same_workspace(drag.id,target)));
        }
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

    /// Reports a selection made elsewhere only when switching between
    /// existing rows. The first screen, a new terminal, and returning from
    /// a closed helper still need their initial layout.
    pub fn take(&mut self) -> Option<Update> {
        self.take_with_snapshot().map(|(update, _)| update)
    }

    pub fn take_with_snapshot(&mut self) -> Option<(Update, bool)> {
        let mut told = lock(&self.told);
        if !std::mem::take(&mut told.changed) {
            return None;
        }
        let snapshot = std::mem::take(&mut told.snapshot);
        let before = self.focus();
        let following = told.sidebar.focus != before
            && before.is_some_and(|id| told.sidebar.contains(id))
            && told
                .sidebar
                .focus
                .is_some_and(|id| self.sidebar.contains(id));
        let projects_changed=self.sidebar.projects_revision!=told.sidebar.projects_revision;
        self.sidebar.clone_from(&told.sidebar);
        self.reading.retain(|id, _| self.sidebar.contains(*id));
        self.browsers.retain(|id| self.sidebar.contains(id));
        if projects_changed
            || self.facts.len() != told.facts.len()
            || self.facts.keys().any(|id| !told.facts.contains_key(id))
            || self.projects.bots.iter().any(|bot| {
                bot.terminal != 0
                    && self.facts.get(&bot.terminal).map(|f| &f.status)
                        != told.facts.get(&bot.terminal).map(|f| &f.status)
            })
        {
            self.projects.refresh();
        }
        self.facts.clone_from(&told.facts);
        self.activity_revision = self.activity_revision.wrapping_add(1);
        self.measured = false;
        drop(told);
        self.number_matching_panes();
        // The Core may coalesce a focus and a close into one report.
        // A vanished choice must not swallow the return to its opener.
        if self.focus.is_some_and(|id| !self.sidebar.contains(id)) {
            self.asked.retain(|&id| self.sidebar.contains(id));
            self.focus = self.sidebar.focus;
        }
        if self.sidebar.focus != self.told_focus {
            self.told_focus = self.sidebar.focus;
            if let Some(id) = self.told_focus {
                match self.asked.iter().position(|&asked| asked == id) {
                    Some(at) => {
                        self.asked.drain(..=at);
                        if self.asked.is_empty() {
                            self.focus = Some(id);
                        }
                    }
                    None => self.focus = Some(id),
                }
            }
        }
        if self.browsers.active.is_some_and(|id| Some(self.browsers.host(id)) != self.focus()) {
            self.browsers.active = None;
        }
        if self.drag.is_some_and(|d| !self.sidebar.contains(d.id) && self.browsers.anchor(d.id).is_none()) {
            self.drag = None;
        }
        self.folded.retain(|id| !self.sidebar.helpers.children(*id).is_empty());
        if self.focus() != before && let Some(id) = self.focus() {
            self.reveal(id);
        }
        self.lay_out(self.size, self.scale);
        let update = if following && self.focus() != before {
            Update::Follow
        } else {
            Update::Refresh
        };
        Some((update, snapshot))
    }

    /// The Terminal keys go to: the one last looked at, else the first.
    pub fn focus(&self) -> Option<u32> {
        self.focus.filter(|&id| self.sidebar.contains(id)).or_else(|| {
            let mut row = self.sidebar.rows.first()?;
            loop {
                match row {
                    Node::Terminal(id) => return Some(*id),
                    Node::Row(parts) | Node::Column(parts) => row = &parts.first()?.0,
                }
            }
        })
    }

    /// The Main area: beside the Sidebar, a margin in from the window's
    /// other edges; with the Sidebar put away, a margin in from the left
    /// too, under the strip the window's buttons sit in.
    pub fn main_area(&self) -> Rect {
        let px = |points: f64| (points * self.scale).round() as i32;
        let (x, y) = if self.shelved() {
            (px(size::MARGIN), px(if self.full_screen && (self.hidden || !self.compact()) { size::MARGIN } else { size::STRIP }))
        } else {
            (self.side(), px(size::MARGIN))
        };
        let end = self.inspector().map_or(self.size.0 as i32, |r| r.x);
        let bottom = self.status_bar().map_or(self.size.1 as i32 - px(size::MARGIN), |r| r.y);
        Rect { x, y, width: (end - x - px(size::MARGIN)).max(1), height: (bottom - y).max(1) }
    }

    /// The Helpers Terminal `id` opened, that are still open.
    pub fn helpers_of(&self, id: u32) -> Vec<u32> {
        self.sidebar.helpers.descendants(id).map(|(child, _)| child).collect()
    }

    /// The folder Terminal `id`'s program works in, as the Core last told
    /// it, if it told one.
    pub fn works_in(&self, id: u32) -> Option<&str> {
        self.facts.get(&id).map(|facts| facts.folder.as_str()).filter(|folder| !folder.is_empty())
    }

    pub fn abbreviate(&self, path: &str) -> String {
        std::path::Path::new(path).strip_prefix(&self.home).ok().filter(|_| !self.home.is_empty()).map_or_else(
            || path.to_owned(),
            |tail| if tail.as_os_str().is_empty() { "~".into() } else { format!("~/{}", tail.display()) },
        )
    }

    pub fn folder_label(&self, id: u32) -> String {
        self.works_in(id)
            .map(|path| folder_name(path, &self.home))
            .unwrap_or_default()
    }

    pub fn activity_revision(&self) -> u64 { self.activity_revision }

    pub fn inbox_revision(&self) -> u64 { self.sidebar.inbox_revision }

    pub fn terminal_facts(&self, id: u32) -> Option<&Facts> {
        self.facts.get(&id)
    }

    pub fn has_terminal(&self, id: u32) -> bool {
        self.sidebar.contains(id) || self.browsers.anchor(id).is_some()
    }

    pub fn selection(&self) -> Option<u32> {
        self.browsers.selection().or_else(|| self.focus())
    }

    pub fn browser_target(&self) -> Option<u32> {
        self.browsers.active.or_else(|| self.focus())
    }

    pub fn register_browser(&mut self, id: u32) {
        self.browsers.register(id, |key| self.sidebar.contains(key));
    }

    // Use reported agent names, never web titles or arbitrary terminal output.
    // Keep the actual caller's number even when a Helper inherits its agent.
    fn browser_agents(&self) -> String {
        use std::fmt::Write;
        let mut names = String::from("agents");
        for (&id, facts) in &self.facts {
            let mut app = facts.app.as_str();
            let mut at = id;
            while app.is_empty() && let Some(parent) = self.sidebar.helpers.parent(at) {
                at = parent;
                app = self.facts.get(&at).map_or("", |f| f.app.as_str());
            }
            if app.is_empty() || app.len() > 32 || !app.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b)) {
                continue;
            }
            let name = match app {
                "codex" => "Codex",
                "claude" => "Claude",
                "opencode" => "OpenCode",
                "pi" => "Pi",
                "antigravity" => "Antigravity",
                _ => app,
            };
            let _ = write!(names, " {id}={name}");
        }
        names
    }

    pub fn sync_browser_agents(&mut self, view: desktop::window::View) {
        if self.browsers.is_empty() {
            self.browser_agents.clear();
            return;
        }
        let names = self.browser_agents();
        if names != self.browser_agents && view.browser(&names).is_ok() {
            self.browser_agents = names;
        }
    }

    /// Browser rows participate in the same grouping, row order, hit tests
    /// and drag previews as Terminals, including pinned splits.
    fn groups(&self) -> Vec<(bool, Vec<u32>)> {
        let roots: Vec<_> = self.sidebar.pinned.iter().map(|&pin| self.sidebar.helpers.root(pin)).collect();
        let mut groups: Vec<_> = self
            .sidebar
            .rows
            .iter()
            .map(|row| {
                let mut ids = Vec::new();
                row.terminals(&mut ids);
                self.browsers.in_order(&mut ids);
                (roots.iter().any(|&id| row.contains(id)), ids)
            })
            .collect();
        let pinned = groups.iter().take_while(|(pin, _)| *pin).count();
        for (at, key) in self.browsers.tabs() {
            let mut ids = vec![key];
            self.browsers.in_order(&mut ids);
            groups.insert(at.clamp(pinned, groups.len()), (false, ids));
        }
        groups
    }

    pub fn detach_browser(&mut self, id: u32) {
        let key = self.browsers.key(id);
        let groups = self.groups();
        let at = groups.iter().position(|(_, ids)| key.is_some_and(|k| ids.contains(&k))).map_or(groups.len(), |i| i + 1);
        self.browsers.detach(id, at);
    }

    pub(super) fn park_reading(&mut self, id: u32, top: Option<u64>) {
        if let Some(top) = top && self.sidebar.contains(id) {
            self.reading.insert(id, top);
        }
    }

    pub(super) fn take_reading(&mut self, id: u32) -> Option<u64> {
        self.reading.remove(&id)
    }

    pub fn ids(&self) -> Vec<u32> {
        let mut ids = Vec::new();
        if self.browsers.is_empty() {
            for row in &self.sidebar.rows {
                row.terminals(&mut ids);
            }
            return self.sidebar.helpers.in_order(ids);
        }
        for (_, group) in self.groups() {
            ids.extend(group);
        }
        let mut ids = self.sidebar.helpers.in_order(ids);
        self.browsers.in_order(&mut ids);
        ids
    }

    /// What the Core told of each Terminal's Agent.
    pub fn heard(&self) -> impl Iterator<Item = Heard<'_>> {
        self.facts.values().map(|facts| Heard { id: facts.id, marks: facts.marks, status: facts.attention_status() })
    }

    /// The user looks at Terminal `id`, or at none: whether that changes
    /// what the Sidebar shows.
    pub fn look(&mut self, id: Option<u32>) -> bool {
        if self.looked == id {
            return false;
        }
        let changed = self
            .looked
            .is_some_and(|old| self.sidebar.unseen.contains(&old))
            || id.is_some_and(|new| self.sidebar.unseen.contains(&new));
        self.looked = id;
        self.lay_out(self.size, self.scale);
        changed
    }

    /// The Terminal the user looks at, if the Core still has it unseen: to
    /// be told it is seen.
    pub fn seen(&self) -> Option<u32> {
        self.looked.filter(|id| self.sidebar.unseen.contains(id))
    }

    /// Whether an Agent waits for the user: unseen, and not looked at now.
    pub fn needs(&self, id: u32) -> bool {
        self.sidebar.unseen.contains(&id) && self.looked != Some(id)
    }

    /// The Terminals whose title, folder or Agent `query` names, best
    /// first, as the switcher lists them.
    pub fn matching(&self, query: &str) -> Vec<u32> {
        let named: Vec<(u32, Cow<'_, str>, &str, &str)> = self
            .ids()
            .into_iter()
            .map(|id| {
                let folder = self.folders.get(&id).map_or("", |(name, _)| name.as_str());
                let agent = if self.browsers.anchor(id).is_some() {
                    "Browser Chromium"
                } else {
                    self.facts.get(&id).map_or("", |facts| facts.app.as_str())
                };
                (id, self.name(id), folder, agent)
            })
            .collect();
        super::switcher::rank(query, named.iter().map(|(id, title, folder, agent)| (*id, title.as_ref(), *folder, *agent)))
    }

    /// Whether Terminal `id`'s row is pinned.
    pub fn pinned(&self, id: u32) -> bool {
        self.sidebar.pinned.contains(&id)
    }

    /// A question, permission or failure can hold up work. Show these
    /// before completion notices, keeping sidebar order within each group.
    pub fn attention(&self) -> Vec<u32> {
        if self.sidebar.unseen.is_empty() {
            return Vec::new();
        }
        let pending: HashSet<_> = self.sidebar.unseen.iter().copied().collect();
        let mut ids: Vec<_> = self
            .ids()
            .into_iter()
            .filter(|id| Some(*id) != self.looked && pending.contains(id))
            .collect();
        ids.sort_by_key(|&id| !self.needs_reply(id));
        ids
    }

    pub fn needs_reply(&self, id: u32) -> bool {
        self.agent(id)
            .is_some_and(|f| f.exited.is_none() && matches!(f.attention_status(), "blocked" | "error"))
    }

    fn unread_button(&self) -> Option<Rect> {
        let card = self.strip?;
        let height = ((size::STRIP_HEAD + size::STRIP_PAD) * self.scale).round() as i32;
        Some(Rect { height, ..card })
    }

    /// How many Agents wait for the user, in the Attention strip.
    pub fn waiting(&self) -> usize {
        self.sidebar.unseen.iter().filter(|&&id| self.looked != Some(id)).count()
    }

    /// The Agent whose entry in the Attention strip is at a pixel.
    pub fn entry_at(&self, x: f64, y: f64) -> Option<u32> {
        if self.in_head(y) || y >= f64::from(self.list_bottom()) {
            return None;
        }
        self.entries.iter().find(|(_, rect)| rect.contains(x, y)).map(|&(id, _)| id)
    }

    /// Looks at a Terminal: the Main area shows its row, at once, and the
    /// Core is to be asked to look at it too.
    pub fn look_at(&mut self, key: u32) {
        let id = if let Some(anchor) = self.browsers.anchor(key) {
            self.browsers.active = Some(anchor);
            self.browsers.host(anchor)
        } else {
            self.browsers.select_terminal(key);
            key
        };
        self.focus = Some(id);
        self.reveal(id);
        if key != id {
            self.reveal(key);
        }
        // The Core tells nothing back of a Terminal it looked at already:
        // what is asked so stays, until something asked after it comes back.
        if self.asked.len() == ASKED {
            self.asked.pop_front();
        }
        self.asked.push_back(id);
        self.lay_out_main();
    }

    /// The Terminals the Main area shows, the focused one's row, and where.
    pub fn panes(&self) -> &[Shown] {
        &self.shown
    }

    pub fn split_ids(&self) -> Vec<u32> {
        let Some(focus) = self.selection() else { return Vec::new() };
        self.groups().into_iter().find(|(_, ids)| ids.contains(&focus)).map(|(_, ids)| ids).unwrap_or_default()
    }

    /// Zooms the focused Pane of a Split to fill the Main area, or puts it
    /// back. Whether the zoom state changed.
    pub fn toggle_zoom(&mut self) -> bool {
        if self.popup().is_some() {
            return false;
        }
        if self.zoomed.take().is_some() {
            self.lay_out_main();
            return true;
        }
        let Some(focus) = self.focus() else { return false };
        let members = self.split_ids();
        if members.len() < 2 {
            return false;
        }
        self.zoomed = Some((focus, members));
        self.lay_out_main();
        true
    }

    /// What to ask the Core to move a divider of the focused Pane toward
    /// `side` by a twentieth of the row or column it divides, as Rex's
    /// Resize Pane moves it 5%; Ghostty's keys. The divider is that of the
    /// innermost row (for left and right) or column (for up and down)
    /// holding the Pane: after the Pane's part, or before it for the last
    /// part, as tmux picks. None if it has none, if it goes no further, or
    /// while a Pane is zoomed and no divider shows.
    pub fn nudge(&self, side: Side) -> Option<Request> {
        let focus = self.focus()?;
        let row = self.sidebar.rows.iter().find(|row| row.contains(focus))?;
        let across = matches!(side, Side::Left | Side::Right);
        let (parts, at) = innermost(row, focus, across)?;
        let before = if at + 1 < parts.len() { at } else { at.checked_sub(1)? };
        let mut ids = Vec::new();
        parts[before].0.terminals(&mut ids);
        let id = *ids.last()?;
        let divider = self.dividers.iter().find(|divider| divider.id == id && divider.across() == across)?;
        let step = (divider.room / 20).max(1);
        divider.by(if matches!(side, Side::Left | Side::Up) { -step } else { step })
    }

    /// The Pane in the focused Split that borders the focused Pane on `side`
    /// and overlaps it most along the shared edge, breaking ties toward the
    /// top or left; none if no Pane borders it on that side.
    pub fn pane_in(&self, side: Side) -> Option<u32> {
        let px = |points: f64| (points * self.scale).round() as i32;
        let focus = self.selection()?;
        let gap = px(size::GUTTER).max(1);
        let (mut parts, mut dividers) = (Vec::new(), Vec::new());
        if self.browsers.slots.is_empty() {
            let row = self.sidebar.rows.iter().find(|row| row.contains(focus))?;
            divide(row, self.main_area(), gap, px(size::LEAST), &mut parts, &mut dividers);
        } else {
            parts.extend(self.shown.iter().map(|s| (s.id, s.part)));
            parts.extend(self.browsers.slots.iter().filter_map(|s| Some((self.browsers.key(s.id)?, s.frame))));
        }
        let &(_, current) = parts.iter().find(|&&(id, _)| id == focus)?;
        parts
            .into_iter()
            .filter(|&(id, _)| id != focus)
            .filter_map(|(id, rect)| {
                let borders = match side {
                    Side::Left => rect.x + rect.width + gap == current.x,
                    Side::Right => current.x + current.width + gap == rect.x,
                    Side::Up => rect.y + rect.height + gap == current.y,
                    Side::Down => current.y + current.height + gap == rect.y,
                };
                if !borders {
                    return None;
                }
                let overlap = match side {
                    Side::Left | Side::Right => (current.y + current.height).min(rect.y + rect.height) - current.y.max(rect.y),
                    Side::Up | Side::Down => (current.x + current.width).min(rect.x + rect.width) - current.x.max(rect.x),
                };
                (overlap > 0).then_some((id, rect, overlap))
            })
            .max_by_key(|&(id, rect, overlap)| (overlap, std::cmp::Reverse(rect.y), std::cmp::Reverse(rect.x), std::cmp::Reverse(id)))
            .map(|(id, _, _)| id)
    }

    /// Lays out the Main area: the focused row, its Panes divided as its
    /// shares say, or the zoomed Pane alone.
    fn lay_out_main(&mut self) {
        let scale = self.scale;
        let px = |points: f64| (points * scale).round() as i32;
        let mut area = self.main_area();
        if let Some(file) = self.file_dock() {
            area.width=file.x-area.x-px(size::GUTTER).max(1);
        }
        self.arrange_tabs(&mut area);
        self.dock_file_tabs();
        let (mut parts, mut dividers) = (Vec::new(), Vec::new());
        let selected = self.focus();
        let focus = selected.map(|id| self.sidebar.helpers.root(id));
        let row = self.sidebar.rows.iter().find(|row| focus.is_some_and(|id| row.contains(id)));
        if let Some((id, members)) = &self.zoomed {
            let mut now = Vec::new();
            if let Some(row) = row {
                row.terminals(&mut now);
            }
            self.browsers.in_order(&mut now);
            if self.browsers.active.is_some() || focus != Some(*id) || now != *members || now.len() < 2 {
                self.zoomed = None;
            }
        }
        if let Some((id, _)) = self.zoomed {
            parts.push((id, area));
        } else if let Some(row) = row {
            divide(row, area, px(size::GUTTER).max(1), px(size::LEAST), &mut parts, &mut dividers);
        }
        if let Some(id) = selected.filter(|id| Some(*id) != focus) {
            let owner = parts.iter().find(|(pane, _)| Some(*pane) == focus).map_or(area, |(_, rect)| *rect);
            parts.push((id, self.popup_rect(owner)));
        }
        self.browsers.slots.clear();
        if self.browsers.standalone(area, self.scale, px(size::GUTTER).max(1)) {
            parts.clear();
            dividers.clear();
        }
        for (id, rect) in &mut parts {
            if self.zoomed.is_none() && (selected == focus || selected == Some(*id)) {
                self.browsers.split(*id, rect, self.scale, px(size::GUTTER).max(1));
            }
        }
        self.shown = parts
            .into_iter()
            .map(|(id, rect)| {
                let header = Rect { height: px(size::HEADER).min(rect.height), ..rect };
                let (x, y) = (rect.x + px(size::MAIN_X), rect.y + header.height + px(size::MAIN_TOP));
                let footer = self.conversation_footer(id, rect).map_or(0, |r| r.height);
                let room = Rect {
                    x,
                    y,
                    width: (rect.x + rect.width - px(size::MAIN_X) - x).max(1),
                    height: (rect.y + rect.height - px(size::MAIN_BOTTOM) - y - footer).max(1),
                };
                Shown { id, header, room, part: rect }
            })
            .collect();
        self.dividers = dividers;
        self.per_pane_tabs();
    }

    /// Lays the rows out for a window `size` pixels, `scale` pixels to a
    /// point.
    pub fn lay_out(&mut self, size: (usize, usize), scale: f64) {
        // Keep the current job in view as the window shrinks. Scrolling
        // away from it deliberately should not snap the list back.
        if self.reveal.is_none()
            && self.drag.is_none()
            && (self.size.1 != size.1 || self.scale != scale)
            && let Some(id) = self.focus()
            && self.lines.iter().any(|line| {
                line.id == id && line.rect.y < self.list_bottom() && line.rect.y + line.rect.height > self.list_top()
            })
        {
            self.reveal = Some(id);
        }
        // At another scale, what was measured in pixels is measured anew.
        if scale != self.scale {
            self.folders.clear();
            self.names.clear();
            self.said = activity::Widths::default();
            self.measured = false;
            self.words = [0; 5];
        }
        (self.size, self.scale) = (size, scale);
        self.places.clear();
        if let Some(id) = self.focus() {
            self.projects.remember(id);
        }
        // Put away, the Sidebar lays out no row, which no click finds then.
        if self.shelved() {
            (self.strip, self.entries, self.lines, self.slots, self.rule, self.room) = (None, Vec::new(), Vec::new(), Vec::new(), None, None);
            self.lay_out_main();
            return;
        }
        let px = |points: f64| (points * scale).round() as i32;
        let (mut lines, mut slots, mut rule, mut room) = (Vec::new(), Vec::new(), None, None);
        let left = self.rail_width() + px(size::PAD);
        let width = self.side() - px(size::PAD) - left;
        let side = self.side();
        let mut y = self.machines.begin(side, size.1 as i32, scale);
        let folded = self.machines.folded();
        if self.project_mode() {
            self.strip = None;
            self.entries.clear();
            self.rule = None;
            self.room = None;
            self.slots.clear();
            self.lines.clear();
            if !folded {
                y = self.project_list(Rect { x: left, y, width, height: 0 });
            }
            let bottom = self.machines.end(y, side, scale);
            self.position_list(bottom);
            self.lay_out_main();
            return;
        }
        // Leave room for the actual terminals, even with a full backlog.
        let (mut strip, mut entries) = (None, Vec::new());
        let waiting = if folded || self.section == Some(Tool::Agents) { Vec::new() } else { self.attention() };
        if !waiting.is_empty() {
            let top = y;
            let limit = if size.1 < px(272.) as usize {
                1
            } else if size.1 < px(440.) as usize {
                2
            } else {
                3
            };
            y += px(size::STRIP_PAD) + px(size::STRIP_HEAD);
            for id in waiting.into_iter().take(limit) {
                entries.push((id, Rect { x: left + px(size::STRIP_PAD), y, width: width - 2 * px(size::STRIP_PAD), height: px(size::ENTRY) }));
                y += px(size::ENTRY);
            }
            y += px(size::STRIP_PAD);
            strip = Some(Rect { x: left, y: top, width, height: y - top });
            y += px(size::STRIP_GAP);
        }
        // Reorder rows within the list. When the strip changes height,
        // move the entire list and its hit areas as one unit.
        if self.strip.map(|r| r.height) != strip.map(|r| r.height) {
            self.drawn.clear();
        }
        (self.strip, self.entries) = (strip, entries);
        // A Terminal dragged leaves its row, and room is left where it would
        // go: none over a Pane, which it would join.
        let dragged = self.drag.map(|drag| drag.id);
        let wanted = self.drag.and_then(|drag| match drag.drop {
            Some(Drop::Row { at }) => Some((at as usize - 1, drag)),
            Some(Drop::Pane { .. }) => None,
            None => drag.home.map(|home| (home, drag)),
        });
        let mut rows = if folded { Vec::new() } else { self.groups() };
        for (_, ids) in &mut rows {
            ids.retain(|&id| Some(id) != dragged);
        }
        rows.retain(|(_, ids)| !ids.is_empty());
        // How far the room has moved the rows after it down.
        let mut shift = 0;
        let gap = px(size::ROW_GAP);
        let leave_room = |y: &mut i32, shift: &mut i32, room: &mut Option<Rect>, drag: &Drag| {
            *room = Some(Rect { x: left, y: *y, width, height: drag.size.1 });
            *y += drag.size.1 + gap;
            *shift += drag.size.1 + gap;
        };
        let mut last_pinned = None;
        for k in 0..=rows.len() {
            let here = rows.get(k);
            let wanted_here = wanted.filter(|&(slot, _)| slot == k).map(|(_, drag)| drag);
            // Room for a pinned row is left above the rule, for another below.
            if let Some(drag) = wanted_here.filter(|drag| drag.pinned) {
                leave_room(&mut y, &mut shift, &mut room, &drag);
            }
            if last_pinned == Some(true) && here.is_some_and(|row| !row.0) {
                rule = Some(Rect { x: left + px(10.0), y: y + px(6.0) - gap, width: width - px(20.0), height: px(1.0).max(1) });
                y += px(size::RULE) - gap;
            }
            if let Some(drag) = wanted_here.filter(|drag| !drag.pinned) {
                leave_room(&mut y, &mut shift, &mut room, &drag);
            }
            let Some((row_pinned, ids)) = here else { break };
            // A Split's rows lie in a box they share, a little in from its
            // edges.
            let split = ids.len() > 1;
            if split {
                y += px(size::GROUP_GAP + size::GROUP);
            }
            let top = y;
            let (x, w) = if split { (left + px(size::GROUP), width - 2 * px(size::GROUP)) } else { (left, width) };
            for &id in ids {
                let expanded = |id| !self.folded.contains(&id) && Some(id) != dragged;
                let branch = self.sidebar.helpers.branch(id, expanded).filter(|&(child, _)| Some(child) != dragged);
                let nested = branch.flat_map(|(child, depth)| {
                    let mut ids = vec![child];
                    self.browsers.in_order(&mut ids);
                    ids.into_iter().filter(move |&id| Some(id) != dragged).map(move |id| (id, depth))
                });
                for (id, depth) in std::iter::once((id, 0)).chain(nested) {
                    let height = px(if self.message(id).is_empty() { size::ROW } else { size::ROW_TALL });
                    let inset = if depth == 0 && self.children(id).is_empty() { 0 } else { px(18.0 + 16.0 * depth.min(5) as f64) };
                    let rect = Rect { x: x + inset, y, width: w - inset, height };
                    lines.push(Line { id, rect, split: split.then_some(k), depth });
                    y += height + gap;
                }
            }
            slots.push((f64::from(top + y - gap) / 2.0 - f64::from(shift), *row_pinned));
            if split {
                y += px(size::GROUP + size::GROUP_GAP);
            }
            last_pinned = Some(*row_pinned);
        }
        (self.lines, self.slots, self.rule, self.room) = (lines, slots, rule, room);
        let bottom = self.machines.end(y, side, scale);
        self.position_list(bottom);
        self.lay_out_main();
    }

    /// Moves each row a step nearer where it is laid out, for a frame drawn
    /// `now`: whether any is still on its way.
    pub fn glide(&mut self, now: Instant) -> bool {
        let step = self.glided.map_or(1.0 / 120.0, |then| now.saturating_duration_since(then).as_secs_f64()).min(1.0 / 30.0);
        let pull = 1.0 - (-step / GLIDE).exp();
        if self.drawn.len() > self.lines.len() {
            let ids: HashSet<_> = self.lines.iter().map(|line| line.id).collect();
            self.drawn.retain(|id, _| ids.contains(id));
        }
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

    /// A Terminal's icon, and its color: a working Agent's arc turning,
    /// another Agent's star, any other program's prompt.
    fn icon(&self, id: u32, theme: &Theme) -> (Icon, Rgb) {
        activity::status_icon(self.status(id), self.guessed(id), self.browsers.anchor(id).is_some(), self.spin, theme)
    }

    /// What a Terminal's row shows, drawn at `rect` over `under`: over the
    /// row keys go to, a fill; its icon on a square, its Agent's Status on
    /// the square's corner; its title and folder, and what its Agent says.
    fn row<'a>(&'a self, id: u32, rect: Rect, under: Rgb, theme: &Theme, marks: &mut Vec<Mark<'a>>) {
        let pointed = self.pointed_row().is_some_and(|line| line.id == id);
        let px = |points: f64| (points * self.scale).round() as i32;
        let chrome = &theme.chrome;
        let mut under = under;
        if self.selection() == Some(id) {
            if chrome.focus_shadow[3] > 0 {
                let (width, height) = (rect.width.max(0) as u16, rect.height.max(0) as u16);
                marks.push(Mark::Shadow { x: rect.x, y: rect.y + px(1.0), width, height, radius: px(size::ROW_RADIUS) as u16, soft: px(3.0) as u16, color: chrome.focus_shadow });
            }
            under = self.fill_row(rect, chrome.focus, under, marks);
        } else if pointed {
            under = self.fill_row(rect, chrome.group, under, marks);
        }
        self.face(id, rect, true, pointed, under, theme, marks);
    }

    /// A Terminal's row as the switcher lists it on its card, drawn at
    /// `rect` over `under`, with no message: when `chosen`, filled with a
    /// touch of the label's color, which shows on a card in every theme.
    pub fn choice<'a>(&'a self, id: u32, rect: Rect, chosen: bool, under: Rgb, theme: &Theme, marks: &mut Vec<Mark<'a>>) {
        let [r, g, b] = theme.chrome.label;
        let under = if chosen { self.fill_row(rect, [r, g, b, 0x14], under, marks) } else { under };
        self.face(id, rect, false, false, under, theme, marks);
    }

    /// Fills a row drawn at `rect` with `color`: what it then lies on.
    fn fill_row(&self, rect: Rect, color: Rgba, under: Rgb, marks: &mut Vec<Mark<'_>>) -> Rgb {
        let radius = (size::ROW_RADIUS * self.scale).round() as u16;
        marks.push(Mark::Rect { x: rect.x, y: rect.y, width: rect.width.max(0) as u16, height: rect.height.max(0) as u16, radius, color });
        blend(under, color)
    }

    /// What a row shows, at `rect` over `under`: its icon on a square,
    /// its Agent's Status on the square's corner; its title and folder, or
    /// the button that closes it if `pointed`; and, if `told`, what its
    /// Agent says.
    #[allow(clippy::too_many_arguments)]
    fn face<'a>(&'a self, id: u32, rect: Rect, told: bool, pointed: bool, under: Rgb, theme: &Theme, marks: &mut Vec<Mark<'a>>) {
        let px = |points: f64| (points * self.scale).round() as i32;
        let chrome = &theme.chrome;
        let filled = |rect: Rect, radius: f64, color: Rgba| Mark::Rect { x: rect.x, y: rect.y, width: rect.width.max(0) as u16, height: rect.height.max(0) as u16, radius: px(radius) as u16, color };
        let tile = self.tile(rect);
        if self.agent(id).is_some() {
            marks.push(filled(tile, size::TILE_RADIUS, chrome.tile));
        }
        // This row already has a colored status badge. Keep the glyph
        // neutral so the dotted outline remains distinct from a report.
        let (icon, [r, g, b]) = if self.status(id).is_some() && !self.working(id) && self.browsers.anchor(id).is_none() {
            (Icon::Agent, chrome.secondary)
        } else {
            self.icon(id, theme)
        };
        let (width, height) = icons::size(icon);
        marks.push(Mark::Icon { icon, x: tile.x + (tile.width - px(width)) / 2, y: tile.y + (tile.height - px(height)) / 2, color: [r, g, b, 255] });
        // The Agent's Status, unless its arc shows it: a dot on the
        // square's corner in a ring of what the row lies on, tinted with
        // the Status's color while the Agent waits for the user.
        let unseen = self.needs(id);
        if let Some(status) = self.status(id).filter(|_| !self.working(id)) {
            let (rgb @ [r, g, b], guessed) = (chrome.status[status], self.guessed(id));
            let (dot, ring) = (self.badge(rect), px(size::DOT_RING));
            let around = Rect { x: dot.x - ring, y: dot.y - ring, width: dot.width + 2 * ring, height: dot.height + 2 * ring };
            let [r, g, b] = if unseen && !guessed { blend(under, [r, g, b, 0x66]) } else { under };
            marks.push(Mark::Rect { x: around.x, y: around.y, width: around.width as u16, height: around.height as u16, radius: (around.width / 2) as u16, color: [r, g, b, 255] });
            status_dot(dot, rgb, guessed, self.scale, marks);
        }
        let text_x = self.text_x(rect);
        let room = (rect.x + rect.width - px(size::ROW_X + 4.0) - text_x).max(0) as u16;
        let base = rect.y + if told { self.title_base(id) } else { px(size::ROW / 2.0 + 4.5) };
        // The folder, at the title's end: the title is cut short before it.
        // Under the pointer, the button that closes the Terminal takes its
        // place.
        let title_room = match self.folder(id, rect) {
            _ if pointed => {
                let at = self.row_close(id, rect);
                self.button_mark(Button::RowClose(id), at, theme, marks);
                (at.x - px(size::FOLDER_GAP) - text_x).max(0) as u16
            }
            Some((at, name)) => {
                marks.push(Mark::Label { text: Cow::Borrowed(name), style: Style::Note, x: at.x, y: base, width: at.width.max(0) as u16, align: Align::End, color: chrome.secondary });
                (at.x - px(size::FOLDER_GAP) - text_x).max(0) as u16
            }
            None => room,
        };
        let (text, color) = match self.browsers.activity(id) {
            Some(who) => (Cow::Owned(format!("{who} · {}", self.name(id))), chrome.status[1]),
            None => (self.pane_title(id), chrome.label),
        };
        marks.push(Mark::Label { text, style: Style::Title, x: text_x, y: base, width: title_room, align: Align::Start, color });
        let message = if told { self.row_subtitle(id) } else { "" };
        if !message.is_empty() {
            let color = if unseen { chrome.label } else { chrome.secondary };
            marks.push(Mark::Label { text: Cow::Borrowed(message), style: Style::Message, x: text_x, y: rect.y + px(size::MESSAGE_BASE), width: room, align: Align::Start, color });
        }
    }

    /// The attention strip previews the next few agents. Its heading
    /// opens the complete list without changing the current terminal.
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
        let count = self.waiting();
        let x = card.x + px(size::STRIP_PAD + size::ENTRY_X);
        let room = (card.width - 2 * px(size::STRIP_PAD + size::ENTRY_X)).max(0);
        let y = card.y + px(size::STRIP_PAD + size::STRIP_HEAD_BASE);
        let action = px(54.).min(room);
        let heading = if room >= px(162.) {
            format!("Attention · {count}")
        } else {
            format!("{count} unread")
        };
        let over = self
            .pointer
            .is_some_and(|(x, y)| self.button_at(x, y) == Some(Button::Unread));
        let link = if over {
            chrome.label
        } else {
            theme.status_label("working")
        };
        marks.push(Mark::Label {
            text: Cow::Owned(heading),
            style: Style::Caption,
            x,
            y,
            width: (room - action) as u16,
            align: Align::Start,
            color: chrome.secondary,
        });
        marks.push(Mark::Label {
            text: Cow::Borrowed("View all"),
            style: Style::Caption,
            x: x + room - action,
            y,
            width: action as u16,
            align: Align::End,
            color: link,
        });
        for &(id, entry) in &self.entries {
            let x = entry.x + px(size::ENTRY_X);
            let side = px(size::ENTRY_DOT);
            let status = self.status(id);
            if let Some(status) = status {
                let dot = Rect { x, y: entry.y + (entry.height - side) / 2, width: side, height: side };
                status_dot(dot, chrome.status[status], self.guessed(id), self.scale, marks);
            }
            let text_x = x + side + px(8.0);
            let end = entry.x + entry.width - px(size::ENTRY_X - 4.0);
            let baseline = entry.y + px(size::ENTRY_BASE);
            let mut name_end = end;
            if let (Some(facts), Some(status)) = (self.agent(id), status) {
                let [r, g, b] = chrome.status[status];
                let label = if facts.questions > 0 && facts.attention_kind() == "question" { "Reply" } else { STATUS_LABELS[status] };
                let word = if self.words[status] > 0 {
                    self.words[status]
                } else {
                    px(48.0)
                };
                let height = px(size::PILL);
                let pill = Rect { x: end - word - 2 * px(size::PILL_X), y: entry.y + (entry.height - height) / 2, width: word + 2 * px(size::PILL_X), height };
                marks.push(filled(pill, size::PILL / 2.0, [r, g, b, 0x19]));
                marks.push(Mark::Label {
                    text: Cow::Borrowed(label),
                    style: Style::Note,
                    x: pill.x,
                    y: pill.y + px(size::PILL / 2.0 + 4.0),
                    width: pill.width.max(0) as u16,
                    align: Align::Center,
                    color: theme.status_label(facts.attention_status()),
                });
                name_end = pill.x - px(8.0);
            }
            marks.push(Mark::Label { text: self.name(id), style: Style::Entry, x: text_x, y: baseline, width: (name_end - text_x).max(0) as u16, align: Align::Start, color: chrome.label });
        }
    }

    /// A Terminal's card in the Main area, and the header at its top: its
    /// icon, its name, and at its end, its folder; then the card's
    /// buttons, if keys go to it.
    fn card<'a>(&'a self, shown: &Shown, theme: &Theme, marks: &mut Vec<Mark<'a>>) {
        let px = |points: f64| (points * self.scale).round() as i32;
        let chrome = &theme.chrome;
        card_face(shown.part, self.scale, theme, marks);
        self.draw_footer(shown, theme, marks);
        let header = shown.header;
        // Keep the key target visible even when a program hides its cursor.
        if self.shown.len() > 1 && self.selection() == Some(shown.id)
            && header.height >= px(20.) && header.width >= px(24.)
        {
            let [r, g, b] = theme.accent();
            let cue = Rect {
                x: header.x + px(4.),
                y: header.y + (header.height - px(16.)) / 2,
                width: px(2.).max(1),
                height: px(16.),
            };
            marks.push(super::card::filled(cue, 1., self.scale, [r, g, b, 255]));
        }
        if self.tab_header(shown) {
            return;
        }
        if !self.conversation(shown.id) && header.height >= px(size::HEADER) {
            let rule = Rect {x:header.x+px(12.),y:header.y+header.height,width:header.width-px(24.),height:px(0.5).max(1)};
            marks.push(super::card::filled(rule,0.,self.scale,chrome.rule));
        }
        let (icon, [r, g, b]) = self.icon(shown.id, theme);
        let (x, height) = (header.x + px(size::HEADER_X), icons::size(icon).1);
        marks.push(Mark::Icon { icon, x, y: header.y + (header.height - px(height)) / 2, color: [r, g, b, 255] });
        let text_x = self.header_text_x(header);
        let buttons = self.card_buttons(shown);
        let mut end = match buttons.last() {
            Some((_, first)) => first.x - px(size::FOLDER_GAP),
            None => header.x + header.width - px(size::HEADER_X),
        };
        for (button, rect) in self.chips(shown, &buttons) {
            self.draw_chip(button, rect, theme, marks);
            end = rect.x - px(size::FOLDER_GAP);
        }
        // Another card's, under the pointer, are drawn over its fading.
        if self.selection() == Some(shown.id) {
            for (button, at) in buttons {
                self.button_mark(button, at, theme, marks);
            }
        }
        let base = header.y + px(size::HEADER_BASE);
        let name_end = if let Some((button, rect)) = self.header_workspace(shown, end) {
            self.button_mark(button, rect, theme, marks);
            rect.x - px(size::FOLDER_GAP)
        } else { end };
        marks.push(Mark::Label { text: self.pane_title(shown.id), style: Style::Heading, x: text_x, y: base, width: (name_end - text_x).max(0) as u16, align: Align::Start, color: chrome.label });
    }

    /// The pane whose row is at a pixel of the window.
    pub fn hit(&self, x: f64, y: f64) -> Option<u32> {
        if self.in_head(y) || y >= f64::from(self.list_bottom()) {
            return None;
        }
        if self.project_mode() {
            return self.project_terminal_at(x, y);
        }
        self.lines.iter().find(|line| line.rect.contains(x, y)).map(|line| line.id)
    }

    /// Whether a pixel of the window is the Sidebar's.
    pub fn owns(&self, x: f64) -> bool {
        !self.shelved() && x < f64::from(self.side())
    }

    pub(super) fn native_chat(&self, id: u32) -> bool {
        self.conversation(id) && !self.console_chats.contains(&id)
    }

    pub fn conversation(&self, id: u32) -> bool {
        self.facts.get(&id).is_some_and(|f| f.conversation)
    }

    /// Match automatic titles within a workspace and within a split,
    /// including before the project list arrives. Moving focus or
    /// zooming must not change the numbering.
    fn number_matching_panes(&mut self) {
        self.numbered.clear();
        let mut members = Vec::new();
        let mut seen = HashMap::new();
        let mut tabs = HashMap::new();
        for row in &self.sidebar.rows {
            row.terminals(&mut members);
            seen.clear();
            for id in members.drain(..) {
                let Some(f) = self.facts.get(&id) else { continue };
                if f.conversation || !f.name.is_empty() {
                    continue;
                }
                let title = if f.title.is_empty() { &f.program } else { &f.title };
                if title.is_empty() {
                    continue;
                }
                if let Some(other) = seen.insert(title, id) {
                    self.numbered.extend([id, other]);
                }
                if let Some(ws) = self.projects.workspace_index(id)
                    && let Some(other) = tabs.insert((ws, title), id)
                {
                    self.numbered.extend([id, other]);
                }
            }
        }
    }

    /// Put the distinguishing number first so narrow headers can show it.
    fn pane_title(&self, id: u32) -> Cow<'_, str> {
        let name = self.name(id);
        if self.numbered.contains(&id) {
            Cow::Owned(format!("#{id} {name}"))
        } else {
            name
        }
    }

    /// What a Terminal is called: the name the user gave it, else the title
    /// its program set, else the program's name.
    pub fn name(&self, id: u32) -> Cow<'_, str> {
        if let Some(title) = self.browsers.title(id) {
            return Cow::Borrowed(title);
        }
        match self.facts.get(&id) {
            Some(facts) if !facts.name.is_empty() => Cow::Borrowed(&facts.name),
            _ => self.untitled(id),
        }
    }

    /// What a Terminal is called once its name is taken back: the title its
    /// program set, else the program's name.
    pub fn untitled(&self, id: u32) -> Cow<'_, str> {
        match self.facts.get(&id) {
            Some(facts) if facts.conversation && let Some(title) = self.chat_titles.get(&id) => Cow::Borrowed(title),
            Some(facts) if facts.conversation && let Some((title, _)) = crate::consult::Mode::split(&facts.title) => Cow::Borrowed(title),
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
    pub fn message(&self, id: u32) -> &str {
        self.agent(id).map_or("", |facts| match (facts.attention_kind(), facts.questions) {
            ("question", 1) => "There’s a question for you",
            ("question", 2..) => "There are questions for you",
            _ => &facts.message,
        })
    }

    /// The Alert sound of Terminal `id`'s current Status, if it needs the user.
    pub fn alert_sound(&self, id: u32) -> Option<super::alerts::Sound> {
        self.agent(id).and_then(|facts| super::alerts::Sound::of(facts.attention_status()))
    }

    /// An Agent's Status, as an index into the theme's colors.
    fn status(&self, id: u32) -> Option<usize> {
        let facts = self.agent(id)?;
        STATUSES.iter().position(|&s| s == facts.attention_status())
    }

    /// What the window draws under its Terminals, on its own color, which
    /// the window is cleared to: the Sidebar, and the cards the Main area
    /// shows them on.
    pub fn marks(&self, theme: &Theme) -> Vec<Mark<'_>> {
        let px = |points: f64| (points * self.scale).round() as i32;
        let chrome = &theme.chrome;
        let mut marks = Vec::new();
        let rect = |rect: Rect, radius: f64, color: Rgba| Mark::Rect { x: rect.x, y: rect.y, width: rect.width.max(0) as u16, height: rect.height.max(0) as u16, radius: px(radius) as u16, color };
        if let Some(rule) = self.rule {
            marks.push(rect(rule, 0.0, chrome.rule));
        }
        self.strip_marks(theme, &mut marks);
        // The box a Split's rows share, where they are drawn.
        let mut i = 0;
        while i < self.lines.len() {
            let Some(split) = self.lines[i].split else {
                i += 1;
                continue;
            };
            let rows: Vec<Rect> = self.lines[i..].iter().take_while(|line| line.split == Some(split)).map(|line| self.drawn(line)).collect();
            i += rows.len();
            let (first, last) = (rows[0], rows[rows.len() - 1]);
            let reach = px(size::GROUP);
            let group = Rect {
                x: self.rail_width() + px(size::PAD),
                y: first.y - reach,
                width: self.side() - self.rail_width() - 2 * px(size::PAD),
                height: last.y + last.height - first.y + 2 * reach,
            };
            marks.push(rect(group, size::GROUP_RADIUS, chrome.group));
        }
        if self.project_mode() {
            self.project_marks(theme, &mut marks);
        } else {
        let grouped = blend(chrome.window, chrome.group);
        self.tree_marks(theme, &mut marks);
        for line in &self.lines {
            let at = self.drawn(line);
            if at.y < self.size.1 as i32 && at.y + at.height > self.list_top() {
                self.row(line.id, at, if line.split.is_some() { grouped } else { chrome.window }, theme, &mut marks);
            }
        }
        }
        if !self.shelved() {
            self.machine_marks(theme, &mut marks);
        }
        if !self.shelved() && self.scroll > 0.0 {
            let [r, g, b] = chrome.window;
            marks.push(rect(Rect { x: 0, y: 0, width: self.side(), height: self.list_top() }, 0.0, [r, g, b, 255]));
        }
        if !self.shelved() {
            self.navigation_marks(theme, &mut marks);
        }
        if cfg!(target_os = "linux") && !self.shelved() {
            marks.push(Mark::Label { text: Cow::Borrowed("Moonship"), style: Style::Heading,
                x: px(16.), y: px(self.button_line() + 4.5), width: (self.side() - px(135.)).max(0) as u16, align: Align::Start, color: chrome.label });
        }
        for (button, at) in self.compact_actions() {
            self.button_mark(button, at, theme, &mut marks);
        }
        for button in self.head_buttons() {
            self.button_mark(button, self.button(button), theme, &mut marks);
        }
        for shown in &self.shown {
            if self.parent(shown.id).is_none() {
                self.card(shown, theme, &mut marks);
            }
        }
        self.tab_marks(theme, &mut marks);
        if let Some(panel) = self.file_dock() {
            card_face(panel, self.scale, theme, &mut marks);
            if let Some(grip)=self.file_divider() {
                let over=self.pointer.is_some_and(|(x,y)|grip.contains(x,y));
                let [r,g,b]=if over {theme.accent()} else {chrome.secondary};
                let handle=Rect{x:grip.x+(grip.width-px(3.))/2,y:grip.y+(grip.height-px(34.))/2,width:px(3.),height:px(34.)};
                marks.push(rect(handle,1.5,[r,g,b,if over {255} else {120}]));
            }
        }
        self.draw_documents(&mut super::card::Paint{marks:&mut marks,scale:self.scale},theme);
        for divider in &self.dividers {
            let d = divider.rect;
            let pointed = self.pointer.is_some_and(|(x,y)| d.contains(x,y));
            let [r,g,b] = if pointed { chrome.status[1] } else { chrome.secondary };
            let (bar, length) = (px(3.0), px(34.0));
            let (width, height) = if divider.across() { (bar, length.min(d.height)) } else { (length.min(d.width), bar) };
            let handle = Rect { x: d.x + (d.width-width)/2, y: d.y + (d.height-height)/2, width, height };
            marks.push(rect(handle, 1.5, [r,g,b,if pointed { 255 } else { 105 }]));
        }
        for slot in &self.browsers.slots {
            card_face(slot.frame, self.scale, theme, &mut marks);
            if !slot.zoom {
                let pointed = self.pointer.is_some_and(|(x,y)| slot.divider.contains(x,y));
                let [r,g,b] = if pointed { chrome.status[1] } else { chrome.secondary };
                marks.push(rect(slot.grip(self.scale), 1.5, [r,g,b,if pointed { 255 } else { 118 }]));
            }
        }
        // With no Terminal to show, the Main area is an empty card.
        if self.shown.is_empty() && self.browsers.slots.is_empty() {
            card_face(self.main_area(), self.scale, theme, &mut marks);
        }
        marks
    }

    /// What is drawn over the Terminals: the Panes keys do not go to,
    /// faded toward the window; and a Terminal being dragged, where it would
    /// go and its row under the pointer.
    fn above_panes(&self, theme: &Theme) -> Vec<Mark<'_>> {
        let px = |points: f64| (points * self.scale).round() as i32;
        let focus = self.selection();
        let [r, g, b] = theme.chrome.window;
        let mut marks: Vec<Mark<'_>> = self
            .shown
            .iter()
            .filter(|shown| self.shown.len() + self.browsers.slots.len() > 1 && focus != Some(shown.id))
            .map(|shown| {
                let part = shown.part;
                Mark::Rect { x: part.x, y: part.y, width: part.width.max(0) as u16, height: part.height.max(0) as u16, radius: px(size::CARD_RADIUS) as u16, color: [r, g, b, theme.chrome.dim] }
            })
            .collect();
        // The buttons of a card keys do not go to, under the pointer: over
        // its fading, as clear as the focused card's.
        if let Some(shown) = self.shown.iter().find(|shown| focus != Some(shown.id) && self.pointed_card() == Some(shown.id)) {
            for (button, at) in self.card_buttons(shown) {
                self.button_mark(button, at, theme, &mut marks);
            }
        }
        marks
    }

    pub fn over(&self, theme: &Theme) -> Vec<Mark<'_>> {
        let px = |points: f64| (points * self.scale).round() as i32;
        let mut marks = if self.popup().is_some() { Vec::new() } else { self.above_panes(theme) };
        if let Some(drag) = self.drag {
            if let Some(Drop::Pane { zone, .. }) = drag.drop {
                let [r, g, b] = theme.cursor;
                marks.push(Mark::Rect { x: zone.x, y: zone.y, width: zone.width.max(0) as u16, height: zone.height.max(0) as u16, radius: px(8.0) as u16, color: [r, g, b, 0x33] });
            }
            if let Some((_,line)) = self.tab_slot(&drag,drag.at) {
                let [r,g,b]=theme.cursor;
                marks.push(Mark::Rect {x:line.x,y:line.y,width:line.width as u16,height:line.height as u16,radius:0,color:[r,g,b,255]});
                return marks;
            }
            // The row taken up, under the pointer, casting a shadow.
            let rect = Rect { x: (drag.at.0 - drag.grab.0).round() as i32, y: (drag.at.1 - drag.grab.1).round() as i32, width: drag.size.0, height: drag.size.1 };
            let (width, height, radius) = (rect.width.max(0) as u16, rect.height.max(0) as u16, px(size::ROW_RADIUS) as u16);
            marks.push(Mark::Shadow { x: rect.x, y: rect.y + px(6.0), width, height, radius, soft: px(14.0) as u16, color: theme.chrome.shadow });
            let [r, g, b] = theme.chrome.lifted;
            marks.push(Mark::Rect { x: rect.x, y: rect.y, width, height, radius, color: [r, g, b, 255] });
            self.row(drag.id, rect, theme.chrome.lifted, theme, &mut marks);
        }
        marks
    }

    /// Where each row is drawn, a line each: `row <id> <x> <y> <width>
    /// <height>`, in pixels.
    pub fn describe(&self) -> String {
        // `strip <id> ...`: the entry in the Attention strip that points to
        // Terminal <id>.
        let mut text: String = self
            .entries
            .iter()
            .map(|(id, rect)| format!("strip {id} {rect}\n"))
            .collect();
        if let Some(button) = self.unread_button() {
            text += &format!("button unread {button}\n");
        }
        if !self.shelved() {
            if let Some(rail) = self.rail() {
                text += &format!("rail left {rail}\n");
            }
            if let Some(panel) = self.inspector() {
                text += &format!("inspector right {panel}\n");
            }
            if let Some(status) = self.status_bar() {
                text += &format!("status-bar window {status}\n");
            }
            self.machines.describe(&mut text);
            self.describe_projects(&mut text);
            for (button, rect) in self.navigation() {
                text += &format!("button {} {rect}\n", button.name());
            }
        }
        // `button <name> ...`: a button at the head.
        for (button, at) in self.compact_actions() {
            text += &format!("button {} {at}\n", button.name());
            if button == Button::Terminals {
                text += &format!("bar-info place {at} {}\n", self.place(at.width));
            }
        }
        for button in self.head_buttons() {
            text += &format!("button {} {}\n", button.name(), self.button(button));
        }
        if let Some(slot) = self.version_slot() {
            if let Some((stage, ..)) = &self.update {
                text += &format!("update {stage} {slot}\n");
            } else {
                let state = if self.machines.unread { "unread" } else { "read" };
                text += &format!("whats-new {state} {slot} {}\n", env!("CARGO_PKG_VERSION"));
            }
        }
        // `edge sidebar ...`: the Sidebar's edge, dragged to make it wider
        // or narrower.
        if let Some(edge) = self.edge() {
            text += &format!("edge sidebar {edge}\n");
        }
        for line in &self.lines {
            if let Some(id) = self.browsers.anchor(line.id) {
                text += &format!("browser-row {id} {} {}\n", line.rect, self.name(line.id));
                if let Some(who) = self.browsers.activity(line.id) {
                    text += &format!("browser-activity {id} {who}\n");
                }
            } else {
                text += &format!("row {} {}\n", line.id, line.rect);
            }
        }
        self.describe_tabs(&mut text);
        if let Some(context) = self.status_line() {
            context.describe(&mut text);
        }
        if let Some(id) = self.browsers.active {
            text += &format!("browser-focus {id}\n");
        }
        for line in &self.lines {
            if let Some(rect) = self.fold_rect(line) {
                text += &format!("button {} {rect}\n", Button::Fold(line.id).name());
            }
        }
        if let Some(shown) = self.popup() {
            text += &format!("popup {} {}\n", shown.id, shown.part);
        }
        // `folder <id> ... <name>`: what a row calls its Terminal's folder,
        // unless the pointer is over it.
        let pointed = self.pointed_row().map(|line| line.id);
        for line in self.lines.iter().filter(|line| Some(line.id) != pointed) {
            if let Some((at, name)) = self.folder(line.id, line.rect) {
                text += &format!("folder {} {at} {name}\n", line.id);
            }
        }
        // `spinner <id> ... <step>`: a working Agent's arc, at a step of
        // its turn; `status <id> ... <status>`: another's dot.
        for line in &self.lines {
            match self.status(line.id) {
                Some(_) if self.working(line.id) => text += &format!("spinner {} {} {}\n", line.id, self.spinner(line.rect), self.spin),
                Some(status) => text += &format!("status {} {} {}\n", line.id, self.badge(line.rect), STATUSES[status]),
                None => {}
            }
        }
        for shown in &self.shown {
            text += &format!("header {} {}\n", shown.id, shown.header);
        }
        for slot in &self.browsers.slots {
            text += &format!("browser-pane {} {}\n", slot.id, slot.frame);
            let header = slot.header(self.scale);
            text += &format!("browser-header {} {header}\n", slot.id);
            if !slot.zoom {
                text += &format!("browser-divider {} {}\n", slot.id, slot.divider);
            }
        }
        // `button <id>.<name> ...`: a button the header of Terminal <id>'s
        // card shows: right, below or close.
        for (button, rect) in self.card_buttons_shown() {
            text += &format!("button {} {rect}\n", button.name());
        }
        // `button <id>.row-close ...`: the row under the pointer's.
        if let Some(line) = self.pointed_row() {
            text += &format!("button {} {}\n", Button::RowClose(line.id).name(), self.row_close(line.id, line.rect));
        }
        // `divider <id>.<side> ...`: on that side of the part Terminal <id>
        // ends.
        for divider in &self.dividers {
            text += &format!("divider {}.{} {}\n", divider.id, side_name(divider.side), divider.rect);
        }
        // Where a Terminal being dragged would go: `drop <position> ...`.
        match self.drag.and_then(|drag| drag.drop) {
            Some(Drop::Row { at }) => {
                let line = self.drag.and_then(|drag| self.tab_slot(&drag, drag.at)).map(|(_, r)| r);
                text += &format!("drop {at} {}\n", line.or(self.room).unwrap_or_default());
            }
            // Beside a Pane: `drop <id>.<side> ...`.
            Some(Drop::Pane { target, side, zone }) => text += &format!("drop {target}.{} {zone}\n", side_name(side)),
            None => {}
        }
        text
    }
}

/// The Statuses an Agent reports, in the order of the theme's colors.
const STATUSES: [&str; 5] = ["idle", "working", "blocked", "done", "error"];
const STATUS_LABELS: [&str; 5] = ["Idle", "Working", "Waiting", "Done", "Error"];

/// A color seen through another laid over it.
fn blend([r, g, b]: Rgb, [r2, g2, b2, a]: Rgba) -> Rgb {
    let mix = |under: u8, over: u8| ((u32::from(under) * (255 - u32::from(a)) + u32::from(over) * u32::from(a) + 127) / 255) as u8;
    [mix(r, r2), mix(g, g2), mix(b, b2)]
}

/// A card the Main area shows a Terminal on: a hairline edge, then its
/// face, of the Terminals' background.
fn card_face(card: Rect, scale: f64, theme: &Theme, marks: &mut Vec<Mark<'_>>) {
    let px = |points: f64| (points * scale).round() as i32;
    let (edge, radius) = (px(0.5).max(1), size::CARD_RADIUS);
    let rect = |rect: Rect, radius: f64, color: Rgba| Mark::Rect { x: rect.x, y: rect.y, width: rect.width.max(0) as u16, height: rect.height.max(0) as u16, radius: px(radius) as u16, color };
    marks.push(rect(Rect { x: card.x - edge, y: card.y - edge, width: card.width + 2 * edge, height: card.height + 2 * edge }, radius + 0.5, theme.chrome.edge));
    let [r, g, b] = theme.background;
    marks.push(rect(card, radius, [r, g, b, 255]));
}

/// What a row calls a folder: the last part of its path, as a shell's
/// prompt does; the home folder `~`.
fn folder_name(folder: &str, home: &str) -> String {
    if folder == home {
        return "~".into();
    }
    folder.trim_end_matches('/').rsplit('/').next().filter(|name| !name.is_empty()).unwrap_or("/").into()
}

/// The innermost row (`across`) or column holding Terminal `id` in `node`:
/// its parts, and which of them holds it.
fn innermost(node: &Node, id: u32, across: bool) -> Option<(&[(Node, u64)], usize)> {
    let (parts, kind) = match node {
        Node::Terminal(_) => return None,
        Node::Row(parts) => (parts, true),
        Node::Column(parts) => (parts, false),
    };
    let at = parts.iter().position(|(part, _)| part.contains(id))?;
    innermost(&parts[at].0, id, across).or((kind == across).then_some((parts.as_slice(), at)))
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
        if let (Some((_, next)), Some(&id)) = (list.get(i + 1), ids.last()) {
            let (side, origin) = if across { (Side::Right, rect.x) } else { (Side::Down, rect.y) };
            let high = (room * (before + next) / total) as i32;
            gaps.push(Divider { rect: after, id, side, origin, room: room as i32, index: i as i32, gap, low: start, now: end, high, least });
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

#[cfg(test)]
mod tests {
    use super::*;
    use desktop::font::Font;

    fn glyphs(scale: f64) -> Glyphs {
        Glyphs::new(Font::monospaced(13.0).expect("monospaced font"), scale)
    }

    #[test]
    fn search_finds_the_named_terminal_without_reading_the_common_parent_folder() {
        use crate::app::connection::Connection;
        use crate::app::switcher::{Destination, Jump, Switcher};

        let mut bar = Bar::new(Shared::default());
        bar.sidebar.rows = vec![Node::Terminal(70), Node::Terminal(7)];
        bar.sidebar.unseen.push(70);
        bar.sidebar.pinned.push(7);
        for (id, kind) in [(70, "permission"), (7, "question")] {
            bar.facts.insert(
                id,
                Facts {
                    id,
                    name: "İşlem".into(),
                    app: "codex".into(),
                    kind: kind.into(),
                    folder: "/Developer/Ödeme".into(),
                    message: "Confirm migration".into(),
                    status: "blocked".into(),
                    ..Default::default()
                },
            );
        }
        let route = Connection::default();
        let mut card = Switcher::terminals(
            bar.ids()
                .iter()
                .map(|&id| Jump::new(&route, &bar, id))
                .collect(),
        );
        let original = card.targets();
        assert_eq!(&*original, [0, 1]);
        assert!(Arc::ptr_eq(&original, &card.targets()));
        for (query, ids) in [
            ("dev", vec![]),
            ("Developer/odeme", vec![70, 7]),
            ("islem ÖDEME çalışan", vec![]),
            ("ISLEM codex #7 odeme bekliyor", vec![7]),
            ("izin okunmamis", vec![70]),
            ("soru", vec![7]),
            ("#7 #70", vec![]),
            ("#42949672960", vec![]),
            ("#07", vec![]),
            ("#7 migration pinned", vec![7]),
            ("Local CODEx attention", vec![70, 7]),
            ("", vec![70, 7]),
        ] {
            card.set_text(query.to_owned());
            let hits: Vec<_> = card
                .targets()
                .iter()
                .map(|&i| match card.target(i).unwrap().destination {
                    Destination::Terminal(id) => id,
                    _ => panic!("only terminals here"),
                })
                .collect();
            assert_eq!(hits, ids, "{query}");
        }
    }

    fn with_browser() -> (Bar, u32) {
        let mut bar = Bar::new(Shared::default());
        bar.sidebar.rows = vec![Node::Terminal(1), Node::Terminal(2)];
        bar.look_at(1);
        bar.register_browser(1);
        bar.browsers.action(1, 1);
        bar.browsers.set_title(1, "Documentation");
        bar.lay_out((1460, 840), 1.0);
        let key = bar.browsers.key(1).unwrap();
        (bar, key)
    }

    #[test]
    fn browser_is_a_selectable_searchable_leaf_in_the_same_split() {
        let (mut bar, key) = with_browser();
        assert_eq!(bar.ids(), [1, key, 2]);
        assert_eq!(bar.split_ids(), [1, key]);
        assert_eq!(bar.matching("browser doc"), [key]);
        assert_eq!(bar.pane_in(Side::Right), Some(key));
        let row = bar.lines[1];
        assert_eq!(row.split, bar.lines[0].split);
        assert_eq!(bar.hit(f64::from(row.rect.x + 8), f64::from(row.rect.y + 8)), Some(key));
        bar.look_at(key);
        assert_eq!(bar.selection(), Some(key));
        assert_eq!(bar.focus(), Some(1));
        assert_eq!(bar.pane_in(Side::Left), Some(1));
        bar.browsers.action(1, 4);
        bar.lay_out_main();
        assert!(bar.panes().is_empty());
        assert_eq!(bar.browsers.slots[0].frame, bar.main_area());
        bar.look_at(1);
        assert_eq!(bar.panes().len(), 1);
        assert!(!bar.browsers.slots[0].zoom);
        assert!(bar.toggle_zoom());
        assert!(bar.browsers.slots.is_empty());
        assert_eq!(bar.panes()[0].part, bar.main_area());
        assert!(bar.toggle_zoom());
        assert_eq!(bar.browsers.slots.len(), 1);
    }

    #[test]
    fn a_browser_drop_makes_a_tab_and_rejoins_a_different_terminal_without_core_layout_requests() {
        let (mut bar, key) = with_browser();
        let web = bar.browsers.slots[0].frame;
        let press = (f64::from(web.x + 12), f64::from(web.y + 16));
        assert_eq!(bar.browsers.header_at(press.0, press.1, 1.0), Some(key));
        bar.start_drag(key, press, (30.0, 48.0), false);
        let (requests, selection) = bar.end_drag();
        assert!(requests.is_empty());
        assert_eq!(selection, Some(key));
        bar.look_at(key);
        assert!(bar.panes().is_empty());
        assert_eq!(bar.ids(), [key, 1, 2]);
        bar.look_at(2);
        let target = bar.panes()[0].part;
        bar.start_drag(key, (36.0, 60.0), (f64::from(target.x + 2), 400.0), true);
        let (requests, selection) = bar.end_drag();
        assert!(requests.is_empty());
        assert_eq!(selection, Some(key));
        bar.look_at(key);
        assert_eq!(bar.ids(), [1, key, 2]);
        assert_eq!(bar.split_ids(), [key, 2]);
        assert_eq!(bar.focus(), Some(2));
        assert_eq!(bar.browsers.slots[0].id, 1);
        assert_eq!(bar.browsers.slots[0].side, Side::Left);
        bar.browsers.retain(|id| id == 1);
        assert_eq!(bar.browsers.host(1), 1);
        bar.browsers.retain(|id| id == 2);
        assert_eq!(bar.browsers.selection(), None);
        assert!(bar.browsers.is_empty());
    }

    #[test]
    fn dragging_a_terminal_beside_a_browser_never_joins_a_local_key_in_the_core() {
        let (mut bar, key) = with_browser();
        let web = bar.browsers.slots[0].frame;
        bar.start_drag(2, (36.0, 150.0), (f64::from(web.x + 10), 440.0), true);
        let (requests, selected) = bar.end_drag();
        assert_eq!(selected, Some(2));
        assert!(matches!(requests.as_slice(), [Request::Join { id: 2, target: 1, .. }]));
        assert_eq!(bar.browsers.host(1), 2);
        bar.look_at(2);
        assert_eq!(bar.split_ids(), [2, key]);
        bar.start_drag(2, (360.0, 30.0), (30.0, 780.0), false);
        let (requests, _) = bar.end_drag();
        assert!(matches!(requests.as_slice(), [Request::Move { id: 2, .. }]));
        assert!(bar.browsers.tab(1));
        assert_eq!(bar.ids(), [1, key, 2]);
    }

    #[test]
    fn browser_headers_drag_with_the_sidebar_hidden_and_cancel_without_moving() {
        let (mut bar, key) = with_browser();
        bar.hide(true);
        bar.lay_out((1460, 840), 1.0);
        let web = bar.browsers.slots[0].frame;
        bar.start_drag(key, (f64::from(web.x + 40), f64::from(web.y + 12)), (40.0, 420.0), false);
        assert!(bar.dragging());
        assert!(bar.cancel_drag());
        assert_eq!(bar.browsers.slots[0].frame, web);
        assert!(!bar.dragging());
    }


    #[test]
    fn the_core_telling_back_a_terminal_the_app_asked_for_before_another_takes_no_keys_back() {
        let told = Shared::default();
        let mut bar = Bar::new(told.clone());
        let tell = |focus: u32| {
            let mut told = lock(&told);
            told.sidebar.rows = (1..=4).map(Node::Terminal).collect();
            told.sidebar.focus = Some(focus);
            told.changed = true;
        };
        tell(1);
        assert_eq!(bar.take(), Some(Update::Refresh));
        assert_eq!(bar.focus(), Some(1));
        // Keys go to 3, then 4, before the Core tells back 3: they stay.
        bar.look_at(3);
        bar.look_at(4);
        tell(3);
        assert_eq!(bar.take(), Some(Update::Refresh));
        assert_eq!(bar.focus(), Some(4));
        tell(4);
        assert_eq!(bar.take(), Some(Update::Refresh));
        assert_eq!(bar.focus(), Some(4));
        // Moved from elsewhere, they follow.
        tell(2);
        assert_eq!(bar.take(), Some(Update::Follow));
        assert_eq!(bar.focus(), Some(2));
        // Asked for where the Core looks already, nothing comes back; once
        // something asked after it does, keys follow the Core again.
        bar.look_at(2);
        bar.look_at(1);
        tell(1);
        assert_eq!(bar.take(), Some(Update::Refresh));
        tell(3);
        assert_eq!(bar.take(), Some(Update::Follow));
        assert_eq!(bar.focus(), Some(3));
        // However many such requests pile up.
        for _ in 0..200 {
            bar.look_at(3);
        }
        tell(4);
        assert_eq!(bar.take(), Some(Update::Follow));
        assert_eq!(bar.focus(), Some(4));
    }

    #[test]
    fn a_helper_gone_before_the_core_echoes_its_focus_returns_keys_to_its_opener() {
        let told = Shared::default();
        let mut bar = Bar::new(told.clone());
        let mut layout = crate::layout::Layout::default();
        layout.add(1);
        layout.add(2);
        layout.add_helper(3, 2);
        layout.focus(2).unwrap();
        let tell = |layout: &crate::layout::Layout| {
            let mut told = lock(&told);
            told.sidebar = layout.sidebar();
            told.changed = true;
        };
        tell(&layout);
        bar.take();
        bar.look_at(3);
        layout.focus(3).unwrap();
        layout.remove(3);
        tell(&layout);
        bar.take();
        assert_eq!(bar.focus(), Some(2));
        assert!(bar.asked.is_empty());
        layout.add_helper(4, 1);
        layout.remove(2);
        assert_eq!(layout.sidebar().focus, Some(1));
    }

    #[test]
    fn a_long_branch_scrolls_into_view_and_a_small_header_never_overlaps_its_controls() {
        let mut bar = Bar::new(Shared::default());
        let mut layout = crate::layout::Layout::default();
        layout.add(1);
        for id in 2..=101 {
            layout.add_helper(id, 1);
        }
        bar.sidebar = layout.sidebar();
        bar.lay_out((900, 450), 1.0);
        bar.look_at(101);
        bar.lay_out(bar.size, bar.scale);
        let last = bar.lines.last().unwrap().rect;
        assert!(last.y + last.height <= 450 && last.y > 0 && bar.scroll > 0.0);
        assert_eq!(bar.popup().unwrap().id, 101);
        assert!(bar.scroll_list(10.0, true));
        assert!(bar.fold(1));
        assert_eq!(bar.lines.len(), 1);
        assert_eq!(bar.scroll, 0.0);
        bar.look_at(1);
        for width in 1..800 {
            let mut shown = bar.shown[0];
            shown.header.width = width;
            let mut end = shown.header.x + width;
            for (_, rect) in bar.visible_buttons(&shown) {
                assert!(rect.x >= shown.header.x && rect.x + rect.width <= end);
                end = rect.x;
            }
        }
    }

    #[test]
    fn matching_shells_in_a_split_share_their_quick_open_numbers_with_project_rows() {
        let told = Shared::default();
        let mut bar = Bar::new(told.clone());
        {
            let mut t = lock(&told);
            t.sidebar.rows = vec![
                Node::Row(vec![(Node::Terminal(1), 500_000), (Node::Terminal(12), 500_000)]),
                Node::Terminal(3),
                Node::Terminal(4),
            ];
            for id in [1, 12, 3, 4] {
                t.facts.insert(id, Facts { id, program: "zsh".into(), ..Facts::default() });
            }
            t.sidebar.focus = Some(12);
            t.changed = true;
        }
        bar.take();
        bar.lay_out((820, 620), 1.0);
        bar.measure(&mut glyphs(1.0));
        let theme = Theme::named("dark").unwrap();
        for id in [1, 12] {
            let label = format!("#{id} zsh");
            assert_eq!(bar.tab_summary(id).title, label);
            assert!(bar.marks(&theme).iter().any(|m| matches!(m, Mark::Label {
                text, style: Style::Heading, ..
            } if **text == label)));
            // The editable name, commands and saved state remain unchanged.
            assert_eq!(bar.name(id), "zsh");
        }
        assert_eq!(bar.tab_summary(3).title, "zsh");
        {
            let mut t = lock(&told);
            t.facts.get_mut(&12).unwrap().name = "Build".to_owned();
            t.changed = true;
        }
        bar.take();
        assert_eq!(bar.tab_summary(1).title, "zsh");
        assert_eq!(bar.tab_summary(12).title, "Build");
        // A late workspace list can link another tab to this split.
        assert!(bar.projects.preview([1, 12, 3, 4].into_iter().map(|id| {
            let folder = if id == 4 { "/Atlas" } else { "/Orbit" };
            (id, id, folder.to_owned())
        })));
        bar.number_matching_panes();
        assert_eq!(bar.tab_summary(1).title, "#1 zsh");
        assert_eq!(bar.tab_summary(3).title, "#3 zsh");
        assert_eq!(bar.tab_summary(4).title, "zsh");
        assert_eq!(bar.tab_summary(12).title, "Build");
    }

    #[test]
    fn what_is_measured_in_pixels_is_measured_again_at_another_scale() {
        let mut bar = Bar::new(Shared::default());
        bar.facts.insert(1, Facts { id: 1, folder: "/somewhere/moonship".into(), ..Facts::default() });
        bar.lay_out((2200, 1400), 2.0);
        bar.measure(&mut glyphs(2.0));
        let (at_two, words) = (bar.folders[&1].1, bar.words);
        // The window moved to a display of a point to a pixel.
        bar.lay_out((1100, 700), 1.0);
        bar.measure(&mut glyphs(1.0));
        let at_one = bar.folders[&1].1;
        assert!((at_one * 2 - at_two).abs() <= 2, "{at_one} pixels at one, {at_two} at two");
        assert!(bar.words.iter().zip(words).all(|(&one, two)| (one * 2 - two).abs() <= 2), "{:?} at one, {words:?} at two", bar.words);
    }

    #[test]
    fn a_cards_buttons_keep_their_room_as_the_focus_moves_and_a_narrow_header_lets_the_panes_go_first() {
        let mut bar = Bar::new(Shared::default());
        bar.sidebar.rows.push(Node::Row(vec![(Node::Terminal(1), 500_000), (Node::Terminal(2), 500_000)]));
        for id in [1, 2] {
            bar.facts.insert(id, Facts { id, folder: format!("/somewhere/folder-{id}"), ..Facts::default() });
        }
        let theme = Theme::named("dark").unwrap();
        // Where each card's header writes its folder, from its start to its end.
        let folders = |bar: &Bar| -> Vec<(i32, i32)> {
            let main = bar.main_area().x;
            let labels = bar.marks(&theme).into_iter().filter_map(|mark| match mark {
                Mark::Label { text, x, width, .. } if x >= main && text.starts_with("folder-") => Some((x, x + i32::from(width))),
                _ => None,
            });
            labels.collect()
        };
        let buttons = |bar: &Bar| -> Vec<String> { bar.card_buttons_shown().iter().filter(|(b,_)| !matches!(b, Button::Workspaces(_))).map(|(button, _)| button.name()).collect() };
        // A point to a pixel, the Main area 1200 wide.
        bar.lay_out((260 + 1200 + 8, 700), 1.0);
        bar.measure(&mut glyphs(1.0));
        bar.look_at(1);
        assert_eq!(buttons(&bar), ["1.close", "1.below", "1.right", "1.new-helper", "1.changes", "1.agents"]);
        let at_one = folders(&bar);
        assert_eq!(at_one.len(), 2, "{at_one:?}");
        assert_eq!(bar.card_buttons_shown().iter().filter_map(|(b,_)| if let Button::Workspaces(id) = b {Some(*id)}else{None}).collect::<Vec<_>>(), [1,2]);
        // Each folder ends before where its card's buttons go, shown or not.
        for (shown, &(_, end)) in bar.shown.iter().zip(&at_one) {
            let first = bar.card_buttons(shown).last().unwrap().1;
            assert!(end <= first.x - 8, "{end} {first:?}");
        }
        // They are drawn where they are, as what they are, on the card keys
        // go to alone.
        let drawn = |bar: &Bar| -> Vec<(Icon, i32, i32)> {
            let icons = bar.marks(&theme).into_iter().filter_map(|mark| match mark {
                Mark::Icon { icon: icon @ (Icon::PaneRight | Icon::PaneBelow | Icon::Close | Icon::NewHelper), x, y, .. } => Some((icon, x, y)),
                _ => None,
            });
            icons.collect()
        };
        let centered = |bar: &Bar| -> Vec<(Icon, i32, i32)> {
            let icon = |button| match button {
                Button::Right(_) => Icon::PaneRight,
                Button::Below(_) => Icon::PaneBelow,
                Button::NewHelper(_) => Icon::NewHelper,
                _ => Icon::Close,
            };
            let side = (14.0 * bar.scale).round() as i32;
            bar.card_buttons_shown().into_iter().filter(|(button, _)| !matches!(button, Button::Agents(_) | Button::Review(_) | Button::Workspaces(_)))
                .map(|(button, at)| (icon(button), at.x + (at.width - side) / 2, at.y + (at.height - side) / 2)).collect()
        };
        assert_eq!(drawn(&bar), centered(&bar));
        // Keys going to the other, its card shows them, and nothing moves.
        bar.look_at(2);
        assert_eq!(buttons(&bar), ["2.close", "2.below", "2.right", "2.new-helper", "2.changes", "2.agents"]);
        assert_eq!(folders(&bar), at_one);
        assert_eq!(drawn(&bar), centered(&bar));
        // Alone in a narrow Main area, a card's header keeps its icon, and
        // after it as many buttons as fit: the Panes' only while the title
        // keeps 28 points, × while there is room after the icon. The title
        // ends before them, and no label reaches them. So at two pixels to
        // a point.
        bar.sidebar.rows = vec![Node::Terminal(1)];
        let wanted: [(usize, &[&str]); 8] = [
            (400, &["1.close", "1.below", "1.right", "1.new-helper", "1.changes", "1.agents"]),
            (155, &["1.close", "1.below", "1.right"]),
            (154, &["1.close", "1.below"]),
            (129, &["1.close", "1.below"]),
            (128, &["1.close"]),
            (67, &["1.close"]),
            (66, &[]),
            (30, &[]),
        ];
        // Exercise narrow card widths independently of the adaptive sidebar.
        bar.hide(true);
        for scale in [1.0, 2.0] {
            let px = |points: usize| (points as f64 * scale) as usize;
            for (main, names) in wanted {
                bar.lay_out((px(8 + main + 8), px(700)), scale);
                bar.measure(&mut glyphs(scale));
                bar.look_at(1);
                assert_eq!(buttons(&bar), names, "{main} wide at {scale}");
                assert_eq!(drawn(&bar), centered(&bar), "{main} wide at {scale}");
                let header = bar.shown[0].header;
                let end = bar.card_buttons(&bar.shown[0]).last().map_or(header.x + header.width, |(_, first)| first.x);
                for (button,r) in bar.card_buttons_shown().iter().filter(|(b,_)| matches!(b,Button::Workspaces(_))) {
                    assert!(r.x + r.width <= end && r.x >= bar.header_text_x(header) + px(28) as i32);
                    assert_eq!(bar.button_at(f64::from(r.x + r.width/2), f64::from(r.y + r.height/2)), Some(*button));
                }
                let labels = bar.marks(&theme).into_iter().filter_map(|mark| match mark {
                    Mark::Label { x, y, width, style, text, .. } if text != "New task" && text != "Changes" && header.contains(f64::from(x), f64::from(y) - 1.0) => Some((x, i32::from(width), matches!(style, Style::Title))),
                    _ => None,
                });
                for (x, width, title) in labels.collect::<Vec<_>>() {
                    assert!(x + width <= end, "a label to {} past {end}, {main} wide at {scale}", x + width);
                    if names.len() > 1 && title {
                        assert!(width >= px(28) as i32, "a title {width} wide, {main} wide at {scale}");
                    }
                }
            }
        }
        bar.hide(false);
        // A card too low for them has none.
        for (high, shown) in [(26, 6), (25, 0)] {
            bar.lay_out((260 + 400 + 8, 8 + high + 24), 1.0);
            bar.look_at(1);
            assert_eq!(buttons(&bar).len(), shown, "{high} high");
        }
    }

    #[test]
    fn the_card_and_the_row_under_the_pointer_show_their_buttons() {
        let mut bar = Bar::new(Shared::default());
        bar.sidebar.rows.push(Node::Row(vec![(Node::Terminal(1), 500_000), (Node::Terminal(2), 500_000)]));
        bar.sidebar.rows.push(Node::Terminal(3));
        for id in [1, 2, 3] {
            bar.facts.insert(id, Facts { id, folder: format!("/somewhere/folder-{id}"), ..Facts::default() });
        }
        let theme = Theme::named("dark").unwrap();
        bar.lay_out((260 + 1200 + 8, 700), 1.0);
        bar.measure(&mut glyphs(1.0));
        bar.look_at(1);
        let closes = |marks: Vec<Mark<'_>>| -> Vec<(i32, i32)> {
            let crosses = marks.into_iter().filter_map(|mark| match mark {
                Mark::Icon { icon: Icon::Close, x, y, .. } => Some((x, y)),
                _ => None,
            });
            crosses.collect()
        };
        let middle = |rect: Rect| (f64::from(rect.x + rect.width / 2), f64::from(rect.y + rect.height / 2));
        let at = |rect: Rect| (rect.x + (rect.width - 14) / 2, rect.y + (rect.height - 14) / 2);
        let focused = at(bar.card_buttons(&bar.shown[0])[0].1);
        assert_eq!((closes(bar.marks(&theme)), closes(bar.over(&theme))), (vec![focused], vec![]));
        // Over the card keys do not go to, its buttons are drawn over its
        // fading; moving within it changes nothing.
        let second = bar.shown[1];
        assert!(bar.point_at(Some(middle(second.room))));
        assert!(!bar.point_at(Some((middle(second.room).0 + 1.0, middle(second.room).1))));
        assert_eq!(closes(bar.over(&theme)), [at(bar.card_buttons(&second)[0].1)]);
        assert_eq!(closes(bar.marks(&theme)), [focused]);
        let over = bar.over(&theme);
        let last_fade = over.iter().rposition(|mark| matches!(mark, Mark::Rect { .. })).unwrap();
        let first_icon = over.iter().position(|mark| matches!(mark, Mark::Icon { .. })).unwrap();
        assert!(first_icon > last_fade, "{over:?}");
        // Over the card keys go to, nothing more is drawn.
        assert!(bar.point_at(Some(middle(bar.shown[0].room))));
        assert_eq!((closes(bar.marks(&theme)), closes(bar.over(&theme))), (vec![focused], vec![]));
        // Over a row, the button that closes its Terminal takes its
        // folder's place.
        let row = bar.lines.iter().find(|line| line.id == 3).unwrap().rect;
        let folder = |bar: &Bar| bar.marks(&theme).iter().any(|mark| matches!(mark, Mark::Label { text, .. } if text == "folder-3"));
        assert!(folder(&bar));
        assert!(bar.point_at(Some(middle(row))));
        assert_eq!(closes(bar.marks(&theme)), [at(bar.row_close(3, row)), focused]);
        assert!(!folder(&bar));
        assert_eq!(bar.button_at(middle(bar.row_close(3, row)).0, middle(bar.row_close(3, row)).1), Some(Button::RowClose(3)));
        // Under the pointer, a close button uses the error color, on a
        // faint fill; the others stay in the secondary color.
        let cross = bar.row_close(3, row);
        assert!(bar.point_at(Some(middle(cross))));
        let marks = bar.marks(&theme);
        let colored = |at: (i32, i32), [r, g, b]: [u8; 3]| {
            marks.iter().any(|mark| matches!(*mark, Mark::Icon { icon: Icon::Close, x, y, color } if (x, y) == at && color == [r, g, b, 255]))
        };
        let fill = marks.iter().any(|mark| matches!(*mark, Mark::Rect { x, y, color, .. } if (x, y) == (cross.x, cross.y) && color == theme.chrome.tile));
        assert!(fill && colored(at(cross), theme.chrome.status[4]) && colored(focused, theme.chrome.secondary));
        // The title ends a folder's gap before it.
        let title_end = marks.iter().find_map(|mark| match *mark {
            Mark::Label { style: Style::Title, x, y, width, .. } if row.contains(f64::from(x), f64::from(y) - 1.0) => Some(x + i32::from(width)),
            _ => None,
        });
        assert!(title_end.is_some_and(|end| end <= cross.x - size::FOLDER_GAP as i32), "{title_end:?} {cross:?}");
        // + is lit too.
        let plus = bar.machines.plus().unwrap();
        assert!(bar.point_at(Some(middle(plus))));
        let lit = bar.marks(&theme).iter().any(|mark| matches!(*mark, Mark::Rect { x, y, color, .. } if (x, y) == (plus.x, plus.y) && color == theme.chrome.tile));
        assert!(lit);
        // Nowhere, as before.
        assert!(bar.point_at(None));
        assert!(folder(&bar) && bar.button_at(middle(bar.row_close(3, row)).0, middle(bar.row_close(3, row)).1).is_none());
    }

    #[test]
    fn a_project_row_keeps_the_part_that_tells_two_long_checkouts_apart() {
        let mut bar = Bar::new(Shared::default());
        let roots = [
            "moonship-mobile-experiment-release-candidate-ios/Client",
            "moonship-mobile-experiment-release-candidate-android/Client",
            "Studio/src/api",
            "Work/src/api",
            "Orbit",
            "AQuiteLongProjectIncludingName",
            "AQuiteLongProjectIncludingName2",
            "aaa-bbb-very-long-prefix-開発",
            "aaa-bbb-very-long-prefix-設計",
        ];
        let mut layout = crate::layout::Layout::default();
        for id in 1..=roots.len() as u32 {
            layout.add(id);
        }
        bar.sidebar = layout.sidebar();
        bar.projects.preview(roots.iter().zip(1..).map(|(root, id)| (id, id, format!("/Code/{root}"))));
        let theme = Theme::named("dark").unwrap();
        for scale in [1., 2.] {
            bar.lay_out(((820. * scale) as usize, (620. * scale) as usize), scale);
            let mut marks = Vec::new();
            bar.project_marks(&theme, &mut marks);
            let text: Vec<_> = marks.iter().filter_map(|mark| match mark {
                Mark::Label { text, .. } => Some(text.as_ref()),
                _ => None,
            }).collect();
            for tail in ["ios/Client", "android/Client", "Name", "Name2", "開発", "設計"] {
                assert!(text.iter().any(|s| s.ends_with(tail) && s.chars().count() <= 20), "{text:?}");
            }
            for root in &roots[2..5] {
                assert!(text.contains(root), "{text:?}");
            }
            for (ws, name) in bar.projects.workspaces.iter().zip(roots) {
                assert_eq!(ws.project, name);
            }
        }
    }

    #[test]
    fn a_folder_is_written_whole_where_it_fits_cut_short_where_there_is_room_and_left_out_where_there_is_not() {
        let mut bar = Bar::new(Shared::default());
        bar.lay_out((2200, 1400), 2.0);
        bar.folders.insert(1, ("~".into(), 16));
        bar.folders.insert(2, ("moonship".into(), 120));
        assert_eq!(bar.folder_in(1, 20), Some(("~", 16)), "whole, in less room than a name cut short needs");
        assert_eq!(bar.folder_in(2, 120), Some(("moonship", 120)));
        // Cut short, a name needs 28 points: 56 pixels at two to a point.
        assert_eq!(bar.folder_in(2, 80), Some(("moonship", 80)));
        assert_eq!(bar.folder_in(2, 56), Some(("moonship", 56)));
        assert_eq!(bar.folder_in(2, 55), None);
    }

    #[test]
    fn the_sidebar_is_as_wide_as_it_is_made_from_its_least_to_its_most_leaving_the_main_area_a_panes_least() {
        let mut bar = Bar::new(Shared::default());
        bar.sidebar.rows.push(Node::Terminal(1));
        bar.lay_out((2400, 1400), 2.0);
        // As it starts: the edge is the margin between the rows and the
        // Main area, the window's height down.
        assert_eq!((bar.width(), bar.edge(), bar.main_area().x), (260.0, Some(Rect { x: 500, y: 0, width: 20, height: 1400 }), 520));
        // Made wider, on whole points: the rows, the head's button, the
        // Main area and what the Sidebar owns go with its edge.
        assert!(bar.set_width(300.4));
        bar.lay_out((2400, 1400), 2.0);
        assert_eq!((bar.width(), bar.main_area().x), (300.0, 600));
        assert_eq!((bar.lines[0].rect.x, bar.lines[0].rect.width), (100, 480));
        let plus = bar.machines.plus().unwrap();
        assert_eq!(plus.x + plus.width, 580);
        assert!(bar.owns(599.0) && !bar.owns(600.0));
        assert!(bar.edge_at(580.0, 0.0) && bar.edge_at(599.0, 1399.0));
        assert!(!bar.edge_at(579.0, 700.0) && !bar.edge_at(600.0, 700.0) && !bar.edge_at(590.0, 1400.0));
        assert!(!bar.set_width(300.0), "where it is already");
        // From its least to its most.
        assert!(bar.set_width(1000.0));
        assert_eq!(bar.width(), 360.0);
        assert!(bar.set_width(10.0));
        assert_eq!(bar.width(), 220.0);
        // As wide in a window narrowed, and made no wider there than leaves
        // the Main area a Pane's least.
        assert!(bar.set_width(300.0));
        bar.lay_out((1200, 1400), 2.0);
        assert_eq!(bar.width(), 300.0);
        assert!(bar.set_width(350.0));
        assert_eq!((bar.width(), bar.main_area().width), (312.0, 560));
        bar.lay_out((2400, 1400), 2.0);
        assert_eq!(bar.width(), 312.0);
        // Before the window is known, a width kept from before is taken
        // whole, from the least to the most.
        let mut kept = Bar::new(Shared::default());
        kept.set_width(350.0);
        assert_eq!(kept.width(), 350.0);
        kept.set_width(400.0);
        assert_eq!(kept.width(), 360.0);
        // Put back as it starts; put away, it has no edge.
        assert!(bar.reset_width());
        assert_eq!(bar.width(), 260.0);
        bar.hide(true);
        bar.lay_out((2400, 1400), 2.0);
        assert_eq!(bar.edge(), None);
        assert!(!bar.edge_at(510.0, 700.0));
        bar.hide(false);
        bar.lay_out((2400, 1400), 2.0);
        assert!(bar.edge_at(510.0, 700.0));
    }

    #[test]
    fn an_update_keeps_navigation_and_add_computer_in_place() {
        let mut bar = Bar::new(Shared::default());
        let theme = Theme::named("dark").unwrap();
        for scale in [1.0, 1.5, 2.0] {
            for width in [220., 260., 355.] {
                bar.show_update(None);
                bar.set_width(width);
                bar.lay_out((2400, 1400), scale);
                let slot = bar.version_slot().unwrap();
                let header: Vec<_> = bar.head_buttons().collect();
                let nav: Vec<_> = bar.navigation().collect();
                bar.show_update(Some(("available", "Update 0.10.12".into(), true)));
                assert_eq!(bar.version_slot(), Some(slot));
                assert_eq!(bar.head_buttons().collect::<Vec<_>>(), header);
                assert_eq!(bar.navigation().collect::<Vec<_>>(), nav);
                let (x,y) = (slot.x as f64, (slot.y + slot.height / 2) as f64);
                assert_eq!(bar.button_at(x,y),Some(Button::Update));
                assert_eq!(bar.machine_at(x,y),None);
                assert_eq!(bar.machine_at(x - 1.,y),Some(machines::Action::Add));
                for mark in bar.marks(&theme) {
                    if let Mark::Label {text,x,width,..} = mark && text.starts_with("Update") {
                        assert!(x >= slot.x && x + i32::from(width) <= slot.x + slot.width);
                    }
                }
            }
        }
    }

    #[test]
    fn full_screen_aligns_head_buttons_and_keeps_updates_at_the_foot() {
        let mut bar = Bar::new(Shared::default());
        bar.sidebar.rows.push(Node::Terminal(1));
        bar.show_update(Some(("ready", "Update".into(), true)));
        bar.lay_out((1200, 700), 1.0);
        bar.measure(&mut glyphs(1.0));
        let win_commands = bar.button(Button::Commands);
        let offer = bar.version_slot().unwrap();
        assert_eq!(win_commands.y + win_commands.height / 2, 16);
        assert_eq!(offer.y + offer.height, 700);
        assert!(bar.moves_window(100.0, 16.0));
        assert!(bar.set_full_screen(true));
        bar.lay_out((1200, 700), 1.0);
        let full_commands = bar.button(Button::Commands);
        assert_eq!(bar.version_slot(), Some(offer));
        assert_eq!(full_commands.y + full_commands.height / 2, 25);
        assert!(!bar.moves_window(100.0, 16.0));
        bar.hide(true);
        bar.lay_out((1200, 700), 1.0);
        assert_eq!(bar.main_area().y, 8);
        assert!(bar.version_slot().is_none());
        assert!(bar.set_full_screen(false));
        bar.lay_out((1200, 700), 1.0);
        assert_eq!(bar.main_area().y, 32);
    }
}
