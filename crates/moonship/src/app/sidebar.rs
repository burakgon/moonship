//! The window's own parts: the list of workspaces down the left, as the
//! Cores tell them; the strip of tabs and the Panes under it, which share
//! one card; and the panel at the right.

pub(super) mod documents;
pub(super) mod own_name;
mod shape;
pub use shape::Shape;
pub(super) mod list;
pub(super) mod panel;
pub(super) mod tidy;
pub mod foot_row;
pub mod named;
pub mod task_lines;
mod tabs;
mod turned;
mod unread;
mod moves;
pub use moves::{THERE, To};
mod abreast;
mod actions;
mod asleep;
pub use asleep::Slept;
mod closing;
pub use closing::Stood;
mod holds;
pub use holds::{Holds, Open};
mod new_work;
mod order;
mod others;
pub mod parts;
pub use parts::Goes;
mod filled;
mod page_marks;
pub mod page_profile;
mod pages_there;
mod pulls;
mod zoomed;
mod frame;
pub use frame::{Control, Frame};
pub use new_work::{Page, Stand};

use std::borrow::Cow;
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet, VecDeque};
use std::hash::{Hash, Hasher};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use super::alerts::Heard;
use super::card::{Paint, filled, tint};
use super::glyphs::{Glyphs, Style};
use super::icons::{self, Icon};
use super::renderer::{Align, Mark};
use super::theme::{HUES, Rgb, Theme};
use super::naming::Named;
use super::starts;
use super::browser_pane::{Dock, Place, Was};
use crate::layout::{Node, Side, Sidebar};
use crate::wire::{self, Facts, Reply, Request};
pub use list::{Action, CutOff, Group, Heading, How, NO_PROJECT, Notice, Recent, State, kept};
pub use tidy::{Filter, Seeing};
pub use panel::Panel;
pub use tabs::Tab;

/// The least a page and the Terminal it stands beside keep, in points, as
/// it opens beside it.
const PAGE_LEAST: f64 = 480.0;

/// How a page came to open, which says where it goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Opening {
    /// Asked for as a tab: in front.
    Tab,
    /// A link of this Terminal, or a server found for it: beside it where
    /// there is room, else a tab; in front.
    Link(u32),
    /// An agent's: beside its own Terminal where there is room and no page
    /// stands, else a tab; never in front.
    Agent { background: bool },
    /// A page this page opened: a tab right after it.
    After(u32),
}

/// Where a dragged tab or Pane goes if it is let go of now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Drop {
    /// To a place among the tabs, counted from 1 over all the computer's.
    Tab { at: u32 },
    /// Beside a Pane the Main area shows, on a side: `zone` is that half.
    Pane { target: u32, side: Side, zone: Rect },
}

/// A button on the card, or in a window that has nothing to show.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button {
    /// Shows the list where it is put away.
    Sidebar,
    /// The name of what a window of its own shows: the menu of its row.
    OwnName,
    /// Another tab: a menu asks what to open in it.
    Add,
    /// The tabs there is no room for.
    More,
    Panel,
    Section(Panel),
    /// Closes a tab, or a Pane of a Split, as ⌘W does: asking first if that
    /// would end a program's work.
    Close(u32),
    /// What else can be done with a page, by its row key.
    PageMenu(u32),
    /// The browser's profile a page is in: a menu has the others.
    PageProfile(u32),
    /// A page fills the window, or what stands around it comes back.
    PageFill(u32),
    PageBack(u32),
    /// The conversation of the Pane in front as a chat, or in its Terminal.
    Form(bool),
    /// The folder its agent made becomes the project it goes on in; and it
    /// goes back from there.
    Turn,
    TurnBack,
    NewWorkspace,
    OpenFolder,
    /// In the middle of a window of its own with nothing open.
    CloseWindow,
    /// The project's action used last, and the caret for the others.
    Run,
    Actions,
    /// Open In: the editor used last, and the caret for the others.
    OpenIn,
    Editors,
    /// Both of them in one, where even their icons would leave a tab no
    /// room: how the action stands on it, both menus in its one.
    Folded,
    /// A page's sound: pressed, it is muted or plays again.
    PageSound(u32),
    /// A page's errors since it loaded: pressed, they are shown.
    PageErrors(u32),
    /// On the line that says elements are pointed at in a page: what was
    /// pointed at goes to an agent, or pointing ends.
    PageSend(u32),
    PageDone(u32),
    /// The page's computer does not answer: it is looked for at once.
    PageReach(u32),
    /// Shows all Panes of a split again, one of which is zoomed.
    Unzoom,
    /// Where the strip is the window's top (Linux): the primary menu's
    /// button, and the window's own.
    MainMenu,
    Window(Control),
}

impl Button {
    fn icon(self) -> Icon {
        match self {
            Button::Sidebar => Icon::Sidebar,
            Button::Add | Button::NewWorkspace => Icon::Plus,
            // The tabs there is no room for open downwards, apart from the
            // "…" of a page beside them.
            Button::More => Icon::Down,
            Button::PageMenu(_) => Icon::More,
            Button::PageProfile(_) => Icon::User,
            Button::PageFill(_) => Icon::Larger,
            Button::PageBack(_) => Icon::Smaller,
            Button::Form(true) => Icon::Chat,
            Button::Form(false) => Icon::Prompt,
            Button::Panel | Button::Section(_) => Icon::Panel,
            Button::Close(_) | Button::CloseWindow => Icon::Close,
            Button::OpenFolder | Button::Turn => Icon::Folder,
            Button::Run => Icon::Play,
            Button::OpenIn => Icon::OpenOut,
            Button::Actions | Button::Editors => Icon::Down,
            Button::Folded => Icon::More,
            Button::PageSound(_) => Icon::Speaker,
            Button::PageErrors(_) => Icon::Warn,
            // Buttons of words.
            Button::OwnName | Button::TurnBack | Button::PageSend(_) | Button::PageDone(_) | Button::Unzoom => Icon::Check,
            Button::PageReach(_) => Icon::Computers,
            Button::MainMenu => Icon::Menu,
            Button::Window(Control::Minimize) => Icon::Minimize,
            Button::Window(Control::Maximize) => Icon::Maximize,
            Button::Window(Control::Close) => Icon::Shut,
        }
    }

    /// What `describe` calls it.
    fn name(self) -> String {
        match self {
            Button::Sidebar => "sidebar".into(),
            Button::OwnName => "window-name".into(),
            Button::Add => "new-tab".into(),
            Button::More => "more-tabs".into(),
            Button::Panel => "panel".into(),
            Button::Section(panel) => panel.name().into(),
            Button::Close(id) => format!("{id}.close"),
            Button::PageMenu(id) => format!("{id}.page-menu"),
            Button::PageProfile(id) => format!("{id}.page-profile"),
            Button::PageFill(id) => format!("{id}.page-fill"),
            Button::PageBack(id) => format!("{id}.page-back"),
            Button::Form(true) => "show-chat".into(),
            Button::Form(false) => "show-terminal".into(),
            Button::Turn => "turn".into(),
            Button::TurnBack => "turn-back".into(),
            Button::NewWorkspace => "start-workspace".into(),
            Button::OpenFolder => "start-folder".into(),
            Button::CloseWindow => "close-own-window".into(),
            Button::Run => "actions.run".into(),
            Button::Actions => "actions.menu".into(),
            Button::OpenIn => "actions.open-in".into(),
            Button::Editors => "actions.editors".into(),
            Button::Folded => "actions.folded".into(),
            Button::PageSound(id) => format!("{id}.page-sound"),
            Button::PageErrors(id) => format!("{id}.page-errors"),
            Button::PageSend(id) => format!("{id}.pointing-send"),
            Button::PageDone(id) => format!("{id}.pointing-done"),
            Button::PageReach(id) => format!("{id}.reach"),
            Button::Unzoom => "unzoom".into(),
            Button::MainMenu => "main-menu".into(),
            Button::Window(Control::Minimize) => "minimize".into(),
            Button::Window(Control::Maximize) => "maximize".into(),
            Button::Window(Control::Close) => "close-window".into(),
        }
    }

    fn tip(self) -> Cow<'static, str> {
        use super::{menus::Command, shortcuts::hint};
        Cow::Borrowed(match self {
            Button::Sidebar => return hint("Show the sidebar", Command::ToggleSidebar).into(),
            // What its row says, and which folder it is about.
            Button::OwnName | Button::Turn | Button::TurnBack => "",
            Button::Add => {
                let keys = super::shortcuts::label(Command::NewTerminal);
                let terminal = if keys.is_empty() { "a terminal".to_owned() } else { format!("a terminal ({keys})") };
                return format!("New tab: {terminal}, an agent or a browser").into();
            }
            Button::More => "Show the other tabs",
            Button::Panel => "Show or hide changes and files",
            Button::Section(panel) => return panel.tip(),
            Button::Close(_) => return hint("Close", Command::CloseTerminal).into(),
            Button::PageMenu(_) => "Point at an element, mark up, record, sizes and tools",
            // The bar says which.
            Button::PageProfile(_) => "Another browser profile for this page",
            Button::PageFill(_) => return hint("Fill the window with this page", Command::ZoomPane).into(),
            Button::PageBack(_) => return hint("Show again what stands around this page", Command::ZoomPane).into(),
            Button::Form(true) => return hint("Show the conversation as a chat", Command::SwitchForm).into(),
            Button::Form(false) => return hint("Show the agent in its terminal", Command::SwitchForm).into(),
            Button::NewWorkspace => "Start a task in a folder of its own",
            Button::OpenFolder => "Open a project folder",
            Button::CloseWindow => return hint("Close the window", Command::CloseWindow).into(),
            Button::Run | Button::Actions => "Run an action of this project",
            Button::OpenIn | Button::Editors => "Open in an editor",
            Button::Folded => "Actions and Open In",
            Button::PageSound(_) => "Mute this page, or let it play sound again",
            Button::PageErrors(_) => "Errors on this page since it loaded: press to see them",
            Button::PageSend(_) => "Stop pointing, and send what was pointed at to an agent",
            Button::PageDone(_) => "Stop pointing at elements",
            Button::PageReach(_) => "Connect to the page’s computer again",
            Button::Unzoom => return hint("Show all of its panes again", Command::ZoomPane).into(),
            Button::MainMenu => "Main menu (F10)",
            Button::Window(Control::Minimize) => "Minimize",
            Button::Window(Control::Maximize) => "Maximize or restore",
            Button::Window(Control::Close) => "Close the window",
        })
    }
}

/// How many requests to look at a Terminal the Bar keeps waiting for: the
/// oldest goes first.
const ASKED: usize = 64;

/// For how long the Core may tell a Terminal back that it was asked for while
/// it had it in front already, as far as this window knew.
const TOLD_BACK: Duration = Duration::from_secs(5);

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

    /// What to ask the Core to put the divider where it was as this was
    /// taken.
    pub fn back(&self) -> Request {
        self.ending(i64::from(self.now))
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

/// A tab or a Pane being dragged: where the pointer is now, how wide its
/// tab is, and where it goes if let go of.
#[derive(Debug, Clone, Copy)]
pub struct Drag {
    pub id: u32,
    /// The whole tab goes, with every Pane in it: not one Pane out of it.
    whole: bool,
    at: (f64, f64),
    width: i32,
    drop: Option<Drop>,
}

/// The design's sizes, in points.
mod size {
    /// The list's width as it starts, and the least and the most a drag of
    /// its edge makes it.
    pub const WIDTH: f64 = 284.0;
    pub const LEAST_WIDTH: f64 = 240.0;
    pub const MOST_WIDTH: f64 = 400.0;
    /// The least that is left for work beside the list: in a window with
    /// less, the list is put away until it is asked for.
    pub const WORK: f64 = 268.0;
    /// Where the window's own buttons end, and the line through their
    /// middle: the tabs and the panel's sections are on it too.
    pub const LIGHTS: f64 = 84.0;
    pub const LINE: f64 = 26.0;
    /// The margin round the card everything is worked on in, its corners,
    /// and the strip along its top.
    pub const EDGE: f64 = 6.0;
    pub const RADIUS: f64 = 12.0;
    pub const STRIP: f64 = 40.0;
    pub const TAB: f64 = 28.0;
    /// The line over each Pane of a Split, and the margins round its cells.
    pub const HEADER: f64 = 26.0;
    pub const MAIN_X: f64 = 16.0;
    pub const MAIN_TOP: f64 = 14.0;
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
    /// The Terminals it had in front, one after the other, since the window
    /// last took what was told.
    fronts: Vec<Option<u32>>,
    facts: HashMap<u32, Facts>,
    /// Something was told since the window last took it.
    changed: bool,
    /// By how many seconds the clock of its computer is before this one's.
    ahead: i64,
    /// What that clock said last, and none on a link that told nothing yet.
    clock: Option<u64>,
    /// Since when it seems to be before this one's by less, and by how much.
    less: Option<(u64, i64)>,
}

/// Two clocks this near to each other are one: what is told of the time
/// takes a moment to come, and no person sees the difference.
const ONE_CLOCK: i64 = 60;

impl Told {
    /// Puts the times of a layout right by this computer's clock. Taken anew
    /// with each one a time told twice would be another a second later, and
    /// somebody would seem to have written there: so what the clocks differ
    /// by is kept until they differ by more.
    ///
    /// One that waited, as while this computer slept, seems to be of a clock
    /// that is less far ahead, by as long as it waited: all of it would be of
    /// just now. So less counts at once only of the first on a link, which was
    /// asked for just now, or of a clock that was set back, and else once it
    /// is told again a while later.
    fn put_right(&mut self, sidebar: Sidebar, now: u64) -> Sidebar {
        let ahead = sidebar.clock as i64 - now as i64;
        let near = |other: i64| (ahead - other).abs() <= ONE_CLOCK;
        let asked = self.clock.replace(sidebar.clock).is_none_or(|last| sidebar.clock < last);
        let again = self.less.is_some_and(|(since, less)| near(less) && now.saturating_sub(since) > ONE_CLOCK as u64);
        if near(self.ahead) {
            self.less = None;
        } else if asked || again || ahead > self.ahead {
            (self.ahead, self.less) = (ahead, None);
        } else if self.less.is_none_or(|(_, less)| !near(less)) {
            self.less = Some((now, ahead));
        }
        let here = sidebar.clock.saturating_add_signed(-self.ahead);
        sidebar.by_clock(here)
    }

    /// The Core tells its layout.
    fn hears(&mut self, sidebar: Sidebar) {
        // What a Terminal that is gone was, goes with it.
        self.facts.retain(|&id, _| sidebar.contains(id));
        if self.fronts.last() != Some(&sidebar.focus) {
            self.fronts.push(sidebar.focus);
        }
        self.sidebar = sidebar;
        (self.snapshot, self.changed) = (true, true);
    }
}

pub type Shared = Arc<Mutex<Told>>;

fn lock(told: &Shared) -> MutexGuard<'_, Told> {
    told.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Hears the Sidebar for as long as the App runs, waking the window each
/// time something is told; from the next Core too, when this one crashes
/// or hands off, which tells it all again.
pub fn follow(told: &Shared, line: &super::connection::Line, restore: bool) {
    // A fresh route already awaits its first sidebar. Counting the start
    // as a disconnect would discard input queued before this thread ran.
    let mut next = line.route.stream(false).ok().or_else(|| line.reconnect());
    // Order Restore and Sidebar on one connection. GPU setup and opening
    // the initial window do not have to wait for a preliminary round trip.
    if restore && line.route.remote()
        && let Some(s) = &mut next
    {
        let _ = wire::send(s, &Request::Restore { argv: vec![], cwd: String::new(), env: vec![] }.encode());
    }
    while let Some(mut stream) = next.take() {
        if !line.track(&stream) { return; }
        if wire::send(&mut stream, &Request::Sidebar.encode()).is_ok() {
            lock(told).clock = None;
            while let Ok(message) = wire::receive(&mut stream, wire::MAX_FRAME) {
                let mut told = lock(told);
                match Reply::decode(&message) {
                    Some(Reply::Sidebar(sidebar)) => {
                        line.follow(true);
                        let sidebar = told.put_right(*sidebar, crate::core::seconds());
                        told.hears(sidebar);
                    }
                    Some(Reply::Facts(facts)) => {
                        told.facts.insert(facts.id, facts);
                    }
                    // What a newer Core says that this version does not know.
                    _ => continue,
                }
                told.changed = true;
                drop(told);
                line.waker.wake();
            }
        }
        line.follow(false);
        line.waker.wake();
        next = line.reconnect();
    }
}

/// Whether a title is the folder a shell is in, as it sets it at its prompt:
/// `~/orbit`, `/srv/logs` or `guest@studio:~/orbit`.
fn is_path(title: &str) -> bool {
    let path = match title.split_once(':') {
        Some((at, rest)) if at.contains('@') && !at.contains(' ') => rest.trim_start(),
        _ => title,
    };
    path.starts_with(['~', '/'])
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

    /// The part of it inside `by`.
    pub fn within(self, by: Self) -> Self {
        let (x, y) = (self.x.max(by.x), self.y.max(by.y));
        let (right, bottom) = ((self.x + self.width).min(by.x + by.width), (self.y + self.height).min(by.y + by.height));
        Self { x, y, width: (right - x).max(0), height: (bottom - y).max(0) }
    }
}

impl std::fmt::Display for Rect {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} {} {} {}", self.x, self.y, self.width, self.height)
    }
}

/// A Terminal the Main area shows: the line over it, where it is one of
/// several, the one under that where it is noticed, and the room for its
/// cells.
#[derive(Debug, Clone, Copy)]
pub struct Shown {
    pub id: u32,
    pub header: Rect,
    pub notice: Rect,
    pub room: Rect,
    /// All of its part of the Main area.
    pub(super) part: Rect,
}

impl Shown {
    /// Its part of the Main area under the lines over it.
    pub(super) fn under_line(&self) -> Rect {
        let line = self.header.height + self.notice.height;
        Rect { y: self.part.y + line, height: self.part.height - line, ..self.part }
    }
}

/// A chat's head that is its Pane's line, in a split: where it is, and
/// its name, its "…" and its cross. The window tells them as it draws.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChatLine {
    pub id: u32,
    pub line: Rect,
    pub title: Rect,
    pub more: Rect,
    pub cross: Rect,
}

/// Selecting another window's existing row should show its screen
/// without taking over the size of its terminals.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Update {
    Refresh,
    Follow,
}

/// How wide texts are in the styles they are shown in, in pixels, while
/// they are shown.
#[derive(Default)]
struct Widths(HashMap<Style, HashMap<String, i32>>);

/// What the window knows of one computer: what its Core last told, which
/// Terminal keys go to, and where everything is drawn.
pub struct Bar {
    list: list::List,
    /// What this window holds, and what those hold that are open for a
    /// project or a workspace of the computer, this one among them.
    holds: Holds,
    windows: holds::Open,
    /// What a computer said about the last one it made.
    pub word: Option<String>,
    /// Workspaces asked for on this computer that are not made yet, and
    /// those that are being deleted.
    pub starting: Vec<starts::Row>,
    /// Those just made whose agent does not say yet that it is at work.
    pub landed: Vec<starts::Landed>,
    pub leaving: HashSet<String>,
    pub panel: Panel,
    /// Whether the user opened the panel or closed it. Until they do, it
    /// comes by itself where there is room for it.
    pub panel_open: Option<bool>,
    /// The form the Pane in front shows, where it has two: a chat or not.
    form: Option<bool>,
    /// In a window too narrow for the panel it lies over the card.
    panel_peeking: bool,
    pub panel_width: f64,
    /// What is told of the changes while the panel is closed.
    pub pill: Option<super::shipping::Pill>,
    /// The workspace in front whose Git waits in the middle of a merge, a
    /// rebase or a conflict, the word its row says that in, and in which
    /// color of a status.
    held: Option<(String, String, usize)>,
    pub projects: super::projects::Projects,
    tabs: tabs::Strip,
    documents: Vec<documents::Document>,
    // Like the list, reading positions belong to one live computer in one
    // window. Never hold an inactive screen or subscription here.
    reading: HashMap<u32, u64>,
    pub(super) chat_titles: HashMap<u32, String>,
    pub(super) chat_questions: HashMap<u32, String>,
    pub(super) chat_revision: Option<u64>,
    told: Shared,
    /// The list is put away: the card takes the window.
    hidden: bool,
    /// In a window too narrow for both, the list lies over the card while
    /// something is chosen in it.
    peeking: bool,
    /// The window is in native full screen: its own buttons hide.
    full_screen: bool,
    /// How wide the user made the list, in points.
    width: f64,
    sidebar: Sidebar,
    activity_revision: u64,
    facts: HashMap<u32, Facts>,
    /// The Terminals closed here that the Core still tells of, in the order
    /// they close: nothing here shows them.
    closing: closing::Closing,
    /// The focus the Core last told: a change to it is followed, so that
    /// whoever moves it, the App shows it.
    told_focus: Option<u32>,
    /// The Terminals the App asked the Core to look at, oldest first, that
    /// it has not told back yet. One told back is no news, and neither is
    /// one asked for before it: keys went on from there, to what is still
    /// to come back. One it had in front already, as far as this window knew,
    /// comes back only if another window asked for its own just before: that
    /// is waited for until then, or until another of its own comes in front.
    asked: VecDeque<(u32, Option<Instant>)>,
    /// The Terminal keys go to, the Core told it or not yet.
    focus: Option<u32>,
    /// Where the one stands that is to be in front, until the Keeper that
    /// brought the tabs back has told them.
    front_at: Option<parts::TabPlace>,
    /// The Terminal the user looks at: the one keys go to, while the
    /// window takes them.
    looked: Option<u32>,
    /// The one of these they marked as unread, while it is in front.
    left_unread: Option<unread::Held>,
    /// What the Main area shows, and the dividers between them.
    pub browsers: super::browser_pane::Browsers,
    browser_agents: String,
    /// What the pages of this computer say while it does not answer.
    lost: Option<(String, Option<&'static str>)>,
    /// The page that was in front of each workspace as another came in
    /// front: it comes back with its workspace.
    left_on: HashMap<String, u32>,
    /// What is in front and its workspace, as far as that is known.
    in_front: Option<(u32, String)>,
    /// The project whose last session closed while it was in front, by its
    /// folder, until the window shows its page.
    emptied: Option<String>,
    shown: Vec<Shown>,
    dividers: Vec<Divider>,
    /// The Pane zoomed to fill the Main area, and the Split's Terminals when
    /// it was zoomed: App state alone, cleared when focus or that Split
    /// changes.
    zoomed: Option<(u32, Vec<u32>)>,
    /// The page that fills the window, while it is in front.
    filled: Option<filled::Filled>,
    /// The line over it, while one is; and whether what is under the line
    /// says its name already, as the head of a chat does.
    zoom_line: Rect,
    pub zoom_named: Cell<bool>,
    /// The window's size and pixels to a point, as last laid out.
    size: (usize, usize),
    scale: f64,
    drag: Option<Drag>,
    /// Where the pointer is, while nothing is pressed and no card is shown
    /// over the window.
    pointer: Option<(f64, f64)>,
    /// The step of its turn a working Agent's arc is drawn at.
    spin: u8,
    /// The ports the servers of running actions said they listen on, by
    /// their Terminals.
    listening: HashMap<u32, u16>,
    /// The Terminal over whose cells a line says that a port is in use.
    noticed: Option<u32>,
    /// Those over which one says what their agents ask in their chats alone.
    asking: Vec<u32>,
    /// The user's home folder, as the system finds it: through any link on
    /// the way, as a program's folder is told.
    home: String,
    /// Whether it lists another computer, which does not tell its home.
    pub away: bool,
    /// Whether a page such as New Work stands over the window, or it does
    /// not know what is open here, as on a full disk: the empty page then
    /// says nothing of its own.
    pub covered: Cell<bool>,
    /// The button whose card stands open under it, lit as while pressed.
    pub lit: Cell<Option<Button>>,
    /// The Panes of a split whose chat's head is their line, as drawn.
    pub chat_lines: RefCell<Vec<ChatLine>>,
    /// The button pressed and not yet let go of.
    pub pressed: Cell<Option<Button>>,
    /// Where Moonship's strip is the window's top (Linux): the window's own
    /// buttons as the desktop asks for them.
    pub frame: Option<Frame>,
    /// Where something lies over those buttons, as drawn.
    frame_covered: RefCell<Vec<Rect>>,
    /// The page new work is written on, while it is in the Main area, and
    /// whether the panel was opened beside it. What was docked beside the
    /// Terminals as it came keeps its room there.
    new_work: Option<Page>,
    page_panel: bool,
    docked_behind: Option<u16>,
    numbered: HashSet<u32>,
    widths: Widths,
    /// Texts need measuring only when what is told or the scale changes.
    measured: bool,
    /// The Terminals run in another login of this Mac, and can be started
    /// again in this one.
    again: bool,
    /// What is told of an update, if one is on its way.
    update: Option<(&'static str, String, bool)>,
    /// How Moonship on the other computers stands, where that is to be told.
    others: Option<super::computers::Others>,
    /// The bar at the window's bottom.
    pub foot: super::foot::Foot,
    /// The unread notifications of kinds the Sidebar's count leaves out,
    /// as this window's list has them (0.31): the bell counts both.
    pub notices_more: u32,
    /// The unread ones of the other connected computers, which the bell
    /// counts and lists as well (0.47).
    pub news_elsewhere: u32,
    /// The named rows under the list (0.30).
    pub named: named::Rows,
    /// The scheduled tasks of the computer in front, a row each (0.31).
    pub tasks: Vec<task_lines::TaskLine>,
    /// The editor Open In opens the workspace in front with: none where
    /// none is found that reaches it.
    pub editor: Option<&'static str>,
    /// The pull request of each workspace, as its computer last saw it.
    pub pulls: super::pull_marks::Marks,
    /// When this window first saw each start that it waits for: its place in
    /// the list goes by that.
    begun: RefCell<HashMap<u64, u64>>,
    /// How far each project on its way is, by its id, in percent.
    arrivals: HashMap<String, u8>,
    /// By how many seconds the clock of its computer is before this one's.
    ahead: i64,
    /// Talking goes on into what is not in sight: the strip has its sign.
    talked: bool,
}

impl Bar {
    pub fn new(told: Shared) -> Bar {
        Bar {
            list: list::List::default(),
            holds: Holds::default(),
            windows: Default::default(),
            word: None,
            starting: Vec::new(),
            landed: Vec::new(),
            leaving: HashSet::new(),
            panel: Panel::default(),
            panel_open: None,
            form: None,
            panel_peeking: false,
            panel_width: panel::WIDTH,
            pill: None,
            held: None,
            projects: Default::default(),
            tabs: Default::default(),
            documents: Vec::new(),
            reading: HashMap::new(),
            chat_titles: HashMap::new(),
            chat_questions: HashMap::new(),
            chat_revision: None,
            told,
            hidden: false,
            peeking: false,
            full_screen: false,
            width: size::WIDTH,
            sidebar: Sidebar::default(),
            activity_revision: 0,
            facts: HashMap::new(),
            closing: Default::default(),
            told_focus: None,
            asked: VecDeque::new(),
            focus: None,
            front_at: None,
            looked: None,
            left_unread: None,
            browsers: Default::default(),
            browser_agents: String::new(),
            lost: None,
            left_on: HashMap::new(),
            in_front: None,
            emptied: None,
            shown: Vec::new(),
            dividers: Vec::new(),
            zoomed: None,
            filled: None,
            zoom_line: Rect::default(),
            zoom_named: Cell::new(false),
            size: (0, 0),
            scale: 1.0,
            drag: None,
            pointer: None,
            spin: 0,
            listening: HashMap::new(),
            noticed: None,
            asking: Vec::new(),
            home: std::env::var("HOME").ok().and_then(|home| std::fs::canonicalize(home).ok()).map(|home| home.to_string_lossy().into_owned()).unwrap_or_default(),
            away: false,
            covered: Cell::new(false),
            lit: Cell::new(None),
            chat_lines: RefCell::new(Vec::new()),
            pressed: Cell::new(None),
            frame: None,
            frame_covered: RefCell::new(Vec::new()),
            new_work: None,
            page_panel: false,
            docked_behind: None,
            numbered: HashSet::new(),
            widths: Widths::default(),
            measured: false,
            again: false,
            update: None,
            others: None,
            foot: Default::default(),
            notices_more: 0,
            news_elsewhere: 0,
            named: Default::default(),
            tasks: Vec::new(),
            editor: None,
            pulls: Default::default(),
            begun: Default::default(),
            arrivals: HashMap::new(),
            ahead: 0,
            talked: false,
        }
    }

    fn px(&self, points: f64) -> i32 {
        (points * self.scale).round() as i32
    }

    /// What the window keeps when it turns to another computer: how its own
    /// parts stand. What is open there belongs to each computer.
    pub fn inherit(&mut self, old: &mut Bar) {
        // It is the same window: what is in sight in the list, and what has to
        // come there, is by how high that is.
        if self.scale != old.scale {
            self.widths = Widths::default();
        }
        (self.size, self.scale) = (old.size, old.scale);
        self.width = old.width;
        self.full_screen = old.full_screen;
        self.frame = old.frame.take();
        self.hidden = old.hidden;
        self.panel = old.panel;
        self.panel_open = old.panel_open;
        self.panel_width = old.panel_width;
        self.list.go_on_from(&mut old.list);
        self.again = old.again;
        self.update = old.update.take();
        self.others = old.others.take();
        self.foot.on = old.foot.on;
        (self.named.shown, self.named.used) = (old.named.shown, old.named.used);
    }

    pub fn read_notes(&mut self) {
        if std::mem::take(&mut self.list.unread) {
            super::releases::mark_read();
        }
    }

    /// Shows that the Terminals can be started again: whether that changes
    /// what shows.
    pub fn offer_again(&mut self, shown: bool) -> bool {
        if std::mem::replace(&mut self.again, shown) == shown {
            return false;
        }
        self.lay_out(self.size, self.scale);
        true
    }

    /// Shows where an update stands, or nothing: whether that changes
    /// what shows.
    pub fn show_update(&mut self, shown: Option<(&'static str, String, bool)>) -> bool {
        if self.update == shown {
            return false;
        }
        self.update = shown;
        self.lay_out(self.size, self.scale);
        true
    }

    /// Measures the texts whose width others are placed by, as they change:
    /// whether what is laid out has to move for it.
    pub fn measure(&mut self, glyphs: &mut Glyphs) {
        if std::mem::replace(&mut self.measured, true) {
            return;
        }
        let mut known = std::mem::take(&mut self.widths.0);
        let mut now = HashMap::<Style, HashMap<String, i32>>::new();
        let mut moved = false;
        let mut tabs = self.tab_texts();
        tabs.extend(self.computer_texts());
        for (style, text) in self.list_texts().chain(tabs.iter().map(|(style, text)| (*style, text.as_str()))) {
            let texts = now.entry(style).or_default();
            if !texts.contains_key(text) {
                let width = known.get_mut(&style).and_then(|known| known.remove(text)).unwrap_or_else(|| {
                    moved = true;
                    (glyphs.width(text, style) * self.scale).ceil() as i32
                });
                texts.insert(text.to_owned(), width);
            }
        }
        self.widths.0 = now;
        if moved {
            self.lay_out_main();
        }
    }

    /// How wide a text is, in pixels: near enough, until it was measured.
    fn wide(&self, style: Style, text: &str) -> i32 {
        self.widths.0.get(&style).and_then(|known| known.get(text)).copied().unwrap_or_else(|| {
            let cells: usize = vt::graphemes(text).map(|s| vt::cluster_width(s).max(1)).sum();
            self.px(cells as f64 * style.font().0 * 0.56)
        })
    }

    /// Draws a working Agent's arc at a step of its turn.
    pub fn spin(&mut self, step: u8) {
        self.spin = step % icons::TURN;
    }

    /// Whether the window shows a working Agent's arc, which turns.
    pub fn spinning(&self) -> bool {
        self.list_turns() || self.tabs_turn() || self.actions_turn()
    }

    /// Whether the window is too narrow for the list and the work beside it.
    pub fn narrow(&self) -> bool {
        self.size.0 > 0 && (self.size.0 as f64) < (size::LEAST_WIDTH + size::WORK) * self.scale
    }

    /// Whether the list stands beside the card, and whether it shows at all.
    fn beside(&self) -> bool {
        !self.list_away() && !self.narrow()
    }

    fn listed(&self) -> bool {
        if self.narrow() { self.peeking } else { !self.list_away() }
    }

    /// Whether the list is out of sight: as the person wants it, or while a
    /// page fills the window.
    fn list_away(&self) -> bool {
        self.hidden || self.filled.is_some()
    }

    /// Whether a pixel of the window is the list's.
    pub fn owns(&self, x: f64) -> bool {
        self.listed() && x < f64::from(self.side())
    }

    /// Where the list ends and the card starts, in pixels from the window's
    /// left. The width asked for is kept while a smaller window leaves the
    /// work its room.
    fn side(&self) -> i32 {
        (self.width.min(self.most_width()) * self.scale).round() as i32
    }

    /// The most the list can be made, in points, in the window as it is.
    fn most_width(&self) -> f64 {
        match self.size.0 {
            0 => size::MOST_WIDTH,
            window => (window as f64 / self.scale - size::WORK).clamp(size::LEAST_WIDTH, size::MOST_WIDTH),
        }
    }

    /// How wide the list is drawn, in points.
    pub fn width(&self) -> f64 {
        f64::from(self.side()) / self.scale
    }

    /// Makes the list `width` points wide, or as near as the least, the
    /// most and the window let it be: whether its edge moved.
    pub fn set_width(&mut self, width: f64) -> bool {
        let side = self.side();
        self.width = width.round().clamp(size::LEAST_WIDTH, self.most_width());
        self.side() != side
    }

    pub fn reset_width(&mut self) -> bool {
        let side = self.side();
        self.width = size::WIDTH;
        self.side() != side
    }

    /// The list's edge, which a drag makes it as wide as.
    fn edge(&self) -> Option<Rect> {
        let width = self.px(8.);
        self.beside().then(|| Rect { x: self.side() - self.px(6.), y: 0, width, height: self.above() })
    }

    pub fn edge_at(&self, x: f64, y: f64) -> bool {
        self.edge().is_some_and(|edge| edge.contains(x, y))
    }

    /// Sets whether the window is in native full screen: whether that
    /// changed.
    pub fn set_full_screen(&mut self, full_screen: bool) -> bool {
        std::mem::replace(&mut self.full_screen, full_screen) != full_screen
    }

    /// Puts the list away, or shows it again, from the next layout on.
    pub fn hide(&mut self, hidden: bool) {
        self.hidden = hidden;
    }

    /// Whether the list is put away.
    pub fn hidden(&self) -> bool {
        self.hidden
    }

    /// Shows the list over the card of a narrow window, or puts it away:
    /// whether that changed.
    pub fn peek(&mut self, peeking: bool) -> bool {
        let peeking = peeking && self.narrow();
        if std::mem::replace(&mut self.peeking, peeking) == peeking {
            return false;
        }
        self.list.reveal = true;
        self.lay_out(self.size, self.scale);
        true
    }

    pub fn peeking(&self) -> bool {
        self.peeking
    }

    /// Whether the list or the panel of a narrow window lies over the card.
    pub fn over_card(&self) -> bool {
        self.peeking || self.panel_over().is_some()
    }

    /// How many Agents wait for the user, the one in front left out.
    pub fn waiting(&self) -> usize {
        self.sidebar.unseen.iter().filter(|&&id| self.looked != Some(id)).count()
    }

    /// The button that puts the list away, or shows it: at the list's top
    /// right, or after the window's own buttons.
    fn toggle(&self) -> Rect {
        let side = self.px(size::TAB);
        let x = if self.listed() { self.side() - self.px(14.) - side } else { self.px(self.lights()) };
        Rect { x, y: self.px(size::LINE) - side / 2, width: side, height: side }
    }

    /// How much of the window's left its own buttons take, in points.
    fn lights(&self) -> f64 {
        if let Some(lights) = self.frame_lights() {
            return lights;
        }
        if self.full_screen || cfg!(target_os = "linux") { 12. } else { size::LIGHTS }
    }

    /// The card everything is worked on in: between the list and the panel,
    /// a margin in from the window's edges.
    pub(super) fn card(&self) -> Rect {
        self.card_beside(self.panel_beside())
    }

    /// The card with this panel at its right, or none.
    fn card_beside(&self, panel: Option<Rect>) -> Rect {
        let edge = self.px(size::EDGE);
        let x = if self.beside() { self.side() } else { edge };
        let end = panel.map_or(self.size.0 as i32, |panel| panel.x) - edge;
        Rect { x, y: edge, width: (end - x).max(1), height: (self.above() - 2 * edge).max(1) }
    }

    /// Where a page stands in the window's middle (0.31): the work card's
    /// place with the right panel put away, as a page and the panel never
    /// stand together.
    pub fn middle(&self) -> Rect {
        self.card_beside(None)
    }

    /// Where what stands above the bar at the window's bottom ends, in
    /// pixels from its top: the window's height where it has no bar.
    pub(super) fn above(&self) -> i32 {
        let bar = if self.foot.on { self.px(super::foot::HEIGHT) } else { 0 };
        (self.size.1 as i32 - bar).max(0)
    }

    /// What the card shows its Panes in: all of it under the strip.
    pub fn main_area(&self) -> Rect {
        self.under_strip(self.card())
    }

    fn under_strip(&self, card: Rect) -> Rect {
        let strip = self.px(size::STRIP).min(card.height / 2);
        Rect { y: card.y + strip, height: card.height - strip, ..card }
    }

    /// The button at a pixel of the window, of those shown: a document over
    /// the Panes covers theirs.
    pub fn button_at(&self, x: f64, y: f64) -> Option<Button> {
        if let Some(button) = self.frame_button_at(x, y) {
            return Some(button);
        }
        if self.owns(x) {
            return None;
        }
        let found = |buttons: &[(Button, Rect)]| buttons.iter().find(|(_, rect)| rect.contains(x, y)).map(|&(button, _)| button);
        if self.panel_covers(x) {
            return found(&self.sections());
        }
        found(&self.tabs.actions)
            .or_else(|| found(&self.sections()))
            .or_else(|| self.page_mark_at(x, y))
            .or_else(|| self.new_work_tab().filter(|r| r.contains(x, y)).map(|_| Button::NewWorkspace))
            .or_else(|| self.tab_close_at(x, y))
            .or_else(|| found(&self.empty_buttons()))
            .or_else(|| self.unzoom_button().filter(|(rect, _)| rect.contains(x, y)).map(|_| Button::Unzoom))
            .or_else(|| self.panes_in_sight().iter().find_map(|shown| self.pane_close(shown).filter(|r| r.contains(x, y)).map(|_| Button::Close(shown.id))))
            .or_else(|| {
                self.pages_in_sight().iter().find_map(|slot| found(&self.page_buttons(slot.key, slot.header()?)))
            })
    }

    /// Where a button is, of those beside a page, on its tab or in the
    /// strip.
    pub fn button_rect(&self, button: Button) -> Option<Rect> {
        self.place_of(button).or_else(|| self.page_mark_rect(button)).or_else(|| {
            self.browsers.slots.iter().find_map(|slot| self.page_buttons(slot.key, slot.header()?).into_iter().find(|(found, _)| *found == button).map(|(_, rect)| rect))
        })
    }

    /// Where a button of the strip is, or one of a window with nothing open.
    pub fn place_of(&self, button: Button) -> Option<Rect> {
        if matches!(button, Button::MainMenu | Button::Window(_)) {
            return self.frame_buttons().into_iter().find(|(found, _)| *found == button).map(|(_, rect)| rect);
        }
        self.tabs.actions.iter().chain(&self.empty_buttons()).find(|(found, _)| *found == button).map(|&(_, rect)| rect)
    }

    /// The head of Pane `id`'s chat, where it is the Pane's line.
    pub fn chat_line(&self, id: u32) -> Option<ChatLine> {
        self.chat_lines.borrow().iter().find(|line| line.id == id).copied()
    }

    /// The line over a Pane of a split: its chat's head, where that is it.
    fn line_of(&self, shown: &Shown) -> Rect {
        self.chat_line(shown.id).map_or(shown.header, |line| line.line)
    }

    /// Whether a point on Pane `id`'s line is the window's, to drag the
    /// Pane by, rather than its chat's: all of a Terminal's line, and the
    /// head of a chat but its name and its "…".
    pub fn line_passes(&self, id: u32, x: f64, y: f64) -> bool {
        if let Some(line) = self.chat_line(id) {
            return line.line.contains(x, y) && !line.title.contains(x, y) && !line.more.contains(x, y);
        }
        self.shown.iter().find(|shown| shown.id == id).is_some_and(|shown| shown.header.contains(x, y))
    }

    /// The mark of a Pane, as its tab has it.
    pub fn pane_mark(&self, id: u32, theme: &Theme) -> (Icon, Rgb) {
        self.icon(id, theme)
    }

    /// Where a Pane of a Split is closed, at the end of the line over it.
    fn pane_close(&self, shown: &Shown) -> Option<Rect> {
        if let Some(line) = self.chat_line(shown.id) {
            return Some(line.cross).filter(|cross| cross.width > 0);
        }
        let side = self.px(20.);
        let header = shown.header;
        (header.height >= side && header.width >= self.px(80.)).then(|| Rect { x: header.x + header.width - side - self.px(6.), y: header.y + (header.height - side) / 2, width: side, height: side })
    }

    /// What a window without a Terminal offers: what starts something, and
    /// one of its own its end. A workspace's starts what comes into it.
    fn empty_buttons(&self) -> Vec<(Button, Rect)> {
        if !self.nothing() || self.covered.get() {
            return Vec::new();
        }
        let pair = match self.holds {
            Holds::Workspace(_) => [Button::Add, Button::CloseWindow],
            Holds::Project(_) => [Button::NewWorkspace, Button::CloseWindow],
            // Where there is no project, a folder comes first.
            Holds::Everything if self.projects.saved().next().is_none() => [Button::OpenFolder, Button::NewWorkspace],
            Holds::Everything => [Button::NewWorkspace, Button::OpenFolder],
        };
        let area = self.main_area();
        let (gap, height) = (self.px(8.), self.px(34.));
        // Both as wide as the longer needs, with a little more room round it
        // than a button in a row has.
        let wide = pair.map(|button| super::look::button_wide(Self::empty_words(button), false, self.scale));
        let width = ((area.width - gap - self.px(32.)) / 2).min(wide[0].max(wide[1]) + self.px(14.));
        if width < self.px(60.) || area.height < self.px(120.) {
            return Vec::new();
        }
        let first = Rect { x: area.x + (area.width - 2 * width - gap) / 2, y: area.y + area.height / 2, width, height };
        let second = Rect { x: first.x + width + gap, ..first };
        vec![(pair[0], first), (pair[1], second)]
    }

    /// What one of them says.
    fn empty_words(button: Button) -> &'static str {
        match button {
            Button::OpenFolder => "Open a Project Folder…",
            Button::Add => "New Tab…",
            Button::CloseWindow => "Close Window",
            _ => "New Work…",
        }
    }

    /// Whether there is nothing open on this computer: a file in front of
    /// the page new work is written on is that page's.
    pub fn nothing(&self) -> bool {
        self.shown.is_empty() && self.browsers.slots.is_empty() && (self.new_work.is_some() || !self.documents.iter().any(|document| document.active))
    }

    /// The pointer is at a pixel of the window, or where none of this minds
    /// it: whether what that shows changes.
    pub fn point_at(&mut self, at: Option<(f64, f64)>) -> bool {
        let before = self.pointed();
        self.pointer = at;
        self.pointed() != before
    }

    fn pointed(&self) -> impl PartialEq + use<> {
        let at = |find: &dyn Fn(f64, f64) -> Option<u32>| self.pointer.and_then(|(x, y)| find(x, y));
        (
            self.pointer.and_then(|(x, y)| self.list_action_at(x, y)),
            self.pointer.and_then(|(x, y)| self.foot.at(x, y)),
            self.pointer.and_then(|(x, y)| self.button_at(x, y)),
            self.pointer.and_then(|(x, y)| self.document_at(x, y)),
            at(&|x, y| self.tab_at(x, y)),
            at(&|x, y| self.header_at(x, y)),
            // The Pane it is in, which shows its cross.
            at(&|x, y| self.panes_in_sight().iter().find(|shown| shown.part.contains(x, y)).map(|shown| shown.id)),
            at(&|x, y| self.pages_in_sight().iter().find(|slot| slot.grabbed(x, y, self.scale)).map(|slot| slot.page)),
            self.pointer.and_then(|(x, y)| self.divider_at(x, y)).map(|divider| (divider.id, divider.across())),
            self.pointer.is_some_and(|(x, y)| self.panel_grip(x, y) || self.file_divider().is_some_and(|r| r.contains(x, y))),
        )
    }

    /// What is told of what the pointer rests on.
    pub fn tip(&self) -> Option<Cow<'_, str>> {
        let (x, y) = self.pointer?;
        if let Some(tip) = self.list_tip(x, y) {
            return Some(tip);
        }
        if self.owns(x) {
            return None;
        }
        if let Some(button) = self.button_at(x, y) {
            if let Some(tip) = self.action_tip(button).or_else(|| self.own_name_tip(button)).or_else(|| self.turned_tip(button)).or_else(|| self.pill_tip(button)).or_else(|| self.profile_tip(button)) {
                return Some(Cow::Owned(tip));
            }
            return Some(button.tip());
        }
        if self.pages_in_sight().iter().any(|slot| slot.grabbed(x, y, self.scale)) {
            return Some(Cow::Borrowed("Drag to resize · Double-click to balance"));
        }
        self.tab_tip(x, y)
    }

    /// Whether a press at a pixel moves the window: where nothing else is,
    /// on the line its own buttons are on.
    pub fn moves_window(&self, x: f64, y: f64) -> bool {
        if self.full_screen || y >= f64::from(self.px(size::EDGE + size::STRIP)) {
            return false;
        }
        self.list_action_at(x, y).is_none() && self.button_at(x, y).is_none() && self.tab_at(x, y).is_none() && self.document_at(x, y).is_none()
    }

    /// The divider at a pixel of the window, or a few points from it.
    pub fn divider_at(&self, x: f64, y: f64) -> Option<Divider> {
        if self.new_work.is_some() {
            return None;
        }
        let reach = (3.0 * self.scale).round() as i32;
        self.dividers
            .iter()
            .find(|d| {
                let grown = if d.side == Side::Right { Rect { x: d.rect.x - reach, width: d.rect.width + 2 * reach, ..d.rect } } else { Rect { y: d.rect.y - reach, height: d.rect.height + 2 * reach, ..d.rect } };
                grown.contains(x, y)
            })
            .copied()
    }

    /// The Pane whose line is at a pixel of the window: by it, it is
    /// dragged out of its Split.
    pub fn header_at(&self, x: f64, y: f64) -> Option<u32> {
        if self.owns(x) || self.panel_covers(x) || self.new_work.is_some() {
            return None;
        }
        let page = || self.browsers.slots.iter().find(|slot| slot.header().is_some_and(|line| line.contains(x, y))).map(|slot| slot.key);
        if let Some((id, _)) = self.zoom_line().filter(|(_, line)| line.contains(x, y)) {
            return Some(id);
        }
        self.shown.iter().find(|shown| self.line_of(shown).contains(x, y)).map(|shown| shown.id).or_else(page)
    }

    /// Starts dragging a tab, with all its Panes, or one Pane by the line
    /// over it.
    pub fn start_drag(&mut self, id: u32, at: (f64, f64), whole: bool) {
        let width = self.tab_width(id).unwrap_or(self.px(160.));
        self.drag = Some(Drag { id, whole, at, width, drop: None });
        self.drag_to(at);
    }

    /// The pointer dragging a tab or Pane is at `at` now.
    pub fn drag_to(&mut self, at: (f64, f64)) {
        let Some(drag) = self.drag else { return };
        let drop = self.drop_at(&drag, at);
        self.drag = Some(Drag { at, drop, ..drag });
    }

    pub fn dragging(&self) -> bool {
        self.drag.is_some()
    }

    /// Where the pointer has the tab that is dragged.
    pub fn drag_place(&self) -> Option<(f64, f64)> {
        self.drag.as_ref().map(|drag| drag.at)
    }

    /// What is dragged is over something else that takes it: no place among
    /// the tabs and the Panes.
    pub fn drops_nowhere(&mut self) {
        if let Some(drag) = &mut self.drag {
            drag.drop = None;
        }
    }

    pub fn cancel_drag(&mut self) -> bool {
        self.drag.take().is_some()
    }

    /// Only Terminal moves go to the Core: a page goes where it is let go of
    /// at once. The selection redraws a move even of what was in front.
    pub fn end_drag(&mut self) -> (Vec<Request>, Option<u32>) {
        let Some(drag) = self.drag.take() else { return (Vec::new(), None) };
        let id = drag.id;
        let mut requests = Vec::new();
        let mut select = None;
        match drag.drop {
            Some(Drop::Tab { at }) if let Some(page) = self.browsers.page(id) => {
                let place = self.place_for(at, id);
                self.browsers.dock(page, Dock::Tab(place));
                select = Some(id);
            }
            Some(Drop::Pane { target, side, .. }) if let Some(page) = self.browsers.page(id) => {
                self.browsers.dock(page, Dock::Beside(target));
                self.browsers.set_side(page, Some(side));
                select = Some(id);
            }
            Some(Drop::Tab { at }) => {
                // A page is no row of the Core: count those that hold a
                // Terminal.
                let mut groups = self.groups();
                match drag.whole {
                    true => groups.retain(|(_, members)| !members.contains(&id)),
                    false => groups.iter_mut().for_each(|(_, members)| members.retain(|&key| key != id)),
                }
                groups.retain(|(_, members)| !members.is_empty());
                let at = 1 + groups
                    .iter()
                    .take(at as usize - 1)
                    .filter(|(_, members)| members.iter().any(|&m| self.browsers.page(m).is_none()))
                    .count() as u32;
                let at = self.place_there(id, drag.whole, at);
                if drag.whole || self.sidebar.rows.contains(&Node::Terminal(id)) {
                    requests.push(Request::Move { id, at });
                } else {
                    requests.push(Request::Tab { id, at });
                }
            }
            Some(Drop::Pane { target, side, .. }) => {
                if let Some(page) = self.browsers.page(target) {
                    // The page stands beside the Terminal let go of on it,
                    // which takes its place.
                    match self.browsers.host(target) {
                        Some(host) if host != id => requests.push(Request::Join { id, target: host, side: side_code(side) }),
                        Some(_) => {}
                        None => {
                            let mut at = 1;
                            for (_, members) in self.groups() {
                                if members.contains(&target) {
                                    break;
                                }
                                if members.iter().any(|&m| m != id && self.browsers.page(m).is_none()) {
                                    at += 1;
                                }
                            }
                            let at = self.place_there(id, false, at);
                            requests.push(Request::Tab { id, at });
                        }
                    }
                    let opposite = match side {
                        Side::Left => Side::Right,
                        Side::Right => Side::Left,
                        Side::Up => Side::Down,
                        Side::Down => Side::Up,
                    };
                    self.browsers.dock(page, Dock::Beside(id));
                    self.browsers.set_side(page, Some(opposite));
                    self.browsers.active = None;
                    select = Some(id);
                } else {
                    requests.push(Request::Join { id, target, side: side_code(side) });
                    requests.push(Request::Focus { id });
                    self.wants_focus(id);
                }
            }
            None => {}
        }
        self.lay_out(self.size, self.scale);
        (requests, select)
    }

    /// Where a page's tab goes, let go of before the `at`th tab of all,
    /// counted from 1: right after the one before it.
    fn place_for(&self, at: u32, key: u32) -> Place {
        let mut groups = self.groups();
        groups.iter_mut().for_each(|(_, members)| members.retain(|&id| id != key));
        groups.retain(|(_, members)| !members.is_empty());
        match (at as usize).checked_sub(2).and_then(|before| groups.get(before)) {
            Some((_, members)) => Place::After(members[0]),
            None => Place::First,
        }
    }

    /// Preview the same four drop zones on both kinds of pane.
    fn drop_on_pane(&self, id: u32, (x, y): (f64, f64)) -> Option<Drop> {
        let (target, part) = if let Some(slot) = self.browsers.slots.iter().rev().find(|s| s.frame.contains(x, y)) {
            (slot.key, slot.frame)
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

    /// Where what is dragged goes, let go of at a pixel of the window: among
    /// the tabs, or beside a Pane of the same workspace. The list tells
    /// places, and takes nothing.
    fn drop_at(&self, drag: &Drag, (x, y): (f64, f64)) -> Option<Drop> {
        if self.owns(x) {
            return None;
        }
        if let Some((at, _)) = self.tab_slot(drag, (x, y)) {
            return Some(Drop::Tab { at });
        }
        // Several Panes have no one place beside another, and those behind
        // the page new work is written on are out of sight.
        if drag.whole && self.split_of(drag.id).len() > 1 || self.new_work.is_some() {
            return None;
        }
        // A page stands beside a Terminal, never beside another page.
        let page = self.browsers.page(drag.id).is_some();
        self.drop_on_pane(drag.id, (x, y)).filter(|drop| {
            matches!(*drop, Drop::Pane { target, .. } if self.in_one_folder(drag.id, target) && !(page && self.browsers.page(target).is_some()) && !self.is_elsewhere(drag.id))
        })
    }

    /// Reports a selection made elsewhere only when switching between
    /// existing rows. The first screen, a new terminal, returning from a
    /// closed helper and a tab dropped here beside another still need their
    /// initial layout.
    pub fn take(&mut self) -> Option<Update> {
        self.take_with_snapshot().map(|(update, _)| update)
    }

    pub fn take_with_snapshot(&mut self) -> Option<(Update, bool)> {
        let mut told = lock(&self.told);
        if !std::mem::take(&mut told.changed) {
            return None;
        }
        let snapshot = std::mem::take(&mut told.snapshot);
        // What the Core had in front in between, as what was asked for here
        // before a program asked for another: that one is news then, though
        // it was in front before.
        for front in std::mem::take(&mut told.fronts).into_iter().filter(|front| *front != told.sidebar.focus) {
            self.told_focus = front;
            match front.and_then(|id| self.asked_for(id)) {
                Some(at) => drop(self.asked.drain(..=at)),
                None if front.is_some_and(|id| self.has_here(id) == Some(true)) => self.asked.retain(|(_, until)| until.is_none()),
                None => {}
            }
        }
        self.closing.follow(&told.sidebar);
        let now = self.closing.leave_out(&told.sidebar, self.focus, &self.projects.stands());
        let before = self.focus();
        let (next, handed_on) = (self.next_here(&now), self.handed_on(&now));
        // A listing may know already that the Terminal in front closed: its
        // workspace is the one it was in.
        let was = |id| self.in_front.as_ref().filter(|(of, _)| *of == id).and_then(|(_, ws)| self.projects.find(ws)).map(|ws| ws.id.as_str());
        let front = self.selection().and_then(|id| self.workspace_id(id).or_else(|| was(id))).map(str::to_owned);
        let was_in = front.as_deref().and_then(|ws| self.projects.find(ws)).filter(|ws| !ws.temp).map(|ws| ws.root.clone());
        let following = now.focus != before
            && before.is_some_and(|id| now.contains(id))
            && now.focus.is_some_and(|id| self.sidebar.contains(id) && self.asked_for(id).is_none());
        let projects_changed = self.sidebar.projects_revision != now.projects_revision;
        match now {
            Cow::Owned(now) => self.sidebar = now,
            Cow::Borrowed(now) => self.sidebar.clone_from(now),
        }
        // A Terminal stands in its workspace as the Core told it with the
        // Terminal, until a listing asked since tells it again.
        for (id, workspace) in &self.sidebar.workspaces {
            self.projects.opened(*id, workspace, true);
        }
        // When one was used and where it was read is kept while its close
        // can be taken back.
        self.projects.showing(|id| told.sidebar.contains(id));
        self.reading.retain(|id, _| told.sidebar.contains(*id));
        self.browsers.retain(|id| self.sidebar.contains(id));
        if projects_changed
            || self.facts.len() + self.closing.told(&told.facts) != told.facts.len()
            || self.facts.keys().any(|id| !told.facts.contains_key(id))
        {
            self.projects.refresh();
        }
        self.facts.clone_from(&told.facts);
        self.ahead = told.ahead;
        self.closing.take_out(&mut self.facts);
        self.activity_revision = self.activity_revision.wrapping_add(1);
        self.measured = false;
        drop(told);
        self.follow_held();
        self.number_matching_panes();
        // The Core may coalesce a focus and a close into one report.
        // A vanished choice must not swallow the return to its opener.
        let went = self.focus.is_some_and(|id| !self.sidebar.contains(id));
        if went {
            self.asked.retain(|&(id, _)| self.sidebar.contains(id));
            self.focus = next;
        }
        let mut moved = false;
        // The Core has one front for all windows. While nothing tells which
        // of them the one in it is in, it is no news yet.
        let place = self.sidebar.focus.map_or(Some(false), |id| self.has_here(id));
        if self.sidebar.focus != self.told_focus && place.is_some() {
            self.told_focus = self.sidebar.focus;
            if let Some(id) = self.told_focus {
                match self.asked_for(id) {
                    Some(at) => {
                        self.asked.drain(..=at);
                        if self.asked.iter().all(|(_, until)| until.is_some()) && place == Some(true) {
                            self.focus = Some(id);
                        }
                    }
                    // What comes in front of another window leaves this one
                    // as it is.
                    None if place == Some(false) || handed_on => {}
                    None => {
                        self.asked.retain(|(_, until)| until.is_none());
                        self.focus = Some(id);
                        moved = true;
                    }
                }
            }
        }
        // A Terminal brought in front from elsewhere comes in front of a
        // page, unless the page stands beside it.
        if moved && self.browsers.selection().is_some_and(|key| self.browsers.host(key) != self.focus()) {
            self.browsers.active = None;
        }
        // The last Terminal of the folder in front went: the pages are its
        // tabs now, and the one used last comes in front.
        let folder: Vec<String> = front.iter().flat_map(|ws| self.folder_of(ws)).map(str::to_owned).collect();
        let of_it = |id: Option<&str>| id.is_some_and(|id| folder.iter().any(|ws| ws == id));
        if !folder.is_empty()
            && self.browsers.active.is_none()
            // One whose workspace is not known yet may be its new Terminal.
            && self.focus().is_none_or(|id| self.workspace_id(id).is_some_and(|other| !of_it(Some(other))))
            && !folder.iter().any(|ws| self.terminal_in(ws))
            && let Some(key) = self.browsers.last_used(|key| of_it(self.workspace_id(key)))
            && let Some(page) = self.browsers.page(key)
        {
            self.browsers.show(page);
        }
        if went {
            self.emptied = was_in.filter(|root| self.new_work.is_none() && self.emptied_of(root));
        }
        if self.drag.is_some_and(|d| !self.sidebar.contains(d.id) && self.browsers.page(d.id).is_none()) {
            self.drag = None;
        }
        self.find_front();
        self.list.reveal |= self.focus() != before;
        self.lay_out(self.size, self.scale);
        let update = if following && self.focus() != before {
            Update::Follow
        } else {
            Update::Refresh
        };
        Some((update, snapshot))
    }

    /// Whether nothing of a project is open any more, in no window, and it is
    /// not on its way out itself: what comes next there is its own page, not
    /// what is open in another project.
    fn emptied_of(&self, root: &str) -> bool {
        let of = |ws: &super::projects::Workspace| !ws.temp && ws.root == root;
        let stays = self.projects.main(root).is_some_and(|ws| !self.leaving.contains(&ws.id));
        stays && !matches!(self.holds, Holds::Workspace(_)) && !self.ids().into_iter().any(|id| self.workspace_id(id).and_then(|ws| self.projects.find(ws)).is_some_and(of))
    }

    /// The project whose page is to come in front, as its last session
    /// closed: told once.
    pub fn take_emptied(&mut self) -> Option<String> {
        self.emptied.take()
    }

    /// The Terminal keys go to: of those in this window the one last looked
    /// at, else the first. One whose workspace nothing tells yet stays in
    /// front where it was looked at; else it is the main window's.
    pub fn focus(&self) -> Option<u32> {
        let first = |mut row: &Node| loop {
            match row {
                Node::Terminal(id) => return Some(*id),
                Node::Row(parts) | Node::Column(parts) => row = &parts.first()?.0,
            }
        };
        let looked_at = self.focus.filter(|&id| self.sidebar.contains(id) && self.has_here(id) != Some(false));
        looked_at.or_else(|| self.sidebar.rows.iter().filter_map(first).find(|&id| self.has_here(id).unwrap_or(self.holds == Holds::Everything)))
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
        let home = if self.away { home_of(path) } else { &self.home };
        std::path::Path::new(path).strip_prefix(home).ok().filter(|_| !home.is_empty()).map_or_else(
            || path.to_owned(),
            |tail| if tail.as_os_str().is_empty() { "~".into() } else { format!("~/{}", tail.display()) },
        )
    }

    /// The home folder of its computer, as far as that can be told: of
    /// another one only by what lies in it.
    pub fn home_there(&self) -> Option<String> {
        let guessed = || self.projects.workspaces.iter().map(|ws| home_of(&ws.root)).find(|home| !home.is_empty()).unwrap_or_default().to_owned();
        Some(if self.away { guessed() } else { self.home.clone() }).filter(|home| !home.is_empty())
    }

    pub fn inbox_revision(&self) -> u64 { self.sidebar.inbox_revision }

    /// Which edition of its computer's workspaces, tabs, pages and pull
    /// requests it has: another number as soon as any of what is said of
    /// them changed. Little work to look at, where making a list of them
    /// all anew is not.
    pub fn edition(&self) -> u64 {
        let mut hash = std::hash::DefaultHasher::new();
        (self.activity_revision, self.projects.generation, self.projects.ready, self.projects.turns()).hash(&mut hash);
        (self.focus(), self.chat_revision, self.chat_titles.len(), self.leaving.len()).hash(&mut hash);
        for ws in &self.projects.workspaces {
            (&ws.id, &ws.name, ws.terminals.len()).hash(&mut hash);
        }
        for (workspace, mark) in &self.pulls {
            (workspace, mark.number, &mark.title, &mark.url, &mark.state, &mark.checks, mark.conflict).hash(&mut hash);
        }
        for key in self.browsers.keys() {
            (key, self.browsers.title(key), self.browsers.workspace(key)).hash(&mut hash);
        }
        hash.finish()
    }

    /// How the updates of its agents stand, as the computer keeps them
    /// (`crate::updates`): empty where there are none.
    pub fn updates(&self) -> &str {
        &self.sidebar.updates
    }

    pub fn terminal_facts(&self, id: u32) -> Option<&Facts> {
        self.facts.get(&id)
    }

    pub fn has_terminal(&self, id: u32) -> bool {
        self.sidebar.contains(id) || self.browsers.page(id).is_some()
    }

    /// The number of the list as its Core told it last: another one as soon
    /// as something of its projects is another, or of what its phones reach.
    pub fn list_revision(&self) -> u64 {
        self.sidebar.projects_revision
    }

    /// What is in front: the page keys go to, else the Terminal.
    pub fn selection(&self) -> Option<u32> {
        self.browsers.selection().or_else(|| self.focus())
    }

    /// The workspace a Terminal, a Helper or a page belongs to. A new
    /// Terminal in front that no listing told of yet is where the window
    /// asked for one, while it waits for its number.
    pub fn workspace_id(&self, id: u32) -> Option<&str> {
        let ws = |terminal: u32| {
            let root = self.sidebar.helpers.root(terminal);
            let coming = || self.projects.coming(root).filter(|_| self.focus() == Some(root));
            self.projects.workspace(root).map(|ws| ws.id.as_str()).or_else(coming)
        };
        if self.browsers.page(id).is_some() {
            return self.browsers.workspace(id).or_else(|| self.browsers.opener(id).and_then(ws));
        }
        ws(id)
    }

    /// Takes in a page the browser opened from Terminal `opener`, and puts
    /// it where it goes: its row key, and whether it comes in front.
    pub fn open_page(&mut self, number: u32, opener: u32, opening: Opening) -> (u32, bool) {
        // Opened from a page, it is the Terminal that opened that one's.
        let from = self.browsers.opener(opener).unwrap_or(opener);
        let workspace = self.workspace_id(opener).map(str::to_owned);
        let room = |bar: &Self, terminal: u32| bar.sidebar.contains(terminal) && bar.room_beside(terminal);
        let (dock, front) = match opening {
            Opening::Tab => (Dock::Tab(Place::Last), true),
            Opening::Link(terminal) if room(self, terminal) => (Dock::Beside(terminal), true),
            Opening::Link(terminal) => (Dock::Tab(Place::After(terminal)), true),
            Opening::Agent { background: false } if room(self, opener) && self.browsers.beside(opener).is_none() => (Dock::Beside(opener), false),
            Opening::Agent { .. } => (Dock::Tab(Place::After(opener)), false),
            Opening::After(key) => (Dock::Tab(Place::After(key)), self.browsers.selection() == Some(key)),
        };
        let sidebar = &self.sidebar;
        let key = self.browsers.open(number, from, workspace, dock, |id| sidebar.contains(id));
        self.lay_out(self.size, self.scale);
        (key, front)
    }

    /// Takes in a page that was closed and opened again, where it was:
    /// beside its Terminal, unless that went or has another page by now,
    /// or as a tab between the same two. None where its workspace is no
    /// longer here: it goes where a new page would.
    pub fn page_back(&mut self, number: u32, was: &Was) -> Option<u32> {
        let listed = |id: &String| self.projects.workspaces.iter().any(|ws| ws.id == *id);
        let workspace = was.workspace.clone().filter(listed).or_else(|| self.workspace_id(was.opener).map(str::to_owned))?;
        let dock = match was.dock {
            Dock::Beside(terminal) if !self.sidebar.contains(terminal) => Dock::Tab(Place::Last),
            Dock::Beside(terminal) if self.browsers.beside(terminal).is_some() => Dock::Tab(Place::After(terminal)),
            dock => dock,
        };
        let sidebar = &self.sidebar;
        let key = self.browsers.open(number, was.opener, Some(workspace), dock, |id| sidebar.contains(id));
        if dock == was.dock {
            self.browsers.share_as(number, was);
        }
        self.lay_out(self.size, self.scale);
        Some(key)
    }

    /// Whether a page fits beside a Terminal with both keeping 480 points.
    fn room_beside(&self, terminal: u32) -> bool {
        let area = self.main_area();
        let gap = self.px(1.).max(1);
        let part = if self.parent(terminal).is_some() {
            Some(area)
        } else {
            self.sidebar.rows.iter().find(|row| row.contains(terminal)).and_then(|row| {
                let (mut parts, mut dividers) = (Vec::new(), Vec::new());
                divide(row, area, gap, self.px(size::LEAST), &mut parts, &mut dividers);
                parts.into_iter().find(|&(id, _)| id == terminal).map(|(_, rect)| rect)
            })
        };
        part.is_some_and(|rect| rect.width >= 2 * self.px(PAGE_LEAST) + gap)
    }

    /// The page in front, or the one beside the Terminal in front.
    pub fn page_in_front(&self) -> Option<u32> {
        self.browsers.active.or_else(|| self.focus().and_then(|id| self.browsers.beside(id)).and_then(|key| self.browsers.page(key)))
    }

    /// The page a workspace comes back to: the one in front as another
    /// workspace came, or the one used last where no Terminal is left.
    pub fn page_to_resume(&self, ws: &str) -> Option<u32> {
        let left = self.left_on.get(ws).and_then(|&page| self.browsers.key(page));
        left.or_else(|| {
            if self.terminal_in(ws) { None } else { self.browsers.last_used(|key| self.workspace_id(key) == Some(ws)) }
        })
    }

    /// Whether a Terminal of the workspace is open.
    fn terminal_in(&self, ws: &str) -> bool {
        let mut ids = Vec::new();
        for row in &self.sidebar.rows {
            row.terminals(&mut ids);
        }
        ids.into_iter().any(|id| self.workspace_id(id) == Some(ws))
    }

    /// The page used last in the workspace in front.
    pub fn last_page(&self) -> Option<u32> {
        let front = self.selection()?;
        let key = self.browsers.last_used(|key| self.in_one_folder(front, key))?;
        self.browsers.page(key)
    }

    // Use reported agent names, never web titles or arbitrary terminal output.
    // Keep the actual caller's number even when a Helper inherits its agent.
    fn browser_agents(&self, computer: &str) -> String {
        use std::fmt::Write;
        let mut names = if computer == "local" { "agents".to_owned() } else { format!("agents-on {computer}") };
        for (&id, facts) in &self.facts {
            let mut app = facts.app();
            let mut at = id;
            while app.is_empty() && let Some(parent) = self.sidebar.helpers.parent(at) {
                at = parent;
                app = self.facts.get(&at).map_or("", Facts::app);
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

    /// Tells the browser which agent each Terminal of `computer` has, which
    /// this list is of.
    pub fn sync_browser_agents(&mut self, view: desktop::window::View, computer: &str) {
        if self.browsers.is_empty() {
            self.browser_agents.clear();
            return;
        }
        let names = self.browser_agents(computer);
        if names != self.browser_agents && view.browser(&names).is_ok() {
            self.browser_agents = names;
        }
    }

    /// The tabs of the computer, pinned ones first: the Core's rows, each
    /// with the pages beside its Terminals, and the pages that are tabs.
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
        let mut waiting: Vec<_> = self.browsers.tabs().collect();
        loop {
            // A page right after another one waits for it.
            let ready = waiting.iter().position(|&(place, _)| !matches!(place, Place::After(id) if waiting.iter().any(|&(_, key)| key == id)));
            let Some(i) = ready else {
                match waiting.first_mut() {
                    Some(first) => first.0 = Place::Last,
                    None => break,
                }
                continue;
            };
            let (place, key) = waiting.remove(i);
            let at = match place {
                Place::First => pinned,
                Place::After(id) => groups.iter().position(|(_, ids)| ids.contains(&id)).map_or(groups.len(), |at| (at + 1).max(pinned)),
                Place::Last => groups.len(),
            };
            groups.insert(at, (false, vec![key]));
        }
        groups
    }

    /// A page beside a Terminal becomes a tab right after the Terminal's.
    pub fn page_to_tab(&mut self, key: u32) {
        if let (Some(page), Some(host)) = (self.browsers.page(key), self.browsers.host(key)) {
            self.browsers.dock(page, Dock::Tab(Place::After(host)));
            self.lay_out(self.size, self.scale);
        }
    }

    /// A page that is a tab goes beside the Terminal of its workspace used
    /// last: the one in front, or the one that opened it. Whether it went.
    pub fn page_beside(&mut self, key: u32) -> Option<u32> {
        let page = self.browsers.page(key)?;
        let terminal = self.terminal_for(key)?;
        self.browsers.dock(page, Dock::Beside(terminal));
        self.browsers.set_side(page, None);
        self.lay_out(self.size, self.scale);
        Some(terminal)
    }

    /// The Terminal a page of the workspace would stand beside.
    pub fn terminal_for(&self, key: u32) -> Option<u32> {
        let focus = self.focus().filter(|&id| self.in_one_folder(id, key));
        let opener = self.browsers.opener(key).filter(|&id| self.sidebar.contains(id) && self.in_one_folder(id, key));
        focus.or(opener).or_else(|| {
            let ws = self.workspace_id(key)?;
            self.projects.workspaces.iter().find(|w| w.id == ws).and_then(|w| self.workspace_terminal(w))
        })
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
        let shown = self.facts.values().map(|facts| Heard { id: facts.id, marks: facts.marks, status: self.alert_status(facts.id).unwrap_or_default() });
        // One being closed sounds no more, and not anew if it comes back.
        shown.chain(self.closing.marks().map(|(id, marks)| Heard { id, marks, status: "" }))
    }

    /// How many Terminals the window knows no more of than that they are
    /// there: what each runs is told a moment later.
    pub fn untold(&self) -> usize {
        let mut ids = Vec::new();
        self.sidebar.rows.iter().for_each(|row| row.terminals(&mut ids));
        ids.iter().filter(|id| !self.facts.contains_key(id)).count()
    }

    /// The user looks at Terminal `id`, or at none: whether that changes
    /// what the Sidebar shows.
    pub fn look(&mut self, id: Option<u32>) -> bool {
        // Once they look at another it is read as they come back.
        if id.is_some_and(|id| !self.is_held(id)) {
            self.left_unread = None;
        }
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
        self.looked.filter(|&id| self.sidebar.unseen.contains(&id) && !self.is_held(id))
    }

    /// Whether an Agent waits for the user: unseen, and not looked at now, or
    /// marked as unread since they do.
    pub fn needs(&self, id: u32) -> bool {
        self.sidebar.unseen.contains(&id) && (self.looked != Some(id) || self.is_held(id))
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
            && self.plan_stop(id).is_none_or(|stop| stop.needs_you(crate::core::seconds()))
    }

    /// Looks at a Terminal: the Main area shows its row, at once, and the
    /// Core is to be asked to look at it too.
    pub fn look_at(&mut self, key: u32) {
        // What another window has is looked at there.
        if self.has_here(key) == Some(false) {
            return;
        }
        (self.front_at, self.left_unread) = (None, None);
        if let Some(old) = self.selection().filter(|&old| !self.in_one_folder(old, key)) {
            self.leave(old);
        }
        let id = if let Some(page) = self.browsers.page(key) {
            self.browsers.show(page);
            // A page of another workspace brings that workspace in front: its
            // Terminal keys went to last, if it has one.
            let elsewhere = self.focus().is_none_or(|id| !self.in_one_folder(id, key));
            let terminal = self.browsers.host(key).or_else(|| if elsewhere { self.terminal_for(key) } else { self.focus() });
            let Some(id) = terminal else {
                self.open_drawer_of(key);
                self.list.reveal = true;
                self.lay_out(self.size, self.scale);
                return;
            };
            id
        } else {
            self.browsers.active = None;
            key
        };
        self.focus = Some(id);
        // Wherever they come from, what they go to is in sight in the list.
        self.open_drawer_of(key);
        self.list.reveal = true;
        self.wants_focus(id);
        self.lay_out(self.size, self.scale);
    }

    /// Another workspace comes in front than the one of `old`: a page that
    /// was, is what that one comes back to.
    fn leave(&mut self, old: u32) {
        let Some(ws) = self.workspace_id(old).map(str::to_owned) else { return };
        match self.browsers.page(old) {
            Some(page) => self.left_on.insert(ws, page),
            None => self.left_on.remove(&ws),
        };
    }

    /// The Core is asked to look at Terminal `id`: it telling so is no news.
    pub(super) fn wants_focus(&mut self, id: u32) {
        // It tells nothing back of the one it looks at already, unless
        // another window asked for its own meanwhile, which is soon known.
        // Waited for on and on, that one would be no news either once a
        // program asks for it, as often as its tab was pressed before.
        let last = self.asked.iter().rev().find(|(_, until)| until.is_none()).map(|&(asked, _)| asked);
        // Nor does it look at that one still where its front was to go on
        // from it to another here, as that of a window that closed.
        let goes_on = self.asked.back().is_some_and(|&(asked, until)| asked != id && until.is_none_or(|until| Instant::now() < until));
        let looks = !goes_on && last.or_else(|| lock(&self.told).sidebar.focus) == Some(id);
        self.asked.pop_back_if(|(asked, until)| *asked == id && until.is_some());
        self.waits_for(id, !looks);
    }

    /// Terminal `id` as the front is told back, `surely` or perhaps.
    pub(super) fn waits_for(&mut self, id: u32, surely: bool) {
        if self.asked.len() == ASKED {
            self.asked.pop_front();
        }
        self.asked.push_back((id, (!surely).then(|| Instant::now() + TOLD_BACK)));
    }

    /// Where Terminal `id` stands among those the Core still tells back.
    fn asked_for(&self, id: u32) -> Option<usize> {
        self.asked.iter().position(|&(asked, until)| asked == id && until.is_none_or(|until| Instant::now() < until))
    }

    /// The Terminals the Main area shows, the focused one's row, and where.
    pub fn panes(&self) -> &[Shown] {
        &self.shown
    }

    /// Keeps room for a line over the cells of a Terminal, where it is more
    /// than three such lines high, or for none: whether that is another than
    /// before.
    pub fn line_over(&mut self, id: Option<u32>) -> bool {
        std::mem::replace(&mut self.noticed, id) != id
    }

    /// The same for each Terminal whose agent asks for what only its chat
    /// shows.
    pub fn lines_over(&mut self, ids: Vec<u32>) -> bool {
        let others = self.asking != ids;
        self.asking = ids;
        others
    }

    /// The Panes of the tab that holds one of them, in their order: never
    /// none, so that whoever asks has a tab.
    pub fn split_of(&self, id: u32) -> Vec<u32> {
        let row = self.groups().into_iter().find(|(_, ids)| ids.contains(&id));
        row.map_or_else(|| self.own_tab(self.browsers.host(id).unwrap_or(id)), |(_, ids)| ids)
    }

    /// The tab of a Helper, with the pages beside it: no row of the Core's,
    /// as the others are.
    fn own_tab(&self, helper: u32) -> Vec<u32> {
        let mut ids = vec![helper];
        self.browsers.in_order(&mut ids);
        ids
    }

    pub fn split_ids(&self) -> Vec<u32> {
        self.selection().map(|focus| self.split_of(focus)).unwrap_or_default()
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
        let gap = px(1.0).max(1);
        let (mut parts, mut dividers) = (Vec::new(), Vec::new());
        if self.zoomed.is_some() {
            // Where they stand once all of them show again.
            let terminal = self.browsers.host(focus).unwrap_or(focus);
            let row = self.sidebar.rows.iter().find(|row| row.contains(terminal))?;
            divide(row, self.panes_area(), gap, px(size::LEAST), &mut parts, &mut dividers);
            let pages: Vec<_> = parts.iter_mut().filter_map(|(id, part)| self.browsers.beside_in(*id, part, self.scale, gap, px(size::HEADER))).collect();
            parts.extend(pages.into_iter().map(|slot| (slot.key, slot.frame)));
        } else {
            parts.extend(self.shown.iter().map(|s| (s.id, s.part)));
            parts.extend(self.browsers.slots.iter().map(|s| (s.key, s.frame)));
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

    /// What the Main area shows Panes in: all of it, but for a file docked
    /// beside them. Behind the page new work is written on they stay as they
    /// were: it has a panel of its own.
    fn panes_area(&self) -> Rect {
        let area = self.under_strip(self.card_beside(self.panel_beside_work()));
        let dock = match self.docked_behind {
            Some(share) => self.dock(area, share),
            None => self.file_dock(),
        };
        match dock {
            Some(file) => Rect { width: file.x - area.x - self.px(1.0).max(1), ..area },
            None => area,
        }
    }

    /// Lays out the Main area: the focused tab's Panes divided as its shares
    /// say, the zoomed Pane alone, or the Helper in front.
    fn lay_out_main(&mut self) {
        self.settle_filled();
        let scale = self.scale;
        let px = |points: f64| (points * scale).round() as i32;
        let mut area = self.panes_area();
        let line = px(1.0).max(1);
        self.settle_zoom(&mut area);
        let (mut parts, mut dividers) = (Vec::new(), Vec::new());
        let selected = self.focus();
        let root = selected.map(|id| self.sidebar.helpers.root(id));
        let row = self.sidebar.rows.iter().find(|row| root.is_some_and(|id| row.contains(id)));
        // A page that is a tab, in front, takes all of the area.
        let alone = self.browsers.selection().filter(|&key| self.browsers.host(key).is_none()).and_then(|key| self.browsers.page(key));
        self.browsers.slots.clear();
        if let Some(page) = alone.or_else(|| self.zoomed_page().and_then(|key| self.browsers.page(key))) {
            self.browsers.alone(page, area);
        } else if let Some(id) = selected.filter(|&id| self.parent(id).is_some() || self.zoomed.is_some()) {
            parts.push((id, area));
        } else if let Some(row) = row {
            divide(row, area, line, px(size::LEAST), &mut parts, &mut dividers);
        }
        if self.zoomed.is_none() {
            for (id, rect) in &mut parts {
                self.browsers.split(*id, rect, scale, line, px(size::HEADER));
            }
        }
        self.browsers.notice_lines(px(super::page::NOTICE), self.lost.is_some());
        self.browsers.round(area);
        let several = parts.len() + self.browsers.slots.len() > 1;
        self.shown = parts
            .into_iter()
            .map(|(id, rect)| {
                let header = Rect { height: if several { px(size::HEADER).min(rect.height) } else { 0 }, ..rect };
                let under = rect.y + header.height;
                let line = px(super::page::NOTICE);
                let line = if (self.noticed == Some(id) || self.asking.contains(&id)) && rect.height - header.height > 3 * line { line } else { 0 };
                let notice = Rect { y: under, height: line, ..rect };
                let top = px(if several { 8.0 } else { size::MAIN_TOP });
                let (x, y) = (rect.x + px(size::MAIN_X), under + line + top);
                let room = Rect {
                    x,
                    y,
                    width: (rect.x + rect.width - px(size::MAIN_X) - x).max(1),
                    height: (rect.y + rect.height - px(size::MAIN_BOTTOM) - y).max(1),
                };
                Shown { id, header, notice, room, part: rect }
            })
            .collect();
        self.dividers = dividers;
        self.arrange_tabs();
    }

    /// Lays everything out for a window `size` pixels, `scale` pixels to a
    /// point.
    pub fn lay_out(&mut self, size: (usize, usize), scale: f64) {
        // Keep the current work in view as the window shrinks.
        self.list.reveal |= self.size.1 != size.1 || self.scale != scale;
        if scale != self.scale {
            self.widths = Widths::default();
        }
        (self.size, self.scale) = (size, scale);
        self.measured = false;
        self.settle_filled();
        self.peeking &= self.narrow();
        self.panel_peeking &= !self.panel_fits();
        if let Some(id) = self.focus() {
            self.projects.remember(id);
        }
        if !self.browsers.is_empty() {
            let (projects, helpers) = (&self.projects, &self.sidebar.helpers);
            let turned = self.browsers.settle(
                |id| projects.workspaces.iter().any(|ws| ws.id == id),
                // The Terminal that opened it may have gone since.
                |opener, was| projects.workspace(helpers.root(opener)).or_else(|| projects.find(was?)).map(|ws| ws.id.clone()),
            );
            for (was, now) in turned {
                if let Some(page) = self.left_on.remove(&was) {
                    self.left_on.entry(now).or_insert(page);
                }
            }
        }
        if let Some(id) = self.selection()
            && let Some(ws) = self.workspace_id(id)
        {
            self.in_front = Some((id, ws.to_owned()));
        }
        self.lay_out_list();
        self.lay_out_main();
        self.lay_out_foot();
    }

    /// Lays out the bar at the window's bottom anew, as what it shows
    /// changed.
    pub fn lay_out_foot_now(&mut self) {
        self.lay_out_foot();
    }

    /// Lays out the bar at the window's bottom: its first part as wide as
    /// the Sidebar while that stands beside the work.
    fn lay_out_foot(&mut self) {
        let side = self.beside().then(|| self.side());
        self.foot.lay_out(self.size, self.scale, side);
    }

    /// What the plans of the computer in front have left now, for the bar
    /// at the window's bottom: whether that changes what it shows.
    pub fn tell_foot(&mut self, computer: &str, plans: Vec<super::foot::Plan>) -> bool {
        if !self.foot.tell(computer, plans) {
            return false;
        }
        self.lay_out_foot();
        true
    }

    /// Tells the bar's end what can be updated on the connected computers,
    /// each program in a few words, and how what goes on there stands.
    pub fn tell_foot_updates(&mut self, updates: Vec<crate::app::foot::Offered>, going: Option<crate::app::foot::Goes>) -> bool {
        let told = self.foot.tell_updates(updates);
        if !(self.foot.tell_going(going) || told) {
            return false;
        }
        self.lay_out_foot();
        true
    }

    /// Tells the bar's end the servers looked for, if a look ended, and
    /// whether the computer is kept awake.
    pub fn tell_foot_end(&mut self, servers: Option<Vec<(&'static str, u16)>>, awake: Option<(crate::app::foot::Cup, bool)>) -> bool {
        if !self.foot.tell_end(servers, awake) {
            return false;
        }
        self.lay_out_foot();
        true
    }

    /// Whether the computer in front is kept awake, as its Core tells it
    /// holds: never one of before 0.26.
    pub fn kept_awake(&self) -> bool {
        self.sidebar.awake
    }

    /// How the computer in front is told to keep awake where it does not
    /// now, as its Core tells it (0.31): 0 while agents work or not told,
    /// 1 always, 2 never.
    pub fn awake_told_as(&self) -> u8 {
        self.sidebar.awake_as
    }

    /// How far what turns has turned.
    pub fn step(&self) -> u8 {
        self.spin
    }

    /// What is in front in a folder that is no project, in the main window or
    /// in its own.
    pub fn loose_in_front(&self) -> Option<&super::projects::Workspace> {
        let of = match &self.holds {
            Holds::Everything => self.focus().and_then(|id| self.projects.workspace(self.sidebar.helpers.root(id))),
            Holds::Project(_) => None,
            Holds::Workspace(id) => self.projects.find(id),
        };
        of.filter(|ws| self.projects.ready && ws.temp)
    }

    /// The project a new workspace is offered for first: the one in front,
    /// or else the one used last. A separate task starts where the project
    /// does, not from the work that happens to be open. The main window
    /// offers none that has a window; any other one that of what it holds.
    pub fn creation_source(&self) -> Option<&super::projects::Workspace> {
        let projects = &self.projects;
        if !projects.ready {
            return None;
        }
        let of = |id: Option<&str>| projects.workspaces.iter().find(|ws| Some(ws.id.as_str()) == id);
        let here = match &self.holds {
            Holds::Everything => self.focus().and_then(|id| projects.workspace(self.sidebar.helpers.root(id))),
            Holds::Project(root) => return projects.main(root),
            Holds::Workspace(id) => of(Some(id)),
        };
        // With work without a project in front: the saved project its folder
        // is in, and where it is in none, as with nothing in front.
        let here = match here {
            Some(temp) if temp.temp => of(temp.keep_in.as_deref()).filter(|ws| !ws.temp),
            here => here,
        };
        let offered = |ws: &&super::projects::Workspace| *self.window_of_project(&ws.root) == Holds::Everything;
        let ws = match self.holds {
            Holds::Everything => here.filter(offered).or_else(|| projects.latest(|ws| offered(&ws))).or_else(|| projects.saved().find(offered))?,
            _ => here?,
        };
        projects.main(&ws.root)
    }

    /// The Terminal a workspace is shown by: of its tabs that are still open
    /// the one used last, as its row leads there. To a Helper leads its own.
    pub fn workspace_terminal(&self, ws: &super::projects::Workspace) -> Option<u32> {
        let tabs: Vec<u32> = self.without_helpers(ws).collect();
        self.projects.most_recent(&tabs).or_else(|| tabs.first().copied())
    }

    /// Terminal `id`, which the window opened in `workspace`, is in it
    /// from now on, as far as the window can tell.
    pub fn opened(&mut self, id: u32, workspace: &str) {
        self.projects.opened(id, workspace, self.sidebar.contains(id));
        self.lay_out(self.size, self.scale);
    }

    pub fn sync_projects(&mut self, route: &super::connection::Connection, view: desktop::window::View) -> bool {
        let preview = if self.projects.needs_preview() {
            let rows = self.ids().into_iter().filter(|&id| self.browsers.page(id).is_none()).map(|id| {
                let root = self.sidebar.helpers.root(id);
                let folder = self.facts.get(&root).map(|f| f.folder.clone()).unwrap_or_default();
                (id, root, folder)
            });
            self.projects.preview(rows)
        } else {
            false
        };
        let changed = self.projects.sync(route, view) || preview;
        if changed {
            self.number_matching_panes();
            // The row in front is brought into view among others than there
            // were. Where one only moved, the list stays as it is scrolled.
            self.list.reveal |= std::mem::take(&mut self.projects.others);
            if self.look_again() {
                view.waker().wake();
            }
            self.lay_out(self.size, self.scale);
            view.request_frame();
        }
        changed
    }

    pub(crate) fn has_project_chats(&self) -> bool {
        self.inbox_revision() != 0 && self.facts.values().any(|f| f.conversation && self.parent(f.id).is_none())
    }

    pub(crate) fn set_chat_summary(&mut self, index: &[crate::consult::Turn]) -> bool {
        let revision = self.inbox_revision();
        if self.chat_revision == Some(revision) {
            return false;
        }
        self.chat_revision = Some(revision);
        self.chat_questions.clear();
        let line = |text: &str| {
            super::text_field::visible(text.lines().map(str::trim).find(|s| !s.is_empty()).unwrap_or_default()).chars().take(120).collect::<String>()
        };
        for turn in index {
            let id = turn.terminal;
            if !self.conversation(id) || self.parent(id).is_some() || !self.has_terminal(id) {
                continue;
            }
            let title = line(&turn.question.text);
            if !title.is_empty() {
                self.chat_titles.entry(id).or_insert(title);
            }
            if turn.state == crate::consult::State::NeedsInput {
                let question = line(&turn.answer);
                if !question.is_empty() {
                    self.chat_questions.entry(id).or_insert(question);
                }
            }
        }
        self.measured = false;
        true
    }

    pub(crate) fn chat_question(&self, id: u32) -> Option<&str> {
        let asks = self.terminal_facts(id).is_some_and(|f| {
            f.conversation && f.exited.is_none() && f.attention_status() == "blocked" && !matches!(f.attention_kind(), "permission" | "auth")
        });
        if self.chat_revision != Some(self.inbox_revision()) || !asks {
            return None;
        }
        self.chat_questions.get(&id).map(String::as_str)
    }

    pub fn parent(&self, id: u32) -> Option<u32> {
        self.sidebar.helpers.parent(id)
    }

    /// The icon of a Terminal, an agent or a browser page, and its ink.
    fn icon(&self, id: u32, theme: &Theme) -> (Icon, Rgb) {
        let c = &theme.chrome;
        if let Some(icon) = self.state(id).icon(self.guessed(id), self.spin, theme) {
            return icon;
        }
        let kind = self.kind(id);
        (kind, if kind == Icon::Browser { c.secondary } else { c.tertiary })
    }

    /// What it is, whatever goes on in it.
    pub fn kind(&self, id: u32) -> Icon {
        if self.browsers.page(id).is_some() {
            return Icon::Browser;
        }
        match self.facts.get(&id).map_or(Icon::Agent, |facts| Icon::agent(facts.agent())) {
            Icon::Agent if self.agent(id).is_none() && !self.conversation(id) => Icon::Prompt,
            mark => mark,
        }
    }

    /// The Terminal a Helper was opened from, or itself.
    pub fn root(&self, id: u32) -> u32 {
        self.sidebar.helpers.root(id)
    }

    /// The chat Terminal `id`'s program holds, when it is `moonship chat`.
    pub fn chat_of(&self, id: u32) -> Option<&str> {
        self.sidebar.chats.iter().find(|(terminal, _)| *terminal == id && !self.closes(id)).map(|(_, chat)| chat.as_str())
    }

    /// The Terminals whose conversation can be shown as a chat, its program
    /// left as it is, each with the agent's session: of one being closed
    /// too, as it can come back.
    pub fn talks(&self) -> &[(u32, String)] {
        &self.sidebar.talks
    }

    /// The session of such a conversation in Terminal `id`; of a Helper's,
    /// the name its computer tells it by.
    pub fn talk_of(&self, id: u32) -> Option<&str> {
        self.sidebar.talks.iter().chain(&self.sidebar.helper_chats).find(|(terminal, _)| *terminal == id && !self.closes(id)).map(|(_, session)| session.as_str())
    }

    /// Whether the conversation in Terminal `id` that can be shown as a chat
    /// is a Helper's. A computer with an older Moonship tells of none: its
    /// Helpers have their consoles, where all can be done by keys.
    pub fn helper_chat(&self, id: u32) -> bool {
        self.sidebar.helper_chats.iter().any(|(terminal, _)| *terminal == id)
    }

    /// The form the Pane in front shows, where it has two: a chat or not.
    /// Whether that moves anything.
    pub fn show_form(&mut self, form: Option<bool>) -> bool {
        let form = form.filter(|_| !self.file_replaces_terminal());
        let changed = std::mem::replace(&mut self.form, form) != form;
        if changed {
            self.arrange_tabs();
        }
        changed
    }

    pub fn conversation(&self, id: u32) -> bool {
        self.facts.get(&id).is_some_and(|f| f.conversation)
    }

    /// Match automatic titles within a workspace and within a split,
    /// including before the project list arrives. Moving focus or
    /// zooming must not change the numbering.
    fn number_matching_panes(&mut self) {
        let mut numbered = HashSet::new();
        let mut members = Vec::new();
        let mut seen = HashMap::new();
        let mut tabs = HashMap::new();
        for row in &self.sidebar.rows {
            row.terminals(&mut members);
            seen.clear();
            for id in members.drain(..) {
                let Some(f) = self.facts.get(&id) else { continue };
                if f.conversation || !f.name.is_empty() || self.leads(id).is_some_and(|ws| ws.named && !self.spreads(ws)) {
                    continue;
                }
                let title = self.untitled(id);
                // Agents told nothing yet are all alike: a number would only
                // take the room of their name.
                if self.agent_named(id).is_some_and(|agent| agent == title) {
                    continue;
                }
                if let Some(other) = seen.insert(title.clone(), id) {
                    numbered.extend([id, other]);
                }
                if let Some(ws) = self.projects.workspace_index(id)
                    && let Some(other) = tabs.insert((ws, title), id)
                {
                    numbered.extend([id, other]);
                }
            }
        }
        self.numbered = numbered;
    }

    /// A Terminal's name as its tab says it, number and all.
    pub fn terminal_title(&self, id: u32) -> Cow<'_, str> {
        self.pane_title(id)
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

    /// What a Terminal is called, in its row of the list, on its tab and over
    /// its chat alike: the name a person gave it, or the work it is the first
    /// agent of, where that has no row of its own; else what it is called by
    /// itself.
    pub fn name(&self, id: u32) -> Cow<'_, str> {
        if let Some(title) = self.browsers.title(id) {
            return Cow::Borrowed(title);
        }
        match self.facts.get(&id) {
            Some(facts) if !facts.name.is_empty() => Cow::Borrowed(&facts.name),
            _ if let Some(ws) = self.leads(id).filter(|ws| ws.named && !self.spreads(ws)) => Cow::Borrowed(&ws.name),
            _ => self.untitled(id),
        }
    }

    /// What a Terminal is called while nobody named it: the title of its
    /// conversation, or that its program set; else the first words that the
    /// work was begun with which it is the first agent of; else the agent
    /// there, also one a person typed in a shell, else the program's name.
    pub fn untitled(&self, id: u32) -> Cow<'_, str> {
        let Some(facts) = self.facts.get(&id) else { return Cow::Owned(format!("Terminal {id}")) };
        if let Some(title) = self.titled(facts) {
            return Cow::Borrowed(title);
        }
        if let Some(ws) = self.leads(id).filter(|ws| !ws.temp && !ws.named) {
            return Cow::Borrowed(&ws.name);
        }
        match self.agent_named(id) {
            Some(agent) => Cow::Borrowed(agent),
            // A chat that has told nothing of itself yet.
            None if facts.program == "moonship" => Cow::Borrowed("Chat"),
            None if !facts.title.is_empty() => Cow::Borrowed(&facts.title),
            None if !facts.program.is_empty() => Cow::Borrowed(&facts.program),
            None => Cow::Owned(format!("Terminal {id}")),
        }
    }

    /// The title a conversation has, or that a program set. That of an agent
    /// is none where it says no more than who is there, nor where it is the
    /// folder that the shell set which the agent was typed to.
    fn titled<'a>(&'a self, facts: &'a Facts) -> Option<&'a str> {
        let held = self.chat_titles.get(&facts.id).map(String::as_str).filter(|_| facts.conversation);
        let split = || crate::consult::Mode::split(&facts.title).map(|(title, _)| title).filter(|_| facts.conversation);
        let title = held.or_else(split).unwrap_or(&facts.title);
        if title.is_empty() {
            return None;
        }
        let Some(agent) = crate::app::new_workspace::agent_title(facts.agent()) else { return Some(title) };
        let word = crate::agents::Agent::offered(facts.agent()).map(|agent| agent.name());
        let who = [Some(agent), word, Some(&*facts.program), Some(&*facts.app), self.profile_title(facts.id)];
        let says = !who.into_iter().flatten().any(|name| name.eq_ignore_ascii_case(title));
        let set = crate::core::SHELLS.contains(&facts.program.as_str()) && is_path(title);
        (says && !set).then_some(title)
    }

    /// The work that a Terminal is the first agent of: the two are called by
    /// one name. None in a project's own folder, which is called as its
    /// project; without a project it is the folder that a person named.
    pub(super) fn leads(&self, id: u32) -> Option<&super::projects::Workspace> {
        let ws = self.projects.workspace(id).filter(|ws| if ws.temp { ws.named } else { !list::own(ws) })?;
        (self.first_in(ws) == Some(id)).then_some(ws)
    }

    /// The first agent of a workspace in the order of its tabs. No other
    /// program is one for wanting the user.
    pub(super) fn first_in(&self, ws: &super::projects::Workspace) -> Option<u32> {
        let opened = |id: u32| self.parent(id).is_some_and(|parent| ws.terminals.contains(&parent));
        let mut agents = ws.terminals.iter().copied().filter(|&id| self.sidebar.contains(id) && !opened(id) && self.followed(id) && !self.rings(id));
        let first = agents.next()?;
        let Some(second) = agents.next() else { return Some(first) };
        let mut order = Vec::new();
        self.sidebar.rows.iter().for_each(|row| row.terminals(&mut order));
        let at = |id: &u32| order.iter().position(|one| one == id);
        [first, second].into_iter().chain(agents).min_by_key(at)
    }

    /// What a piece of work is called in the list and on its first tab, by its
    /// id: what a new name takes the place of. A branch that has a row beside
    /// its agents' has that one's name, and they have their own.
    pub fn work_name(&self, workspace: &str) -> Option<String> {
        let ws = self.projects.find(workspace)?;
        if self.spreads(ws) {
            return Some(list::branch_name(ws).to_owned());
        }
        let first = self.first_in(ws).filter(|_| !ws.temp && !list::own(ws));
        Some(first.map_or_else(|| ws.name.clone(), |id| self.name(id).into_owned()))
    }

    /// The work that is named with a Terminal, as the first agent of it; and
    /// whether that Terminal has a name of its own, which would stand before
    /// the new one.
    pub fn named_with(&self, id: u32) -> Option<(String, bool)> {
        let ws = self.leads(id).filter(|ws| !ws.temp && !self.spreads(ws))?;
        Some((ws.id.clone(), self.facts.get(&id).is_some_and(|facts| !facts.name.is_empty())))
    }

    /// Whether the computer keeps whose word the name of a piece of work is.
    /// One before 0.50 does not: there its first agent's tab has the name that
    /// a person gives, which stands before every other.
    pub fn keeps_names(&self) -> bool {
        self.sidebar.tells_wrote
    }

    /// The first agent of a piece of work that has one name with it; or where it
    /// is `named` by itself, that alone.
    pub fn first_agent(&self, workspace: &str, named: bool) -> Option<u32> {
        let first = self.projects.find(workspace).filter(|ws| !list::own(ws) && !self.spreads(ws)).and_then(|ws| self.first_in(ws))?;
        (!named || self.facts.get(&first).is_some_and(|facts| !facts.name.is_empty())).then_some(first)
    }

    /// The agent a Terminal runs by the name a person knows it by: the
    /// title of the profile it runs in where that is not the agent's own,
    /// `Claude Code · Work`, else the agent's.
    pub fn agent_named(&self, id: u32) -> Option<&str> {
        let facts = self.facts.get(&id)?;
        let agent = crate::app::new_workspace::agent_title(facts.agent())?;
        Some(self.profile_title(id).unwrap_or(agent))
    }

    /// The profile a Terminal runs in, by its id, where its computer says
    /// one (0.31: the bar shows that account).
    pub fn profile_id(&self, id: u32) -> Option<&str> {
        self.sidebar.profiles.iter().find(|(terminal, _)| *terminal == id).map(|(_, profile)| profile.as_str())
    }

    /// The title of the profile a Terminal runs in, where it is not the
    /// agent's own and the computer lists it.
    pub fn profile_title(&self, id: u32) -> Option<&str> {
        let (_, profile) = self.sidebar.profiles.iter().find(|(terminal, _)| *terminal == id)?;
        self.projects.profiles.as_ref()?.iter().find(|listed| listed.id == *profile).map(|listed| listed.title.as_str())
    }

    /// The profile a Terminal's agent runs in, where its computer lists
    /// profiles: the one it was started in, else the agent's own.
    pub fn profile_of(&self, id: u32) -> Option<&crate::app::new_tab::Profile> {
        let listed = self.projects.profiles.as_ref()?;
        match self.sidebar.profiles.iter().find(|(terminal, _)| *terminal == id) {
            Some((_, profile)) => listed.iter().find(|listed| listed.id == *profile),
            None => {
                let agent = crate::agents::Agent::offered(self.facts.get(&id)?.agent())?;
                listed.iter().find(|listed| listed.id == agent.name())
            }
        }
    }

    /// The colour of the profile a Terminal's agent runs in, where it has
    /// one.
    pub fn profile_hue(&self, id: u32) -> Option<usize> {
        self.profile_of(id)?.colour
    }

    /// The agent a Terminal runs, where it says which.
    pub fn agent_in(&self, id: u32) -> Option<crate::agents::Agent> {
        crate::agents::Agent::offered(self.facts.get(&id)?.agent())
    }

    /// What the Terminal's Agent reports, if it runs one.
    fn agent(&self, id: u32) -> Option<&Facts> {
        self.facts.get(&id).filter(|facts| !facts.status.is_empty())
    }

    /// Whether an Agent's Status was guessed, not reported. A question seen
    /// on its screen is as good as its word, and that one did not wake is no
    /// guess.
    pub fn guessed(&self, id: u32) -> bool {
        self.agent(id).is_some_and(|facts| facts.inferred && facts.message != crate::core::TRUST_QUESTION && facts.sleep != crate::asleep::NOT_WOKEN)
    }

    /// What an Agent last said, or what it asks beside that.
    pub fn message(&self, id: u32) -> &str {
        self.agent(id).map_or("", |facts| match (facts.attention_kind(), facts.questions) {
            ("question" | "waits", _) if !facts.asks_for.is_empty() => facts.attention_message(),
            ("question", 1) => "There’s a question for you",
            ("question", 2..) => "There are questions for you",
            _ => &facts.message,
        })
    }

    /// The Alert sound of Terminal `id`'s current Status, if it needs the user.
    pub fn alert_sound(&self, id: u32) -> Option<super::alerts::Sound> {
        self.agent(id).and_then(|_| self.alert_status(id)).and_then(super::alerts::Sound::of)
    }

    /// What the window draws under its Terminals, on its own color, which
    /// the window is cleared to: the list, the card with its tabs, and the
    /// panel's sections.
    pub fn marks(&self, theme: &Theme) -> Vec<Mark<'_>> {
        let mut marks = Vec::new();
        if self.beside() {
            self.list_marks(theme, &mut marks);
        }
        let over = self.pointer.and_then(|(x, y)| self.foot.at(x, y));
        self.foot.marks(over, theme, &mut marks, self.scale);
        card_face(self.card(), self.scale, theme, &mut marks);
        self.tab_marks(theme, &mut marks);
        if self.panel_over().is_none() {
            self.panel_marks(theme, &mut marks);
        }
        // Nothing of the Terminals shows beside the page over them.
        if self.new_work.is_some() {
            return marks;
        }
        for shown in &self.shown {
            self.header_marks(shown, theme, &mut marks);
        }
        for slot in &self.browsers.slots {
            if let Some(line) = slot.header() {
                self.page_line_marks(slot.key, line, theme, &mut marks);
            }
            if let Some(line) = slot.notice_line() {
                if self.lost.is_some() {
                    self.away_marks(slot.key, line, theme, &mut marks);
                } else {
                    self.pointing_marks(slot.key, line, theme, &mut marks);
                }
            }
        }
        let line = |rect: Rect, across: bool, over: bool, marks: &mut Vec<Mark<'_>>| {
            // Wider under the pointer: that it can be dragged.
            let reach = if over { self.px(1.).max(1) } else { 0 };
            let rect = if across { Rect { x: rect.x - reach, width: rect.width + 2 * reach, ..rect } } else { Rect { y: rect.y - reach, height: rect.height + 2 * reach, ..rect } };
            marks.push(filled(rect, 0., self.scale, if over { tint(theme.accent(), 255) } else { theme.chrome.rule }));
        };
        let pointed = self.pointer.and_then(|(x, y)| self.divider_at(x, y));
        for divider in &self.dividers {
            line(divider.rect, divider.across(), pointed == Some(*divider), &mut marks);
        }
        for slot in self.browsers.slots.iter().filter(|slot| !slot.zoom) {
            line(slot.divider, slot.across(), self.pointer.is_some_and(|(x, y)| slot.grabbed(x, y, self.scale)), &mut marks);
        }
        if let Some(file) = self.file_dock() {
            let width = self.px(1.).max(1);
            let over = self.file_divider().is_some_and(|grip| self.pointer.is_some_and(|(x, y)| grip.contains(x, y)));
            line(Rect { x: file.x - width, width, ..file }, true, over, &mut marks);
        }
        self.zoom_marks(theme, &mut marks);
        self.empty_marks(theme, &mut marks);
        marks
    }

    /// The line over a Pane of a Split: what is in it.
    fn header_marks<'a>(&'a self, shown: &Shown, theme: &Theme, marks: &mut Vec<Mark<'a>>) {
        let header = shown.header;
        // A chat's head is its line: the chat draws it.
        if header.height < self.px(size::HEADER) || self.chat_line(shown.id).is_some() {
            return;
        }
        let front = self.selection() == Some(shown.id);
        let mut p = Paint { marks, scale: self.scale };
        let (icon, ink) = self.icon(shown.id, theme);
        p.sized(Rect { x: header.x + p.px(12.), width: p.px(13.), ..header }, icon, 13., ink);
        let x = header.x + p.px(32.);
        let end = header.x + header.width - p.px(30.);
        let ink = if front { theme.chrome.label } else { theme.chrome.secondary };
        p.text(Rect { x, width: end - x, ..header }, &self.pane_title(shown.id), Style::Helper, Align::Start, ink);
    }

    /// What a page shows before its title: a red dot while it is recorded,
    /// the star of an agent working with it, or the globe.
    pub(super) fn page_icon(&self, key: u32, r: Rect, points: f64, marked: bool, theme: &Theme, marks: &mut Vec<Mark<'_>>) {
        let mut p = Paint { marks, scale: self.scale };
        if self.browsers.recording(key) {
            let side = p.px(8.);
            let dot = Rect { x: r.x + (r.width - side) / 2, y: r.y + (r.height - side) / 2, width: side, height: side };
            p.fill(dot, 4., tint(theme.chrome.status[4], 255));
        } else if self.is_elsewhere(key) {
            p.sized(r, Icon::Browser, points, theme.chrome.tertiary);
        } else if !self.browsers.agents(key).is_empty() {
            p.sized(r, Icon::Agent, points - 1., theme.accent());
        } else if !(marked && self.page_profile_mark(key, r, points, theme, p.marks)) {
            p.sized(r, Icon::Browser, points, theme.chrome.secondary);
        }
    }

    /// The agents working with a page, by the names their programs have; of
    /// one that another window shows, where that is.
    pub(super) fn page_agents(&self, key: u32) -> String {
        if let Some(place) = self.page_place(key) {
            return place;
        }
        let name = |id: u32| {
            let mut at = id;
            loop {
                match self.facts.get(&at).map(Facts::app).filter(|app| !app.is_empty()) {
                    Some(app) => return app.to_owned(),
                    None => match self.sidebar.helpers.parent(at) {
                        Some(parent) => at = parent,
                        None => return self.name(id).into_owned(),
                    },
                }
            }
        };
        let mut names: Vec<String> = Vec::new();
        for &id in self.browsers.agents(key) {
            let name = name(id);
            if !names.contains(&name) {
                names.push(name);
            }
        }
        names.join(", ")
    }

    /// Where the line over a page beside a Terminal has its profile, the
    /// button that fills the window with it, its menu and its cross, from left
    /// to right.
    fn page_buttons(&self, key: u32, line: Rect) -> Vec<(Button, Rect)> {
        let side = self.px(20.);
        let close = Rect { x: line.x + line.width - side - self.px(6.), y: line.y + (line.height - side) / 2, width: side, height: side };
        let before = |r: Rect, width: i32| Rect { x: r.x - width - self.px(2.), width, ..r };
        let fill = before(before(close, side), side);
        let profile = self.profile_on_line(key, line).map(|width| (Button::PageProfile(key), before(fill, width)));
        profile.into_iter().chain([(self.fill_button(key), fill), (Button::PageMenu(key), before(close, side)), (Button::Close(key), close)]).collect()
    }

    /// The line over a page beside a Terminal: what it is, who works with
    /// it, its menu and its cross.
    fn page_line_marks<'a>(&'a self, key: u32, line: Rect, theme: &Theme, marks: &mut Vec<Mark<'a>>) {
        let buttons = self.page_buttons(key, line);
        let first = buttons[0].1.x;
        // Its profile is said by the button of it, where that is there.
        let marked = !matches!(buttons[0].0, Button::PageProfile(_));
        self.page_icon(key, Rect { x: line.x + self.px(12.), width: self.px(13.), ..line }, 13., marked, theme, marks);
        let front = self.selection() == Some(key);
        let x = line.x + self.px(32.);
        let end = self.draw_page_marks(key, line, first - self.px(4.), theme, marks).min(first - self.px(6.));
        let ink = if front { theme.chrome.label } else { theme.chrome.secondary };
        let who = self.page_agents(key);
        let wide = self.wide(Style::Helper, &self.name(key));
        self.draw_page_title(key, Rect { x, width: (end - x).min(wide + 1), ..line }, Style::Helper, ink, marks);
        if !who.is_empty() && x + wide + self.px(6.) < end {
            let mut p = Paint { marks, scale: self.scale };
            let at = x + wide + self.px(6.);
            p.text(Rect { x: at, width: end - at, ..line }, &who, Style::Helper, Align::Start, theme.chrome.tertiary);
        }
        for (button, at) in buttons {
            match button {
                Button::PageProfile(_) => self.profile_marks(key, at, theme, marks),
                _ => self.button_mark(button, at, if button == Button::PageMenu(key) { 14. } else { 13. }, theme, marks),
            }
        }
    }

    /// Where a name is written while it is changed: in its row, on its tab or
    /// on the line over its Pane, with room for a longer one.
    pub fn name_place(&self, what: &Named) -> Option<(Rect, Style)> {
        let least = self.px(150.);
        match what {
            Named::Workspace(id) => Some((self.row_name(&self.list.active, id).or_else(|| self.own_name_field(id))?, Style::Tab)),
            Named::Row(id) => Some((self.agent_name(&self.list.active, *id)?, Style::Tab)),
            Named::There(computer, crate::rows::Row::Workspace(id)) => Some((self.row_name(computer, id)?, Style::Tab)),
            Named::There(computer, crate::rows::Row::Terminal(id)) => Some((self.agent_name(computer, *id)?, Style::Tab)),
            Named::Tab(id) => {
                // On a chat's head, where its name is.
                if let Some(line) = self.chat_line(*id) {
                    let width = (line.more.x - line.title.x - self.px(8.)).min(self.px(260.)).max(least.min(line.more.x - line.title.x));
                    return Some((Rect { width, ..line.title }, Style::Tab));
                }
                let line = self.panes_in_sight().iter().find(|shown| shown.id == *id && shown.header.height >= self.px(size::HEADER));
                if let Some(shown) = line {
                    let r = shown.header;
                    let x = r.x + self.px(26.);
                    let width = (r.width - self.px(34.)).min(self.px(260.));
                    return Some((Rect { x, y: r.y + self.px(2.), width, height: r.height - self.px(4.) }, Style::Helper));
                }
                let tab = self.tab_rect(*id)?;
                let x = tab.x + self.px(26.);
                let most = self.main_area().x + self.main_area().width - self.px(8.) - x;
                let width = (tab.width - self.px(30.)).max(least).min(most);
                Some((Rect { x, y: tab.y + self.px(2.), width, height: tab.height - self.px(4.) }, Style::Tab))
            }
        }
    }

    /// A window with nothing open says what can be started.
    fn empty_marks(&self, theme: &Theme, marks: &mut Vec<Mark<'_>>) {
        let buttons = self.empty_buttons();
        let Some(&(_, first)) = buttons.first() else { return };
        let c = &theme.chrome;
        let area = self.main_area();
        let mut p = Paint { marks, scale: self.scale };
        let title = match self.holds {
            Holds::Workspace(_) => "Start something",
            Holds::Everything if self.projects.saved().next().is_none() => "Open a project to start",
            _ => "Start something, or pick a workspace",
        };
        p.text(Rect { y: first.y - p.px(44.), height: p.px(24.), ..area }, title, Style::Dialog, Align::Center, c.label);
        for (at, (button, r)) in buttons.into_iter().enumerate() {
            // "New Tab…" stays lit while what it opened is there.
            let over = super::look::lit(r, self.pointer.is_some_and(|(x, y)| r.contains(x, y))) || self.lit.get() == Some(button);
            let kind = if at == 0 { super::look::Kind::Main } else { super::look::Kind::Plain };
            super::look::button(&mut p, r, Self::empty_words(button), None, kind, super::look::State::hover(over), theme);
        }
    }

    /// What is drawn over the Terminals: the Panes keys do not go to, faded
    /// toward the window; the list, where it lies over a narrow window; and
    /// what is being dragged, with where it would go.
    pub fn over(&self, theme: &Theme) -> Vec<Mark<'_>> {
        let c = &theme.chrome;
        let focus = self.selection();
        let mut marks = Vec::new();
        let covered = self.new_work.is_some();
        if self.shown.len() + self.browsers.slots.len() > 1 && !covered {
            for shown in self.shown.iter().filter(|shown| focus != Some(shown.id)) {
                marks.push(filled(shown.part, 0., self.scale, tint(c.window, c.dim)));
            }
        }
        // Over the fading: as clear as the one keys go to.
        if let Some(shown) = self.shown.iter().find(|shown| self.pointer.is_some_and(|(x, y)| shown.part.contains(x, y))).filter(|_| !covered)
            && let Some(r) = self.pane_close(shown)
        {
            self.button_mark(Button::Close(shown.id), r, 13., theme, &mut marks);
        }
        self.list_over(theme, &mut marks);
        // The window's own buttons over all: also over the list that lies
        // over a narrow window, and over the panel's.
        self.frame_marks(theme, &mut marks);
        if let Some(drag) = self.drag {
            let [r, g, b] = theme.accent();
            match drag.drop {
                Some(Drop::Pane { zone, .. }) => marks.push(filled(zone, 8., self.scale, [r, g, b, 0x33])),
                Some(Drop::Tab { .. }) if let Some((_, line)) = self.tab_slot(&drag, drag.at) => marks.push(filled(line, 1., self.scale, [r, g, b, 255])),
                _ => {}
            }
            let height = self.px(size::TAB);
            let rect = Rect { x: drag.at.0 as i32 - drag.width / 2, y: drag.at.1 as i32 - height / 2, width: drag.width, height };
            let (width, soft, radius) = (rect.width as u16, self.px(14.) as u16, self.px(8.) as u16);
            marks.push(Mark::Shadow { x: rect.x, y: rect.y + self.px(5.), width, height: height as u16, radius, soft, color: c.shadow });
            marks.push(filled(rect, 8., self.scale, tint(c.lifted, 255)));
            self.tab_face(&if drag.whole { self.split_of(drag.id) } else { vec![drag.id] }, rect, c.label, theme, &mut marks);
        }
        marks
    }

    /// The list where it lies over a narrow window: over its Terminals, and
    /// over a page, a file or a diff that is drawn after them.
    pub fn list_over(&self, theme: &Theme, marks: &mut Vec<Mark<'_>>) {
        if !(self.narrow() && self.peeking) {
            return;
        }
        let c = &theme.chrome;
        let rect = Rect { x: 0, y: 0, width: self.side(), height: self.above() };
        let soft = self.px(24.) as u16;
        let behind = Rect { x: rect.width, width: self.size.0 as i32 - rect.width, ..rect };
        marks.push(filled(behind, 0., self.scale, tint(c.window, c.dim)));
        marks.push(Mark::Shadow { x: 0, y: 0, width: rect.width as u16, height: rect.height as u16, radius: 0, soft, color: [0, 0, 0, 0x60] });
        marks.push(filled(rect, 0., self.scale, tint(c.window, 255)));
        self.list_marks(theme, marks);
        marks.push(filled(Rect { x: rect.width - self.px(1.).max(1), width: self.px(1.).max(1), ..rect }, 0., self.scale, c.edge));
    }

    /// A button, under the pointer or not.
    fn button_mark(&self, button: Button, at: Rect, points: f64, theme: &Theme, marks: &mut Vec<Mark<'_>>) {
        let c = &theme.chrome;
        // Lit too while the menu it opened is open.
        let over = super::look::lit(at, self.pointer.is_some_and(|(x, y)| at.contains(x, y))) || self.lit.get() == Some(button);
        let mut p = Paint { marks, scale: self.scale };
        if over {
            p.fill(at, 7., c.tab);
        }
        p.sized(at, button.icon(), points, if over { c.label } else { c.secondary });
    }

    /// Where everything is, a line each: a word for what it is, its name,
    /// its rectangle in pixels and what it says.
    pub fn describe(&self) -> String {
        use std::fmt::Write as _;
        let mut text = String::new();
        self.describe_list(&mut text);
        self.foot.describe(&mut text);
        if let Some(panel) = self.panel() {
            let _ = writeln!(text, "panel {} {panel}", if self.panel_over().is_some() { "over" } else { "right" });
        }
        if let Some(edge) = self.edge() {
            let _ = writeln!(text, "edge sidebar {edge}");
        }
        let _ = writeln!(text, "card window {}", self.card());
        self.describe_frame(&mut text);
        self.describe_tabs(&mut text);
        for (button, rect) in self.sections().into_iter().chain(self.empty_buttons()) {
            let _ = writeln!(text, "button {} {rect}", button.name());
        }
        if let Some(page) = self.browsers.active {
            let _ = writeln!(text, "browser-focus {page}");
        }
        self.describe_page_marks(&mut text);
        for key in self.browsers.keys() {
            let (page, dock) = (self.browsers.page(key).unwrap_or_default(), self.browsers.dock_of(key));
            let place = match dock {
                Some(Dock::Beside(terminal)) => format!("beside {terminal}"),
                _ => "tab".into(),
            };
            let mark = if self.browsers.recording(key) { " recording" } else { "" };
            let who = self.page_agents(key);
            let _ = writeln!(text, "page {key} {page} {place}{mark} |{}{who}", if who.is_empty() { "" } else { " " });
            if let Some(tip) = self.page_there_tip(key) {
                let _ = writeln!(text, "page-elsewhere {key} {tip}");
            }
        }
        self.describe_zoom(&mut text);
        for shown in self.shown.iter().filter(|shown| shown.header.height > 0) {
            let _ = writeln!(text, "header {} {}", shown.id, self.line_of(shown));
            if let Some(rect) = self.pane_close(shown) {
                let _ = writeln!(text, "button {}.close {rect}", shown.id);
            }
        }
        for slot in &self.browsers.slots {
            let _ = writeln!(text, "browser-pane {} {}{}", slot.page, slot.page_rect(), if self.browsers.covered { " covered" } else { "" });
            if let Some(line) = slot.header() {
                let _ = writeln!(text, "header {} {line}", slot.key);
                for (button, at) in self.page_buttons(slot.key, line) {
                    let _ = writeln!(text, "button {} {at}", button.name());
                }
            }
            if slot.line > 0 && !slot.zoom {
                let _ = writeln!(text, "browser-divider {} {}", slot.page, slot.divider);
            }
        }
        // On that side of the part a Terminal ends.
        for divider in &self.dividers {
            let _ = writeln!(text, "divider {}.{} {}", divider.id, side_name(divider.side), divider.rect);
        }
        // Where what is dragged would go.
        match self.drag.and_then(|drag| drag.drop) {
            Some(Drop::Tab { at }) => {
                let line = self.drag.and_then(|drag| self.tab_slot(&drag, drag.at)).map(|(_, r)| r);
                let _ = writeln!(text, "drop {at} {}", line.unwrap_or_default());
            }
            Some(Drop::Pane { target, side, zone }) => {
                let _ = writeln!(text, "drop {target}.{} {zone}", side_name(side));
            }
            None => {}
        }
        text
    }
}

/// Where the home folder of `path` most likely is, on a computer that does
/// not tell it.
pub(super) fn home_of(path: &str) -> &str {
    let deep = match path.split('/').nth(1) {
        Some("root") => 2,
        Some("Users" | "home") if path.split('/').nth(2).is_some_and(|name| !name.is_empty() && name != "Shared") => 3,
        _ => return "",
    };
    path.match_indices('/').nth(deep - 1).map_or(path, |(end, _)| &path[..end])
}

/// The card everything is worked on in: a hairline edge, then its face, of
/// the Terminals' background.
fn card_face(card: Rect, scale: f64, theme: &Theme, marks: &mut Vec<Mark<'_>>) {
    let edge = ((0.5 * scale).round() as i32).max(1);
    let ring = Rect { x: card.x - edge, y: card.y - edge, width: card.width + 2 * edge, height: card.height + 2 * edge };
    marks.push(filled(ring, size::RADIUS + 0.5, scale, theme.chrome.edge));
    marks.push(filled(card, size::RADIUS, scale, tint(theme.background, 255)));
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

#[cfg(test)]
mod tests {
    use super::*;
    use desktop::font::Font;

    pub(super) fn glyphs(scale: f64) -> Glyphs {
        Glyphs::new(Font::monospaced(13.0).expect("monospaced font"), scale)
    }

    /// The rectangle a line of the scene starting with `words` gives.
    pub(super) fn place(bar: &Bar, words: &str) -> Option<Rect> {
        let scene = bar.describe();
        let line = scene.lines().find_map(|line| line.strip_prefix(words)?.strip_prefix(' '))?;
        let n: Vec<i32> = line.split(' ').map_while(|n| n.parse().ok()).take(4).collect();
        Some(Rect { x: n[0], y: n[1], width: n[2], height: n[3] })
    }

    pub(super) fn middle(rect: Rect) -> (f64, f64) {
        (f64::from(rect.x) + f64::from(rect.width) / 2., f64::from(rect.y) + f64::from(rect.height) / 2.)
    }

    /// A window with these Terminals, all in one folder, each its own tab.
    pub(super) fn window(ids: &[u32], size: (usize, usize)) -> Bar {
        let mut bar = Bar::new(Shared::default());
        bar.sidebar.rows = ids.iter().map(|&id| Node::Terminal(id)).collect();
        bar.projects.preview(ids.iter().map(|&id| (id, id, "/Code/orbit".into())));
        bar.look_at(ids[0]);
        bar.lay_out(size, 1.0);
        bar.measure(&mut glyphs(1.0));
        bar
    }

    /// A page opened from Terminal 1 as a tab, titled.
    fn with_page(size: (usize, usize)) -> (Bar, u32) {
        let mut bar = window(&[1, 2], size);
        let (key, front) = bar.open_page(700, 1, Opening::Tab);
        assert!(front);
        bar.browsers.set_title(700, "Orbit · Flight control", None);
        bar.lay_out(size, 1.0);
        (bar, key)
    }

    /// Drags a tab or Pane to a point and lets go of it there.
    fn drag(bar: &mut Bar, id: u32, to: (f64, f64), whole: bool) -> (Vec<Request>, Option<u32>) {
        bar.start_drag(id, (600., 400.), whole);
        bar.drag_to(to);
        bar.end_drag()
    }

    /// The order of the list goes by when a person last wrote somewhere: a
    /// time that is told twice has to be the same time.
    #[test]
    fn a_time_told_twice_is_the_same_time_whatever_the_clocks_do_meanwhile() {
        let at = |told: &mut Told, clock: u64, wrote: u64, now: u64| {
            let one = crate::rows::Wrote { kind: crate::rows::Place::Terminal, key: "1".into(), wrote, looked: 0 };
            told.put_right(Sidebar { clock, wrote: vec![one], tells_wrote: true, ..Sidebar::default() }, now).wrote[0].wrote
        };
        // One clock: what is told takes a moment to come, now more and now
        // less of it.
        let mut here = Told::default();
        assert_eq!([(5000, 5000), (5010, 5011), (5020, 5020), (5030, 5032)].map(|(clock, now)| at(&mut here, clock, 4900, now)), [4900; 4]);
        // An hour before this one: what was written there a hundred seconds
        // ago was so by this clock too, and is each time it is told.
        let mut ahead = Told::default();
        assert_eq!([(8600, 5000), (8610, 5011), (8620, 5019)].map(|(clock, now)| at(&mut ahead, clock, 8500, now)), [4900; 3]);
        // Its clock is set meanwhile.
        assert_eq!(at(&mut ahead, 5040, 4940, 5040), 4940);
        // And one behind this one.
        let mut behind = Told::default();
        assert_eq!([(1400, 5000), (1410, 5009)].map(|(clock, now)| at(&mut behind, clock, 1300, now)), [4900; 2]);
        // This computer slept for hours over what was told, and hears it as it
        // wakes: nobody wrote there just now. Nor does it wake for a moment
        // over the next one, hours later.
        let mut slept = Told::default();
        assert_eq!([(5000, 5000), (5100, 19_580), (5130, 19_600), (9000, 30_000), (30_010, 30_011)].map(|(clock, now)| at(&mut slept, clock, 4900, now)), [4900; 5]);
        // The clock here is set an hour on: the next that says so is believed
        // once some time went by, or the first on a new link at once.
        assert_eq!([(30_100, 33_700), (30_130, 33_730), (30_200, 33_800)].map(|(clock, now)| at(&mut slept, clock, 30_000, now)), [30_000, 30_000, 33_600]);
        slept.clock = None;
        assert_eq!(at(&mut slept, 30_300, 30_000, 30_300), 30_000);
        slept.clock = None;
        assert_eq!(at(&mut slept, 30_400, 30_000, 37_600), 37_200);
    }

    #[test]
    fn a_page_is_a_tab_of_the_workspace_that_fills_the_card_with_its_menu_in_the_strip() {
        let (mut bar, key) = with_page((1800, 900));
        assert_eq!(bar.tab_order(), [1, 2, key]);
        assert_eq!(bar.ids(), [1, 2, key]);
        bar.look_at(key);
        assert_eq!((bar.selection(), bar.focus()), (Some(key), Some(1)));
        assert!(bar.panes().is_empty());
        let slot = bar.browsers.slots[0];
        assert_eq!((slot.page, slot.page_rect(), slot.header()), (700, bar.main_area(), None));
        let scene = bar.describe();
        assert!(scene.contains(&format!("\ntab {key} ")) && scene.contains(" front Orbit · Flight control\n"), "{scene}");
        let menu = place(&bar, &format!("button {key}.page-menu")).unwrap();
        assert_eq!(bar.button_at(middle(menu).0, middle(menu).1), Some(Button::PageMenu(key)));
        // Back to a Terminal the page waits in its tab, the menu goes.
        bar.look_at(2);
        assert!(bar.browsers.slots.is_empty() && place(&bar, &format!("button {key}.page-menu")).is_none());
        assert_eq!(bar.last_page(), Some(700));
    }

    #[test]
    fn a_line_over_a_terminal_has_room_of_its_own_and_none_where_little_is_left_for_the_cells() {
        let size = (1100, 700);
        let mut bar = window(&[1, 2], size);
        let before = bar.panes()[0].room;
        assert_eq!(bar.panes()[0].notice.height, 0);
        // Asked once: the same Terminal again changes nothing.
        assert!(bar.line_over(Some(1)) && !bar.line_over(Some(1)));
        bar.lay_out(size, 1.0);
        let (notice, room) = (bar.panes()[0].notice, bar.panes()[0].room);
        assert_eq!((notice.height, notice.y), (34, bar.main_area().y));
        assert_eq!((room.y, room.height), (before.y + 34, before.height - 34));
        assert_eq!(bar.panes()[0].under_line().y, notice.y + notice.height);
        // Another Terminal in front has all of its room.
        bar.look_at(2);
        bar.lay_out(size, 1.0);
        assert_eq!((bar.panes()[0].notice.height, bar.panes()[0].room), (0, before));
        // A window so low that the line would leave next to nothing.
        bar.look_at(1);
        bar.lay_out((1100, 170), 1.0);
        assert!(bar.panes()[0].part.height <= 3 * 34, "{:?}", bar.panes()[0].part);
        assert_eq!(bar.panes()[0].notice.height, 0);
        bar.lay_out(size, 1.0);
        assert!(bar.line_over(None));
        bar.lay_out(size, 1.0);
        assert_eq!(bar.panes()[0].room, before);
        // The same for one whose agent asks what only its chat shows.
        assert!(bar.lines_over(vec![2, 1]) && !bar.lines_over(vec![2, 1]));
        bar.lay_out(size, 1.0);
        assert_eq!((bar.panes()[0].notice, bar.panes()[0].room), (notice, room));
        assert!(bar.lines_over(Vec::new()));
        bar.lay_out(size, 1.0);
        assert_eq!(bar.panes()[0].room, before);
    }

    #[test]
    fn a_narrow_tab_of_a_page_keeps_its_errors_and_its_name_and_lets_its_sound_go() {
        let (mut bar, key) = with_page((1800, 900));
        let marks = |bar: &Bar, width: i32| -> Vec<Button> {
            let tab = Rect { x: 10, y: 0, width, height: 28 };
            bar.page_marks(key, tab, tab.x + width - 26).into_iter().map(|(button, _)| button).collect()
        };
        bar.browsers.set_state(700, r#"{"sound":true,"errors":2}"#);
        assert_eq!(marks(&bar, 220), [Button::PageErrors(key), Button::PageSound(key)]);
        assert_eq!(marks(&bar, 130), [Button::PageErrors(key)]);
        // Alone, it has its room.
        bar.browsers.set_state(700, r#"{"errors":0}"#);
        assert_eq!(marks(&bar, 130), [Button::PageSound(key)]);
    }

    #[test]
    fn a_page_in_front_has_its_menu_in_one_button_at_every_width() {
        for editor in [None, Some("VS Code")] {
            let (mut bar, key) = with_page((1800, 900));
            bar.set_editor(editor);
            bar.look_at(key);
            let mut folded = 0;
            for width in (420..=1800).rev().step_by(10) {
                bar.lay_out((width, 900), 1.0);
                bar.measure(&mut glyphs(1.0));
                let own = place(&bar, &format!("button {key}.page-menu")).is_some();
                // Its own "…", or the one Open In folds into, which knows
                // that it has the page's rows: never both, never neither.
                assert_eq!(own, bar.page_folded().is_none(), "{editor:?} at {width}: {}", bar.describe());
                assert_eq!(own, place(&bar, "button actions.folded").is_none(), "{editor:?} at {width}: {}", bar.describe());
                folded += usize::from(!own);
            }
            assert_eq!(folded > 0, editor.is_some());
            // A Terminal in front: the one button has nothing of a page.
            bar.look_at(2);
            assert_eq!(bar.page_folded(), None);
        }
    }

    #[test]
    fn a_link_opens_beside_its_terminal_where_both_keep_480_points_and_else_as_a_tab_after_it() {
        let mut bar = window(&[1, 2], (1800, 900));
        assert!(bar.main_area().width >= 961, "{:?}", bar.main_area());
        let (key, front) = bar.open_page(700, 1, Opening::Link(1));
        assert!(front);
        assert_eq!((bar.browsers.host(key), bar.split_of(1)), (Some(1), vec![1, key]));
        bar.look_at(key);
        assert_eq!(bar.focus(), Some(1));
        let slot = bar.browsers.slots[0];
        let line = slot.header().unwrap();
        assert_eq!(line.height, 26);
        assert_eq!(bar.panes()[0].part.x + bar.panes()[0].part.width + 1, slot.frame.x);
        assert_eq!(place(&bar, &format!("header {key}")), Some(line));
        assert_eq!(bar.header_at(middle(line).0, middle(line).1), Some(key));
        let cross = place(&bar, &format!("button {key}.close")).unwrap();
        assert_eq!(bar.button_at(middle(cross).0, middle(cross).1), Some(Button::Close(key)));
        // A document over both has nothing of theirs to press.
        let more = place(&bar, &format!("button {key}.page-menu")).unwrap();
        assert_eq!(bar.button_at(middle(more).0, middle(more).1), Some(Button::PageMenu(key)));
        let file = documents::Document { key: 9, review: false, pull: false, path: "/Code/orbit/README.md".into(), edited: false, active: true, split: None };
        bar.set_documents(vec![file]);
        assert_eq!([cross, more].map(|r| bar.button_at(middle(r).0, middle(r).1)), [None, None]);
        bar.set_documents(Vec::new());
        // The tab goes by the Terminal's name, and its cross closes the
        // Terminal alone.
        assert!(bar.describe().contains("\ntab 1 ") && !bar.describe().contains("· Orbit"), "{}", bar.describe());
        let tab = place(&bar, "tab 1").unwrap();
        let (x, y) = (tab.x + tab.width - 12, middle(tab).1);
        assert_eq!(bar.button_at(f64::from(x), y), Some(Button::Close(1)));
        // Too narrow for both: a tab right after the Terminal's.
        let mut narrow = window(&[1, 2], (1100, 700));
        let (other, _) = narrow.open_page(701, 1, Opening::Link(1));
        assert_eq!(narrow.browsers.host(other), None);
        assert_eq!(narrow.tab_order(), [1, other, 2]);
    }

    #[test]
    fn an_agents_page_never_comes_in_front_nor_takes_the_place_of_one_beside_its_terminal() {
        let mut bar = window(&[1, 2], (1800, 900));
        let (first, front) = bar.open_page(700, 2, Opening::Agent { background: false });
        assert!(!front);
        assert_eq!((bar.browsers.host(first), bar.selection()), (Some(2), Some(1)));
        let (second, front) = bar.open_page(701, 2, Opening::Agent { background: false });
        assert!(!front);
        assert_eq!((bar.browsers.host(first), bar.browsers.host(second)), (Some(2), None));
        assert_eq!(bar.tab_order(), [1, 2, second]);
        let (third, _) = bar.open_page(702, 1, Opening::Agent { background: true });
        assert_eq!(bar.browsers.host(third), None);
        assert_eq!(bar.tab_order(), [1, third, 2, second]);
        // A page a page opened comes right after it, in front if it was.
        bar.look_at(second);
        let (popup, front) = bar.open_page(703, second, Opening::After(second));
        assert!(front);
        assert_eq!(bar.tab_order(), [1, third, 2, second, popup]);
        assert_eq!(bar.browsers.opener(popup), Some(2));
        // A page opened from a page, and one from that: their Terminal.
        let (child, _) = bar.open_page(704, popup, Opening::Tab);
        let (grandchild, _) = bar.open_page(705, child, Opening::Tab);
        assert_eq!((bar.browsers.opener(child), bar.browsers.opener(grandchild)), (Some(2), Some(2)));
    }

    #[test]
    fn a_page_put_beside_a_terminal_sends_the_one_there_to_the_tab_after_it_and_outlives_it() {
        let mut bar = window(&[1, 2], (1800, 900));
        let (first, _) = bar.open_page(700, 1, Opening::Link(1));
        let (second, _) = bar.open_page(701, 1, Opening::Tab);
        bar.look_at(second);
        assert_eq!(bar.page_beside(second), Some(1));
        assert_eq!((bar.browsers.host(second), bar.browsers.host(first)), (Some(1), None));
        assert_eq!(bar.workspace_tabs(), [vec![1, second], vec![first], vec![2]]);
        bar.page_to_tab(second);
        assert_eq!(bar.workspace_tabs(), [vec![1], vec![second], vec![first], vec![2]]);
        // The Terminal it stood beside closes: the page stays, a tab.
        bar.page_beside(first);
        bar.sidebar.rows = vec![Node::Terminal(2)];
        bar.browsers.retain(|id| id == 2);
        bar.lay_out((1800, 900), 1.0);
        assert_eq!(bar.browsers.host(first), None);
        assert!(bar.browsers.page(first).is_some() && bar.browsers.page(second).is_some());
    }

    #[test]
    fn a_page_tab_dragged_onto_a_terminal_stands_beside_it_and_by_its_line_goes_back_to_the_strip() {
        let (mut bar, key) = with_page((1800, 900));
        bar.look_at(2);
        let pane = bar.panes()[0].part;
        let (requests, selection) = drag(&mut bar, key, (f64::from(pane.x + 4), middle(pane).1), true);
        assert!(requests.is_empty());
        assert_eq!(selection, Some(key));
        assert_eq!(bar.browsers.host(key), Some(2));
        bar.look_at(key);
        assert_eq!(bar.split_ids(), [key, 2]);
        assert_eq!(bar.browsers.slots[0].side, Side::Left);
        // Never beside another page.
        let (other, _) = bar.open_page(701, 2, Opening::Tab);
        bar.look_at(key);
        let web = bar.browsers.slots[0].frame;
        bar.start_drag(other, middle(web), true);
        assert_eq!(bar.drag.unwrap().drop, None);
        bar.cancel_drag();
        bar.look_at(key);
        // Let go of after the last tab, it comes last.
        let last = place(&bar, &format!("tab {other}")).unwrap();
        let (requests, _) = drag(&mut bar, key, (f64::from(last.x + last.width - 2), middle(last).1), false);
        assert!(requests.is_empty());
        assert_eq!(bar.browsers.host(key), None);
        assert_eq!(bar.tab_order(), [1, 2, other, key]);
        let first = place(&bar, "tab 1").unwrap();
        drag(&mut bar, key, (f64::from(first.x + 2), middle(first).1), true);
        assert_eq!(bar.tab_order(), [key, 1, 2, other]);
    }

    #[test]
    fn a_terminal_let_go_of_on_a_page_tab_takes_its_place_with_the_page_beside_it() {
        let (mut bar, key) = with_page((1800, 900));
        bar.look_at(key);
        let web = bar.browsers.slots[0].frame;
        let (requests, selected) = drag(&mut bar, 1, (f64::from(web.x + 10), 440.0), true);
        assert_eq!(selected, Some(1));
        assert!(matches!(requests.as_slice(), [Request::Tab { id: 1, at: 2 }]), "{requests:?}");
        assert_eq!((bar.browsers.host(key), bar.browsers.slots.is_empty()), (Some(1), false));
    }

    #[test]
    fn the_strip_shows_the_pages_of_the_workspace_in_front_alone() {
        let mut bar = Bar::new(Shared::default());
        bar.sidebar.rows = vec![Node::Terminal(1), Node::Terminal(2)];
        bar.projects.preview([(1, 1, "/Code/orbit".into()), (2, 2, "/Code/atlas".into())].into_iter());
        bar.look_at(1);
        bar.lay_out((1800, 900), 1.0);
        let (orbit, _) = bar.open_page(700, 1, Opening::Tab);
        let (atlas, _) = bar.open_page(701, 2, Opening::Tab);
        assert_eq!(bar.tab_order(), [1, orbit]);
        // A page of another workspace brings it in front.
        bar.look_at(atlas);
        assert_eq!((bar.focus(), bar.tab_order()), (Some(2), vec![2, atlas]));
        assert_eq!(bar.last_page(), Some(701));
    }

    #[test]
    fn whatever_is_said_of_a_workspace_a_tab_a_page_or_a_pull_request_makes_another_edition() {
        let told = Shared::default();
        let mut bar = Bar::new(told.clone());
        bar.sidebar.rows = vec![Node::Terminal(1), Node::Terminal(2)];
        bar.projects.preview([(1, 1, "/Code/orbit".into()), (2, 2, "/Code/atlas".into())].into_iter());
        bar.look_at(1);
        bar.lay_out((1800, 900), 1.0);
        let mut last = bar.edition();
        let mut changed = |bar: &Bar, what: &str| {
            let now = bar.edition();
            assert_ne!(now, std::mem::replace(&mut last, now), "{what}");
            assert_eq!(now, bar.edition(), "{what}: looked at twice");
        };
        // What a tab does and says.
        {
            let mut t = lock(&told);
            t.facts.insert(1, Facts { id: 1, title: "Fix the burns".into(), program: "codex".into(), ..Facts::default() });
            t.sidebar.rows = vec![Node::Terminal(1), Node::Terminal(2)];
            t.changed = true;
        }
        bar.take();
        changed(&bar, "a tab's title");
        bar.projects.workspaces[1].name = "Atlas maps".into();
        changed(&bar, "a workspace's name");
        bar.projects.workspaces.pop();
        changed(&bar, "a workspace gone");
        bar.look_at(2);
        changed(&bar, "another tab in front");
        let mark = |title: &str| super::super::pull_marks::Mark { number: 12, title: title.into(), state: "open".into(), ..Default::default() };
        let id = bar.projects.workspaces[0].id.clone();
        bar.pulls.insert(id.clone(), mark("Skip idle frames"));
        changed(&bar, "a pull request");
        bar.pulls.insert(id.clone(), mark("Skip frames that are idle"));
        changed(&bar, "its title");
        bar.pulls.insert(id, super::super::pull_marks::Mark { checks: "failing".into(), ..mark("Skip frames that are idle") });
        changed(&bar, "its checks");
        bar.open_page(700, 1, Opening::Tab);
        changed(&bar, "a page");
        bar.browsers.set_title(700, "Docs", None);
        changed(&bar, "a page's title");
        bar.leaving.insert("orbit".into());
        changed(&bar, "a workspace on its way out");
    }

    #[test]
    fn a_page_opened_before_the_projects_are_read_stays_among_the_tabs_of_its_terminal() {
        let mut bar = Bar::new(Shared::default());
        bar.sidebar.rows = vec![Node::Terminal(1), Node::Terminal(2), Node::Terminal(3)];
        bar.projects.preview([(1, 1, "/Code/orbit".into()), (2, 2, "/Code/orbit".into()), (3, 3, "/Code/atlas".into())].into_iter());
        bar.look_at(1);
        bar.lay_out((1800, 900), 1.0);
        let (orbit, _) = bar.open_page(700, 1, Opening::Tab);
        let (atlas, _) = bar.open_page(701, 3, Opening::Tab);
        bar.look_at(orbit);
        // The projects are read: the same folders, under ids of their own.
        for ws in &mut bar.projects.workspaces {
            ws.id = format!("read-{}", ws.name);
        }
        bar.lay_out((1800, 900), 1.0);
        assert_eq!((bar.selection(), bar.tab_order()), (Some(orbit), vec![1, 2, orbit]));
        assert_eq!(bar.last_page(), Some(700));
        assert!(bar.in_one_folder(orbit, 1) && bar.in_one_folder(atlas, 3));
        // It stays where it was opened when its Terminal closes.
        bar.sidebar.rows.remove(0);
        bar.projects.workspaces[0].terminals.retain(|&id| id != 1);
        bar.projects.index();
        bar.lay_out((1800, 900), 1.0);
        assert!(bar.in_one_folder(orbit, 2));
    }

    #[test]
    fn a_page_left_in_front_before_the_projects_are_read_comes_back_with_its_workspace_also_without_its_terminal() {
        let mut bar = Bar::new(Shared::default());
        bar.sidebar.rows = vec![Node::Terminal(1), Node::Terminal(2), Node::Terminal(3)];
        bar.projects.preview([(1, 1, "/Code/orbit".into()), (2, 2, "/Code/orbit".into()), (3, 3, "/Code/atlas".into())].into_iter());
        bar.look_at(1);
        bar.lay_out((1800, 900), 1.0);
        let (page, _) = bar.open_page(700, 1, Opening::Tab);
        bar.look_at(page);
        bar.look_at(3);
        // The Terminal that opened it closes, and then the projects are read.
        bar.sidebar.rows.remove(0);
        for ws in &mut bar.projects.workspaces {
            ws.id = format!("read-{}", ws.name);
            ws.terminals.retain(|&id| id != 1);
        }
        bar.projects.index();
        bar.lay_out((1800, 900), 1.0);
        assert!(bar.in_one_folder(page, 2));
        assert_eq!(bar.page_to_resume("read-orbit"), Some(page));
        bar.look_at(2);
        assert_eq!(bar.tab_order(), [2, page]);
    }

    #[test]
    fn the_pages_of_a_workspace_come_in_front_as_its_last_terminal_closes_also_where_a_listing_knew_first() {
        let told = std::sync::Arc::new(std::sync::Mutex::new(Told::default()));
        let mut bar = Bar::new(told.clone());
        let show = |ids: &[u32]| {
            let mut t = lock(&told);
            t.facts = ids.iter().map(|&id| (id, Facts { id, ..Facts::default() })).collect();
            t.sidebar.rows = ids.iter().map(|&id| Node::Terminal(id)).collect();
            t.sidebar.focus = ids.first().copied();
            t.changed = true;
        };
        show(&[1, 3]);
        bar.take();
        bar.projects.preview([(1, 1, "/Code/orbit".into()), (3, 3, "/Code/atlas".into())].into_iter());
        bar.lay_out((1800, 900), 1.0);
        let (page, _) = bar.open_page(700, 1, Opening::Tab);
        assert_eq!(bar.selection(), Some(1));
        bar.projects.workspaces[0].terminals.clear();
        bar.projects.index();
        bar.lay_out((1800, 900), 1.0);
        show(&[3]);
        bar.take();
        assert_eq!((bar.selection(), bar.tab_order()), (Some(page), vec![page]));
    }

    #[test]
    fn an_agent_typed_in_a_shell_names_its_tab_until_a_title_says_more() {
        let told = std::sync::Arc::new(std::sync::Mutex::new(Told::default()));
        let mut bar = Bar::new(told.clone());
        for (title, app, wanted) in [
            ("", "", "zsh"),
            ("", "antigravity", "Antigravity"),
            ("", "claude-code", "Claude Code"),
            // What else tells of itself there is no agent Moonship knows.
            ("", "make", "zsh"),
            ("Fix the burns", "codex", "Fix the burns"),
        ] {
            let mut t = lock(&told);
            t.facts.insert(1, Facts { id: 1, title: title.into(), app: app.into(), program: "zsh".into(), ..Facts::default() });
            t.sidebar.rows = vec![Node::Terminal(1)];
            t.changed = true;
            drop(t);
            bar.take();
            assert_eq!(bar.name(1), wanted);
        }
    }

    #[test]
    fn a_tab_goes_between_others_or_beside_a_pane_and_a_pane_comes_out_of_its_split() {
        let mut bar = window(&[1, 2, 3], (1280, 800));
        let third = place(&bar, "tab 3").unwrap();
        let end = (f64::from(third.x + third.width - 2), middle(third).1);
        // Where it is already, it goes nowhere.
        bar.start_drag(3, end, true);
        assert!(bar.dragging() && bar.drag.unwrap().drop.is_none());
        assert!(bar.cancel_drag() && !bar.dragging());
        let (requests, _) = drag(&mut bar, 1, end, true);
        assert!(matches!(requests.as_slice(), [Request::Move { id: 1, at: 3 }]), "{requests:?}");
        let pane = bar.panes()[0].part;
        let (requests, _) = drag(&mut bar, 2, (f64::from(pane.x + pane.width - 4), middle(pane).1), true);
        assert!(matches!(requests.as_slice(), [Request::Join { id: 2, target: 1, side: 1 }, Request::Focus { id: 2 }]), "{requests:?}");
        // A Split's Panes: one is taken out by the line over it.
        bar.sidebar.rows = vec![Node::Row(vec![(Node::Terminal(1), 500_000), (Node::Terminal(2), 500_000)]), Node::Terminal(3)];
        bar.lay_out((1280, 800), 1.0);
        let over = place(&bar, "header 2").unwrap();
        assert_eq!(bar.header_at(middle(over).0, middle(over).1), Some(2));
        let third = place(&bar, "tab 3").unwrap();
        let (requests, _) = drag(&mut bar, 2, (f64::from(third.x + third.width - 2), middle(third).1), false);
        assert!(matches!(requests.as_slice(), [Request::Tab { id: 2, at: 3 }]), "{requests:?}");
        // All of it has no one place beside another, and the list takes
        // nothing.
        for to in [(600., 500.), (40., 120.)] {
            bar.start_drag(1, to, true);
            assert!(bar.drag.unwrap().drop.is_none(), "{to:?}");
            bar.cancel_drag();
        }
    }

    #[test]
    fn the_strip_shows_the_tabs_of_the_workspace_in_front_alone() {
        let mut bar = Bar::new(Shared::default());
        bar.sidebar.rows = (1..=3).map(Node::Terminal).collect();
        bar.projects.preview([(1, "/Code/orbit"), (2, "/Code/atlas"), (3, "/Code/orbit")].into_iter().map(|(id, folder)| (id, id, folder.into())));
        bar.look_at(1);
        bar.lay_out((1280, 800), 1.0);
        let tabs = |bar: &Bar| (1..=3).filter(|id| place(bar, &format!("tab {id}")).is_some()).collect::<Vec<_>>();
        assert_eq!((tabs(&bar), bar.tab_order()), (vec![1, 3], vec![1, 3]));
        bar.look_at(2);
        bar.lay_out((1280, 800), 1.0);
        assert_eq!(tabs(&bar), [2]);
        // A folder the listing has not told of yet stands alone.
        bar.sidebar.rows.push(Node::Terminal(4));
        bar.look_at(4);
        bar.lay_out((1280, 800), 1.0);
        assert_eq!((tabs(&bar), bar.tab_order()), (vec![], vec![4]));
    }

    #[test]
    fn tabs_without_room_go_behind_one_button_and_the_one_in_front_stays() {
        let ids: Vec<u32> = (1..=24).collect();
        let mut bar = window(&ids, (1280, 800));
        let shown = |bar: &Bar| ids.iter().copied().filter(|id| place(bar, &format!("tab {id}")).is_some()).collect::<Vec<_>>();
        for front in [1, 12, 24] {
            bar.look_at(front);
            bar.lay_out((1280, 800), 1.0);
            let shown = shown(&bar);
            assert!(shown.contains(&front) && shown.len() < ids.len(), "{front} of {shown:?}");
            assert_eq!(shown.len() + bar.more_tabs().len(), ids.len());
            // None reaches another, and what opens one more stays.
            let card = bar.card();
            let add = place(&bar, "button new-tab").unwrap();
            let mut before = card.x;
            for id in &shown {
                let tab = place(&bar, &format!("tab {id}")).unwrap();
                assert!(tab.x > before && tab.width >= 80, "{tab:?}");
                before = tab.x + tab.width;
            }
            let more = place(&bar, "button more-tabs").unwrap();
            assert!(before < more.x && more.x + more.width < add.x && add.x + add.width <= card.x + card.width, "{more:?} {add:?}");
            // It says how many it holds, and nothing after "+" reaches back
            // over it.
            let count = format!(" +{}", bar.more_tabs().len());
            assert!(bar.describe().lines().any(|line| line.starts_with("button more-tabs ") && line.ends_with(&count)), "{count}: {}", bar.describe());
            let panel = place(&bar, "button panel").unwrap();
            assert!(more.width > more.height && add.x + add.width < panel.x, "{more:?} {add:?} {panel:?}");
        }
        // More than a few are shown only where each can be read; those few
        // also where it is tight.
        let mut tight = false;
        for width in (600..1600).step_by(20) {
            bar.lay_out((width, 800), 1.0);
            let shown = shown(&bar);
            let least = shown.iter().map(|id| place(&bar, &format!("tab {id}")).unwrap().width).min().unwrap();
            assert!(least >= if shown.len() > 3 { 120 } else { 84 }, "{least} of {} in {width}", shown.len());
            tight |= shown.len() == 3 && least < 120;
        }
        assert!(tight);
        // With room for all, there is none behind.
        let bar = window(&[1, 2, 3], (1280, 800));
        assert!(bar.more_tabs().is_empty() && place(&bar, "button more-tabs").is_none());
    }

    #[test]
    fn the_tab_under_the_pointer_and_the_one_in_front_can_be_closed() {
        let mut bar = window(&[1, 2], (1280, 800));
        let theme = Theme::named("dark").unwrap();
        let crosses = |bar: &Bar| bar.marks(&theme).iter().filter(|mark| matches!(mark, Mark::Icon { icon: Icon::Close, .. })).count();
        assert_eq!(crosses(&bar), 1);
        let second = place(&bar, "tab 2").unwrap();
        assert!(bar.point_at(Some((f64::from(second.x + 20), middle(second).1))));
        assert_eq!(crosses(&bar), 2);
        assert!(!bar.point_at(Some((f64::from(second.x + 21), middle(second).1))), "nothing changes within a tab");
        let cross = middle(place(&bar, "button 2.close").unwrap());
        assert_eq!((bar.button_at(cross.0, cross.1), bar.tab_at(cross.0, cross.1)), (Some(Button::Close(2)), Some(2)));
        assert!(bar.point_at(None));
        assert_eq!(crosses(&bar), 1);
        // A Split is closed Pane by Pane, at the lines over them.
        bar.sidebar.rows = vec![Node::Row(vec![(Node::Terminal(1), 500_000), (Node::Terminal(2), 500_000)])];
        bar.lay_out((1280, 800), 1.0);
        let tab = place(&bar, "tab 1").unwrap();
        assert_eq!(place(&bar, "tab 2"), Some(tab));
        assert_eq!(bar.button_at(f64::from(tab.x + tab.width - 12), middle(tab).1), None);
        let cross = middle(place(&bar, "button 2.close").unwrap());
        assert_eq!(bar.button_at(cross.0, cross.1), Some(Button::Close(2)));
        // It is drawn over the fading of a Pane keys do not go to.
        assert!(bar.point_at(Some(cross)));
        let over = bar.over(&theme);
        let fade = over.iter().position(|mark| matches!(mark, Mark::Rect { .. })).unwrap();
        assert!(over.iter().position(|mark| matches!(mark, Mark::Icon { icon: Icon::Close, .. })).is_some_and(|at| at > fade));
        // Wherever in a Pane the pointer is, that Pane shows its cross and
        // no other does.
        let drawn = |bar: &Bar| -> Vec<(i32, i32)> {
            let over = bar.over(&theme);
            over.iter().filter_map(|mark| if let Mark::Icon { icon: Icon::Close, x, y, .. } = mark { Some((*x, *y)) } else { None }).collect()
        };
        for id in [1, 2] {
            bar.point_at(None);
            assert!(drawn(&bar).is_empty());
            let part = bar.shown.iter().find(|shown| shown.id == id).unwrap().part;
            assert!(bar.point_at(Some(middle(part))), "entering a Pane shows its cross");
            let cross = place(&bar, &format!("button {id}.close")).unwrap();
            assert!(matches!(drawn(&bar)[..], [(x, y)] if cross.contains(f64::from(x), f64::from(y))), "{:?} not in {cross}", drawn(&bar));
        }
        // A chat's head is its Pane's line: the cross is where it ends.
        let line = bar.shown[0].part;
        let head = Rect { height: 40, ..line };
        let cross = Rect { x: line.x + line.width - 40, y: line.y + 10, width: 20, height: 20 };
        bar.chat_lines.replace(vec![ChatLine { id: 1, line: head, title: Rect { width: 120, ..head }, more: Rect { x: cross.x - 30, width: 26, ..head }, cross }]);
        assert!(bar.point_at(Some(middle(line))));
        assert!(matches!(drawn(&bar)[..], [(x, y)] if cross.contains(f64::from(x), f64::from(y))));
        assert_eq!(bar.button_at(middle(cross).0, middle(cross).1), Some(Button::Close(1)));
        assert_eq!(bar.header_at(f64::from(head.x + 200), f64::from(head.y + 20)), Some(1), "the head drags its Pane");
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
        // And the one they were for is news as well, when a program asks for it.
        tell(3);
        assert_eq!(bar.take(), Some(Update::Follow));
        assert_eq!(bar.focus(), Some(3));
    }

    /// The Core tells the Split and who has the keys at once. Taken for a
    /// choice made elsewhere, the Terminal kept the size it had as a tab, and
    /// was drawn small in its Pane until the next key.
    #[test]
    fn a_tab_dropped_beside_another_is_this_windows_own_choice() {
        let mut bar = window(&[1, 2, 3], (1280, 800));
        let pane = bar.panes()[0].part;
        let (requests, _) = drag(&mut bar, 2, (f64::from(pane.x + pane.width - 4), middle(pane).1), true);
        assert!(matches!(requests.as_slice(), [Request::Join { .. }, Request::Focus { id: 2 }]), "{requests:?}");
        let mut told = lock(&bar.told);
        told.sidebar.rows = vec![Node::Row(vec![(Node::Terminal(1), 500_000), (Node::Terminal(2), 500_000)]), Node::Terminal(3)];
        told.sidebar.focus = Some(2);
        told.changed = true;
        drop(told);
        assert_eq!((bar.take(), bar.focus()), (Some(Update::Refresh), Some(2)));
        // One chosen elsewhere after it is followed again.
        let mut told = lock(&bar.told);
        told.sidebar.focus = Some(3);
        told.changed = true;
        drop(told);
        assert_eq!((bar.take(), bar.focus()), (Some(Update::Follow), Some(3)));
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
    fn a_helper_is_a_tab_after_its_opener_until_it_is_closed_and_no_look_moves_a_tab() {
        let mut bar = window(&[1, 2], (1280, 800));
        let mut layout = crate::layout::Layout::default();
        layout.add(1);
        layout.add(2);
        layout.add_helper(3, 1);
        bar.sidebar = layout.sidebar();
        let says = |status: &str| Facts { id: 3, status: status.into(), app: "codex".into(), program: "codex".into(), ..Facts::default() };
        let strip = |bar: &mut Bar| {
            bar.lay_out((1280, 800), 1.0);
            assert!(bar.more_tabs().is_empty() && place(bar, "button more-tabs").is_none(), "{}", bar.describe());
            [1, 3, 2].map(|id| place(bar, &format!("tab {id}")).unwrap())
        };
        bar.facts.insert(3, says("working"));
        let stand = strip(&mut bar);
        assert!(stand[0].x < stand[1].x && stand[1].x < stand[2].x, "{stand:?}");
        // Done and read, or looked at: it stands where it stood, and so do
        // those after it.
        for (status, front) in [("idle", 1), ("idle", 3), ("idle", 2), ("idle", 1), ("working", 1)] {
            bar.facts.insert(3, says(status));
            bar.look_at(front);
            assert_eq!(strip(&mut bar), stand, "{status} {front}");
            assert_eq!(bar.tab_order(), [1, 3, 2]);
        }
        layout.remove(3);
        bar.sidebar = layout.sidebar();
        bar.lay_out((1280, 800), 1.0);
        assert!(place(&bar, "tab 3").is_none() && bar.more_tabs().is_empty());
    }

    /// A Helper's tab is no row of its Core, and the window ended as one was
    /// dragged (0.46, 0.49, 0.57), and as another tab was moved beside one.
    #[test]
    fn a_helpers_tab_is_dragged_and_others_move_beside_it_as_with_any_other() {
        let theme = Theme::named("dark").unwrap();
        let mut bar = window(&[1, 2], (1800, 900));
        let mut layout = crate::layout::Layout::default();
        layout.add(1);
        layout.add(2);
        layout.add_helper(3, 1);
        bar.sidebar = layout.sidebar();
        bar.projects.preview([1, 2, 3].into_iter().map(|id| (id, id, "/Code/orbit".into())));
        bar.lay_out((1800, 900), 1.0);
        bar.measure(&mut glyphs(1.0));
        for (id, whole) in [(1, true), (3, true), (3, false), (2, true)] {
            assert_eq!(bar.split_of(id), [id]);
            bar.start_drag(id, (600., 400.), whole);
            assert!(bar.dragging() && !bar.over(&theme).is_empty(), "{id} {whole}");
            bar.cancel_drag();
        }
        // It keeps its place after the one that opened it, and goes beside a
        // Pane it is let go of on.
        let strip = middle(place(&bar, "tab 2").unwrap());
        assert!(drag(&mut bar, 3, strip, true).0.is_empty());
        let pane = bar.panes()[0].part;
        let (requests, _) = drag(&mut bar, 3, (f64::from(pane.x + pane.width - 4), middle(pane).1), true);
        assert!(matches!(requests.as_slice(), [Request::Join { id: 3, target: 1, side: 1 }, Request::Focus { id: 3 }]), "{requests:?}");
        // In front, it is what another tab is moved beside.
        bar.look_at(3);
        assert_eq!(bar.split_ids(), [3]);
        let (requests, shown) = bar.move_tab(2, To::Right);
        assert!(matches!(requests.as_slice(), [Request::Join { id: 2, target: 3, side: 1 }, Request::Focus { id: 2 }]), "{requests:?}");
        assert_eq!(shown, Some(2));
        // With a page beside it, it is a split of two: dragged whole, zoomed,
        // and parted again without leaving the one that opened it.
        bar.look_at(3);
        let (key, _) = bar.open_page(700, 3, Opening::Link(3));
        assert_eq!((bar.browsers.host(key), bar.split_of(3), bar.split_of(key)), (Some(3), vec![3, key], vec![3, key]));
        bar.start_drag(3, (600., 400.), true);
        assert!(!bar.over(&theme).is_empty() && bar.drag.unwrap().drop.is_none());
        bar.cancel_drag();
        bar.look_at(3);
        assert!(bar.toggle_zoom() && bar.zoomed_pane() == Some(3) && bar.toggle_zoom());
        assert!(bar.tab_moves(3).back);
        let (requests, shown) = bar.move_tab(3, To::Tabs);
        assert!(requests.is_empty(), "{requests:?}");
        assert_eq!((shown, bar.browsers.host(key), bar.split_of(3)), (Some(3), None, vec![3]));
        // Gone while it is dragged, there is nothing to draw of it.
        bar.start_drag(3, (600., 400.), true);
        layout.remove(3);
        bar.sidebar = layout.sidebar();
        assert!(!bar.over(&theme).is_empty());
    }

    #[test]
    fn helpers_at_rest_are_the_first_to_go_behind_the_button_where_the_strip_has_no_room() {
        let mut bar = window(&[1, 2, 3], (1280, 800));
        let mut layout = crate::layout::Layout::default();
        (1..=3).for_each(|id| layout.add(id));
        // Six of the first one, of which 7 works, 8 is a server that runs and
        // 9 has an answer nobody read.
        (4..=9).for_each(|id| layout.add_helper(id, 1));
        bar.sidebar = layout.sidebar();
        bar.sidebar.unseen = vec![9];
        for id in 4..=9 {
            let (status, app) = match id { 7 => ("working", "codex"), 8 => ("", ""), 9 => ("done", "codex"), _ => ("idle", "codex") };
            bar.facts.insert(id, Facts { id, status: status.into(), app: app.into(), program: if id == 8 { "node" } else { "codex" }.into(), title: format!("A longer name of the one in {id}"), ..Facts::default() });
        }
        let all = [1, 4, 5, 6, 7, 8, 9, 2, 3];
        let mut seen = HashSet::new();
        for width in (700..2400).step_by(20) {
            for front in [1, 4, 3] {
                bar.look_at(front);
                bar.lay_out((width, 800), 1.0);
                let shown: Vec<u32> = all.into_iter().filter(|id| place(&bar, &format!("tab {id}")).is_some()).collect();
                let behind: Vec<u32> = bar.more_tabs().into_iter().map(|(tab, _)| if let Tab::Panes(ids) = tab { ids[0] } else { panic!() }).collect();
                assert!(shown.contains(&front), "{width} {front}: {shown:?}");
                assert_eq!(shown.len() + behind.len(), all.len(), "{width} {front}");
                // Both in the order of the strip.
                assert_eq!(behind, all.into_iter().filter(|id| !shown.contains(id)).collect::<Vec<_>>());
                // Nothing else goes while one at rest is left, the oldest of
                // them first.
                let rest: Vec<u32> = [4, 5, 6].into_iter().filter(|&id| id != front).collect();
                let gone = rest.iter().filter(|id| behind.contains(id)).count();
                assert!(gone == rest.len() || behind.len() == gone, "{width} {front}: {behind:?}");
                assert_eq!(behind.iter().copied().filter(|id| rest.contains(id)).collect::<Vec<_>>(), rest[..gone], "{width} {front}");
                seen.insert(gone);
            }
        }
        assert!(seen.is_superset(&HashSet::from([0, 1, 2, 3])), "{seen:?}");
    }

    #[test]
    fn matching_shells_in_a_split_or_a_workspace_are_told_apart_by_number() {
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
        bar.lay_out((1120, 720), 1.0);
        bar.measure(&mut glyphs(1.0));
        let theme = Theme::named("dark").unwrap();
        for id in [1, 12] {
            let label = format!("#{id} zsh");
            assert_eq!(bar.pane_title(id), label);
            assert!(bar.marks(&theme).iter().any(|mark| matches!(mark, Mark::Label { text, style: Style::Helper, .. } if **text == label)));
            // The editable name, commands and saved state remain unchanged.
            assert_eq!(bar.name(id), "zsh");
        }
        assert_eq!(bar.pane_title(3), "zsh");
        {
            let mut t = lock(&told);
            t.facts.get_mut(&12).unwrap().name = "Build".to_owned();
            t.changed = true;
        }
        bar.take();
        assert_eq!(bar.pane_title(1), "zsh");
        assert_eq!(bar.pane_title(12), "Build");
        // A late workspace list can link another tab to this split.
        assert!(bar.projects.preview([1, 12, 3, 4].into_iter().map(|id| {
            let folder = if id == 4 { "/Atlas" } else { "/Orbit" };
            (id, id, folder.to_owned())
        })));
        bar.number_matching_panes();
        assert_eq!(bar.pane_title(1), "#1 zsh");
        assert_eq!(bar.pane_title(3), "#3 zsh");
        assert_eq!(bar.pane_title(4), "zsh");
        assert_eq!(bar.pane_title(12), "Build");
    }

    #[test]
    fn agents_are_told_apart_by_what_was_said_to_them_and_by_number_only_where_that_is_alike() {
        let told = Shared::default();
        let mut bar = Bar::new(told.clone());
        let mut show = |facts: [(&str, &str, &str); 4]| {
            let mut t = lock(&told);
            t.sidebar.rows = (1..=4).map(Node::Terminal).collect();
            t.facts = (1..).zip(facts).map(|(id, (title, program, app))| (id, Facts { id, title: title.into(), program: program.into(), app: app.into(), folder: "/Orbit".into(), ..Facts::default() })).collect();
            t.changed = true;
            drop(t);
            bar.take();
            assert!(bar.projects.preview((1..=4).map(|id| (id, id, "/Orbit".to_owned()))));
            bar.number_matching_panes();
            (1..=4).map(|id| bar.pane_title(id).into_owned()).collect::<Vec<_>>()
        };
        // Told nothing yet: opened as it, typed in a shell, and as chats, of
        // which one has not even told which agent it is.
        assert_eq!(show([("", "codex", ""), ("", "zsh", "codex"), ("Codex", "moonship", "codex"), ("", "moonship", "")]), ["Codex", "Codex", "Codex", "Chat"]);
        assert_eq!(show([("Claude Code", "claude", "claude-code"), ("Claude Code", "zsh", "claude-code"), ("", "zsh", ""), ("", "zsh", "")]), ["Claude Code", "Claude Code", "#3 zsh", "#4 zsh"]);
        assert_eq!(show([("Go on", "codex", "codex"), ("Go on", "moonship", "claude"), ("Fix it", "zsh", "codex"), ("", "agy", "")]), ["#1 Go on", "#2 Go on", "Fix it", "Antigravity"]);
    }

    #[test]
    fn what_is_measured_in_pixels_is_measured_again_at_another_scale() {
        let mut bar = window(&[1], (1100, 700));
        bar.facts.insert(1, Facts { id: 1, title: "moonship".into(), ..Facts::default() });
        bar.lay_out((2200, 1400), 2.0);
        bar.measure(&mut glyphs(2.0));
        let at_two = bar.wide(Style::Tab, "moonship");
        // The window moved to a display of a point to a pixel.
        bar.lay_out((1100, 700), 1.0);
        bar.measure(&mut glyphs(1.0));
        let at_one = bar.wide(Style::Tab, "moonship");
        assert!((at_one * 2 - at_two).abs() <= 2, "{at_one} pixels at one, {at_two} at two");
    }

    /// A word with wide letters lost its end where its room was guessed.
    #[test]
    fn what_git_waits_on_stands_whole_in_its_row_and_in_the_color_the_panel_has_for_it() {
        use super::super::shipping::Pill;
        let theme = Theme::named("dark").unwrap();
        let mut bar = window(&[1], (1100, 700));
        let row = bar.projects.workspaces[0].id.clone();
        for (waits, word, ink) in [(Pill::Held(0, "Merging"), "Merging", 2), (Pill::Held(2, "Merging"), "2 conflicts", 4)] {
            let (said, of) = waits.waits().unwrap();
            assert_eq!((said.as_str(), of), (word, ink));
            assert!(bar.hold(Some((row.clone(), said, of))));
            let mut glyphs = glyphs(1.0);
            bar.measure(&mut glyphs);
            let whole = glyphs.width(word, Style::Note).ceil() as u16;
            assert!(bar.marks(&theme).iter().any(|mark| matches!(mark, Mark::Label { text, width, color, .. } if text == word && *width > whole && *color == theme.chrome.status[ink])));
        }
        assert!(bar.hold(None) && !bar.hold(None));
    }

    #[test]
    fn the_list_is_as_wide_as_it_is_made_from_its_least_to_its_most_leaving_work_its_least() {
        let mut bar = window(&[1], (1200, 700));
        bar.lay_out((2400, 1400), 2.0);
        // As it starts: the edge is the margin between the rows and the
        // card, down to the bar at the window's bottom.
        assert_eq!((bar.width(), bar.edge(), bar.card().x), (284.0, Some(Rect { x: 556, y: 0, width: 16, height: 1400 - 60 }), 568));
        // Made wider, on whole points: the rows, the card and what the list
        // owns go with its edge.
        assert!(bar.set_width(300.4));
        bar.lay_out((2400, 1400), 2.0);
        assert_eq!((bar.width(), bar.card().x), (300.0, 600));
        assert!(bar.owns(599.0) && !bar.owns(600.0));
        assert!(bar.edge_at(588.0, 0.0) && bar.edge_at(603.0, 1339.0));
        assert!(!bar.edge_at(587.0, 700.0) && !bar.edge_at(604.0, 700.0) && !bar.edge_at(590.0, 1340.0));
        assert!(!bar.set_width(300.0), "where it is already");
        // From its least to its most.
        assert!(bar.set_width(1000.0));
        assert_eq!(bar.width(), 400.0);
        assert!(bar.set_width(10.0));
        assert_eq!(bar.width(), 240.0);
        // As wide in a window narrowed, and made no wider there than leaves
        // work its least.
        assert!(bar.set_width(300.0));
        bar.lay_out((1200, 1400), 2.0);
        assert_eq!(bar.width(), 300.0);
        assert!(bar.set_width(390.0));
        assert_eq!((bar.width(), bar.narrow()), (332.0, false));
        // Before the window is known, a width kept from before is taken
        // whole, from the least to the most.
        let mut kept = Bar::new(Shared::default());
        kept.set_width(350.0);
        assert_eq!(kept.width(), 350.0);
        kept.set_width(500.0);
        assert_eq!(kept.width(), 400.0);
        // Put back as it starts; put away, it has no edge and no room.
        assert!(bar.reset_width());
        bar.lay_out((2400, 1400), 2.0);
        assert_eq!(bar.width(), 284.0);
        bar.hide(true);
        bar.lay_out((2400, 1400), 2.0);
        assert_eq!((bar.edge(), bar.card().x, bar.owns(40.)), (None, 12, false));
        assert!(place(&bar, "button sidebar").is_some());
        bar.hide(false);
        bar.lay_out((2400, 1400), 2.0);
        assert!(bar.edge_at(560.0, 700.0));
    }

    #[test]
    fn a_window_too_narrow_for_both_lays_the_list_over_the_card_when_asked() {
        let mut bar = window(&[1], (1280, 800));
        assert!(!bar.narrow() && !bar.peek(true));
        bar.lay_out((460, 800), 1.0);
        assert!(bar.narrow() && !bar.owns(20.) && bar.card().x == 6);
        assert!(bar.peek(true) && bar.owns(20.) && bar.peeking());
        assert_eq!(bar.card().x, 6, "the work under it keeps its place");
        let theme = Theme::named("dark").unwrap();
        assert!(bar.over(&theme).iter().any(|mark| matches!(mark, Mark::Shadow { .. })));
        assert!(bar.peek(false) && !bar.owns(20.));
        // With room again, it stands beside the card and over nothing.
        bar.peek(true);
        bar.lay_out((1280, 800), 1.0);
        assert!(!bar.peeking() && bar.owns(20.) && bar.card().x == 284);
    }

    #[test]
    fn the_panel_gives_way_before_the_card_does() {
        let mut bar = window(&[1], (1280, 800));
        let panel = bar.panel().expect("a panel");
        assert_eq!((panel.width, panel.x + panel.width), (304, 1274));
        assert_eq!(bar.card().x + bar.card().width, panel.x - 6);
        assert!(bar.panel_grip(f64::from(panel.x - 3), 400.));
        assert!(bar.resize_panel(900.) && bar.panel_width == 520.);
        bar.lay_out((1200, 800), 1.0);
        assert!(bar.card().width >= 420, "{:?}", bar.card());
        bar.lay_out((900, 800), 1.0);
        assert!(bar.panel().is_none() && !bar.panel_fits() && place(&bar, "button changes").is_none());
        bar.lay_out((1280, 800), 1.0);
        bar.panel_open = Some(false);
        bar.lay_out((1280, 800), 1.0);
        assert!(bar.panel().is_none() && place(&bar, "button panel").is_some() && place(&bar, "button changes").is_none());
        assert_eq!(bar.card().x + bar.card().width, 1274);
    }

    #[test]
    fn by_itself_the_panel_comes_only_where_a_terminal_keeps_eighty_columns() {
        let mut bar = window(&[1], (1280, 800));
        let mut lay = |open, width| {
            bar.panel_open = open;
            bar.lay_out((width, 800), 1.0);
            (bar.panel().is_some(), bar.panes()[0].room.width / 8)
        };
        let shown: Vec<_> = (900..1600).filter(|&width| lay(None, width).0).collect();
        // From one width on, and that is the least that has the room.
        assert_eq!(shown.len(), 1600 - shown[0]);
        assert_eq!((lay(None, shown[0]).1, lay(Some(true), shown[0] - 1).1), (80, 79));
        assert!((1230..=1280).contains(&shown[0]), "{}", shown[0]);
        // Opened by hand it stays as long as the card keeps its own least.
        assert!(lay(Some(true), 1100).0 && !lay(Some(true), 900).0 && lay(Some(true), 1100).0);
        assert!(!lay(Some(false), 1599).0);
        // Where there is none, its button is there.
        assert!(!lay(None, 1100).0 && place(&bar, "button panel").is_some());
    }

    #[test]
    fn a_window_too_narrow_for_the_panel_lays_it_over_the_card_when_asked() {
        let mut bar = window(&[1], (900, 800));
        let (card, button) = (bar.card(), middle(place(&bar, "button panel").expect("a way to it")));
        assert!(bar.peek_panel(true) && !bar.peek_panel(true));
        bar.lay_out((900, 800), 1.0);
        let panel = bar.panel().expect("a panel");
        assert_eq!((panel.width, panel.x + panel.width, bar.card()), (304, 894, card));
        // What lies under it is out of reach, and its edge is no handle.
        assert!(bar.button_at(button.0, button.1) != Some(Button::Panel) && !bar.panel_grip(f64::from(panel.x - 3), 400.));
        let (x, y) = middle(place(&bar, "button files").unwrap());
        assert_eq!(bar.button_at(x, y), Some(Button::Section(Panel::Files)));
        assert!(bar.panel_covers(f64::from(panel.x)) && !bar.panel_covers(f64::from(panel.x - 20)));
        // With room for both it stands beside the card, if it is wanted there.
        bar.lay_out((1280, 800), 1.0);
        assert!(bar.panel_over().is_none() && bar.panel().is_some());
        bar.lay_out((900, 800), 1.0);
        assert!(bar.panel().is_none());
        // In the smallest window it never reaches past the edges.
        bar.lay_out((300, 400), 1.0);
        bar.peek_panel(true);
        assert_eq!((bar.panel().unwrap().x, bar.panel().unwrap().width), (6, 288));
    }

    /// The two tabs in the panel's head, one after the other, each with room
    /// for all it says.
    fn panel_tabs(bar: &Bar) -> [Rect; 2] {
        let tabs = ["changes", "files"].map(|name| place(bar, &format!("button {name}")).expect(name));
        assert!(tabs[0].x + tabs[0].width < tabs[1].x, "{tabs:?}");
        for (tab, says) in tabs.iter().zip(["Changes", "Files"]) {
            assert!(tab.width >= bar.wide(Style::Title, says) + bar.px(8.), "{says} in {tab:?}");
        }
        assert_eq!(bar.sections().len(), tabs.len());
        tabs
    }

    #[test]
    fn the_panel_has_two_tabs_and_the_last_ends_in_it_at_its_least_width() {
        let mut bar = window(&[1], (1600, 800));
        for (width, least) in [(panel::WIDTH, false), (0., true)] {
            bar.resize_panel(width);
            bar.lay_out((1600, 800), 1.0);
            let panel = bar.panel().expect("a panel");
            assert_eq!(panel.width == 240, least);
            let tabs = panel_tabs(&bar);
            assert!(tabs[0].x >= panel.x && tabs[1].x + tabs[1].width <= panel.x + panel.width, "{tabs:?} in {panel:?}");
            let (x, y) = middle(tabs[1]);
            assert_eq!(bar.button_at(x, y), Some(Button::Section(Panel::Files)));
        }
    }

    fn meet(a: Rect, b: Rect) -> bool {
        a.x < b.x + b.width && b.x < a.x + a.width && a.y < b.y + b.height && b.y < a.y + a.height
    }

    #[test]
    fn the_panels_tabs_end_before_the_windows_own_buttons_in_its_head() {
        let mut bar = window(&[1], (1600, 800));
        for layout in [":minimize,maximize,close", "close:minimize", ":close", "close,minimize,maximize:"] {
            bar.frame = Some(Frame::from_layout(layout, false));
            for width in [panel::WIDTH, 0., 270., 520.] {
                bar.resize_panel(width);
                bar.lay_out((1600, 800), 1.0);
                let tabs = panel_tabs(&bar);
                let own: Vec<Rect> = bar.frame_buttons().into_iter().map(|(_, rect)| rect).collect();
                assert!(tabs.iter().all(|tab| own.iter().all(|button| !meet(*tab, *button))), "{layout} {width}: {tabs:?} {own:?}");
                for (tab, panel) in tabs.into_iter().zip([Panel::Changes, Panel::Files]) {
                    let (x, y) = middle(tab);
                    assert_eq!(bar.button_at(x, y), Some(Button::Section(panel)), "{layout} {width}");
                }
            }
        }
    }

    #[test]
    fn a_page_in_the_middle_leaves_the_windows_own_buttons_free_on_its_head() {
        use super::super::page::{self, Head, Part};
        for hidden in [false, true] {
            let mut bar = window(&[1], (1600, 800));
            bar.hidden = hidden;
            let mut layouts = vec![None];
            layouts.extend([":minimize,maximize,close", "close:minimize", "close,minimize,maximize:", ":"].map(Some));
            for layout in layouts {
                bar.frame = layout.map(|layout| Frame::from_layout(layout, false));
                bar.lay_out((1600, 800), 1.0);
                let head = Head { name: "Pull Requests", close: true, clear: bar.frame_middle_room(), ..Head::default() };
                let laid = page::head_at(Rect { height: 40, ..bar.middle() }, &head, 1.0);
                let (name, close) = (laid.spots.rect(Part::Name).unwrap(), laid.spots.rect(Part::Close).unwrap());
                for (button, own) in bar.frame_buttons() {
                    assert!(!meet(name, own) && !meet(close, own), "{hidden} {layout:?} {button:?}: {name} {close} {own}");
                }
                // The Mac's lights are where the strip's first button is not.
                assert!(!hidden || f64::from(name.x) >= bar.lights(), "{layout:?}: {name}");
                // With nothing there, its parts stand as in any head.
                if !hidden && layout.is_none_or(|layout| layout.ends_with(':')) {
                    assert_eq!((name.x, close.x + close.width), (bar.middle().x + 18, 1600 - 6 - 14));
                }
            }
        }
    }

    #[test]
    fn what_lies_over_the_windows_own_buttons_has_the_press() {
        let mut bar = window(&[1], (640, 460));
        bar.frame = Some(Frame::from_layout(":minimize,maximize,close", false));
        bar.lay_out((640, 460), 1.0);
        let own = |control| Some(Button::Window(control));
        let (left, right) = ((610., 26.), (630., 26.));
        assert_eq!((bar.button_at(left.0, left.1), bar.button_at(right.0, right.1)), (own(Control::Close), own(Control::Close)));
        // A card that ends in the middle of Close, over the dimmed window.
        let card = filled(Rect { x: 8, y: 8, width: 612, height: 440 }, 12., 1.0, [40, 40, 40, 255]);
        bar.cover_frame(&[filled(Rect { x: 0, y: 0, width: 640, height: 460 }, 0., 1.0, [0, 0, 0, 90]), card]);
        assert_eq!((bar.button_at(left.0, left.1), bar.button_at(right.0, right.1)), (None, own(Control::Close)));
        assert_eq!(bar.button_at(570., 26.), None);
        bar.cover_frame(&[]);
        assert_eq!(bar.button_at(left.0, left.1), own(Control::Close));
    }

    #[test]
    fn a_closed_panel_leaves_its_button_telling_the_lines() {
        use super::super::shipping::Pill;
        let mut bar = window(&[1], (1280, 800));
        bar.pill = Some(Pill::Lines(42, 7));
        bar.lay_out((1280, 800), 1.0);
        let plain = place(&bar, "button panel").unwrap();
        assert!(!bar.describe().contains("+42"), "an open panel says it itself");
        bar.panel_open = Some(false);
        bar.lay_out((1280, 800), 1.0);
        let pill = place(&bar, "button panel").unwrap();
        assert!(pill.width > plain.width + 50 && bar.describe().contains(" +42 −7\n"), "{}", bar.describe());
        for (told, says) in [(Pill::Lines(0, 3), " −3\n"), (Pill::Files(1), " 1 file\n"), (Pill::Files(12), " 12 files\n")] {
            bar.pill = Some(told);
            bar.lay_out((1280, 800), 1.0);
            assert!(bar.describe().contains(says), "{}", bar.describe());
        }
        bar.pill = None;
        bar.lay_out((1280, 800), 1.0);
        assert_eq!(place(&bar, "button panel").unwrap().width, plain.width);
        // Where it would cost a tab it tells nothing.
        let mut bar = window(&[1, 2], (389, 700));
        bar.pill = Some(Pill::Lines(42, 7));
        bar.lay_out((389, 700), 1.0);
        assert!(place(&bar, "tab 1").is_some() && place(&bar, "tab 2").is_some(), "{}", bar.describe());
        assert!(bar.describe().contains("\nbutton panel ") && !bar.describe().contains("+42"), "{}", bar.describe());
    }

    /// One place over the work says which branch that is on: the end of the
    /// strip, whatever tab is in front.
    #[test]
    fn a_closed_panels_button_says_the_branch_in_front_and_no_tab_moves_as_another_comes_there() {
        use super::super::{projects::Workspace, shipping::Pill};
        let mut bar = window(&[1, 2], (1280, 800));
        let own = &mut bar.projects.workspaces[0];
        (own.git, own.branch, own.terminals) = (true, "main".into(), vec![1]);
        let fix = Workspace { id: "fix".into(), added: 1, folder: "/Code/orbit-fix".into(), name: "Fix the login".into(), branch: "ms/fix-the-login-of-the-tests".into(), own: false, terminals: vec![2], ..own.clone() };
        bar.projects.workspaces.push(fix);
        bar.projects.index();
        bar.lay_out((1280, 800), 1.0);
        let button = |bar: &Bar| bar.describe().lines().find_map(|line| line.strip_prefix("button panel ")).map(|line| line.splitn(5, ' ').nth(4).unwrap_or_default().to_owned()).unwrap();
        assert_eq!((bar.panel().is_some(), button(&bar)), (true, String::new()), "an open panel says it itself");
        bar.panel_open = Some(false);
        let mut at = |id: u32| {
            bar.look_at(id);
            bar.lay_out((1280, 800), 1.0);
            let (x, y) = middle(place(&bar, "button panel").unwrap());
            bar.point_at(Some((x, y)));
            let there = ["tab 1", "tab 2", "button new-tab"].map(|name| place(&bar, name).map(|r| (r.x, r.width)).unwrap());
            (button(&bar), bar.tip().unwrap().into_owned(), there)
        };
        let (here, there) = (at(1), at(2));
        assert_eq!((here.0.as_str(), there.0.as_str()), ("on main", "on ms/fix-the-login-of-the-tests"));
        assert_eq!((here.1.lines().next(), there.1.lines().next()), (Some("On main"), Some("On ms/fix-the-login-of-the-tests")));
        assert_eq!(here.2, there.2);
        bar.pill = Some(Pill::Lines(42, 7));
        bar.lay_out((1280, 800), 1.0);
        assert_eq!(button(&bar), "on ms/fix-the-login-of-the-tests +42 −7");
        // It gives way to the tabs, and its tip says it still.
        bar.hide(true);
        bar.lay_out((420, 700), 1.0);
        assert!(!button(&bar).contains("on "), "{}", bar.describe());
        assert!(place(&bar, "tab 1").is_some() && place(&bar, "tab 2").is_some());
        let (x, y) = middle(place(&bar, "button panel").unwrap());
        bar.point_at(Some((x, y)));
        assert!(bar.tip().unwrap().starts_with("On ms/fix-the-login-of-the-tests\n"));
    }

    #[test]
    fn a_press_moves_the_window_where_nothing_else_is_on_the_line_of_its_buttons() {
        let mut bar = window(&[1], (1280, 800));
        let tab = place(&bar, "tab 1").unwrap();
        let add = place(&bar, "button new-tab").unwrap();
        let beside = f64::from(add.x + add.width + 40);
        assert!(bar.moves_window(100., 12.) && bar.moves_window(beside, 26.));
        assert!(!bar.moves_window(middle(tab).0, 26.) && !bar.moves_window(middle(add).0, 26.) && !bar.moves_window(beside, 60.));
        let toggle = place(&bar, "button sidebar").unwrap();
        assert!(!bar.moves_window(middle(toggle).0, middle(toggle).1));
        // A window in full screen goes nowhere, and has no buttons to keep
        // clear of.
        bar.hide(true);
        bar.lay_out((1280, 800), 1.0);
        let beside = place(&bar, "button sidebar").unwrap().x;
        assert!(bar.set_full_screen(true) && !bar.set_full_screen(true));
        bar.lay_out((1280, 800), 1.0);
        assert!(!bar.moves_window(100., 12.));
        assert!(place(&bar, "button sidebar").unwrap().x < beside || cfg!(target_os = "linux"));
    }

    #[test]
    fn a_window_with_nothing_open_offers_what_starts_something() {
        let mut bar = Bar::new(Shared::default());
        bar.lay_out((1280, 800), 1.0);
        let theme = Theme::named("dark").unwrap();
        let says = |bar: &Bar, words: &str| bar.marks(&theme).iter().any(|mark| matches!(mark, Mark::Label { text, .. } if text == words));
        assert!(bar.nothing() && says(&bar, "Open a project to start"));
        let folder = place(&bar, "button start-folder").unwrap();
        let workspace = place(&bar, "button start-workspace").unwrap();
        assert!(folder.x < workspace.x && place(&bar, "button new-tab").is_none());
        assert_eq!(bar.button_at(middle(folder).0, middle(folder).1), Some(Button::OpenFolder));
        // With a project, a task comes first.
        bar.projects.preview([(1, 1, "/Code/orbit".into())].into_iter());
        bar.lay_out((1280, 800), 1.0);
        assert!(says(&bar, "Start something, or pick a workspace"));
        assert!(place(&bar, "button start-workspace").unwrap().x < place(&bar, "button start-folder").unwrap().x);
        let bar = window(&[1], (1280, 800));
        assert!(!bar.nothing() && place(&bar, "button start-folder").is_none());
    }
}
