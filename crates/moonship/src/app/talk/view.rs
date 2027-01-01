//! One chat as a window shows it: where its column and its foot are, how
//! far it is scrolled and whether it follows the end, what is selected, and
//! everything drawn, pressed and told of it from the same layout.

use super::feed::{self, Act, Body, Built, Row};
use super::line::{Heard, Line};
use super::markdown::Block;
use super::model::{Changed, Conversation};
use super::pictures::Source;
use super::printed;
use super::rich::{self, Copied};
use super::text::{self, Ink};
use crate::settings::AfterSending;
use crate::app::{
    card::{Paint, tint},
    connection::Connection,
    glyphs::{Held, Size, Style},
    icons::Icon,
    menus::Command,
    renderer::{Align, Mark},
    sidebar::{Rect, Shown},
    theme::Theme,
};
use crate::chat::js::J;
use desktop::window::View;
use std::fmt::Write as _;
use std::time::{Duration, Instant};

/// How long an older program behind a chat holds nothing before it is asked
/// to give way: a person who writes on at once has it at work again.
const RESTS: Duration = Duration::from_secs(2);

/// The column's widest by default, and the room beside it, in points.
pub const COLUMN: f64 = 720.;
const SIDE: f64 = 24.;

/// The column's widest as the settings' `chat-width` says, in points.
static WIDEST: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(COLUMN.to_bits());

/// Lets chats be as wide as `points`, or as their Pane for infinity.
pub fn set_widest(points: f64) {
    WIDEST.store(points.max(COLUMN / 2.).to_bits(), std::sync::atomic::Ordering::Relaxed);
}

fn widest() -> f64 {
    f64::from_bits(WIDEST.load(std::sync::atomic::Ordering::Relaxed))
}
/// The room over the composer and under it.
const DOCK_TOP: f64 = 14.;
/// The feed's height the dock leaves it at most, and its least where an
/// approval asks for room (as `writing.rs` keeps them).
const FEED_KEPT: f64 = 120.;
const FEED_LEAST: f64 = 60.;
const DOCK_BOTTOM: f64 = 18.;
/// Further than this from the end, a round button leads there.
const FAR: f64 = 48.;
/// What a match brought into view keeps from the edges of a table wider
/// than its room, which fade.
pub(super) const PAN_AIR: f64 = 20.;

/// Where a chat's parts are, in pixels.
#[derive(Debug, Clone, Copy)]
pub struct Frame {
    pub area: Rect,
    /// Where the Terminal's cells would be: the chat's ground covers them
    /// and leaves the card's own corners to it.
    pub room: Rect,
    pub feed: Rect,
    pub column: Rect,
    pub dock: Rect,
    /// Pixels to a point of the chat, as large as its text is, and to one of
    /// the window.
    pub scale: f64,
    pub window: f64,
    /// The line at the top: the conversation's name and how much of the
    /// work shows; and the strip of work that goes on by itself, above the
    /// field, empty while there is none.
    pub head: Rect,
    pub strip: Rect,
    /// In a split the head is the Pane's line: it has the Pane's mark
    /// before the name and its cross after the "…", and stands where the
    /// line over a Pane does.
    pub line: bool,
    /// Where the card about the conversation stands beside the chat.
    pub kept: Option<Rect>,
}

impl Frame {
    /// Where a chat's parts are in its Pane, at the window's scale and at
    /// the chat's own: its dock as high as `dock` asks, in points, for a
    /// column as wide as there is room for. `strip` is how high the strip of
    /// work that goes on by itself is, in points: nothing while there is
    /// none.
    pub fn of(shown: &Shown, (window, scale): (f64, f64), dock: impl Fn(f64, f64) -> f64, strip: impl Fn(f64) -> f64) -> Frame {
        let px = |v: f64| (v * scale).round() as i32;
        // The Pane's own edge and the line at its top are the window's.
        let at_window = |v: f64| (v * window).round() as i32;
        let part = shown.part;
        // In a split the head takes the place of the line over the Pane.
        let line = shown.header.height > 0;
        let top = if line { shown.header.y } else { shown.header.y + shown.header.height };
        let area = Rect { x: part.x + at_window(1.), y: top, width: part.width - at_window(2.), height: part.y + part.height - top - at_window(1.) };
        let width = crate::between(f64::from(area.width) / scale - 2. * SIDE, 120., widest().max(120.));
        let column = Rect { x: area.x + (area.width - px(width)) / 2, y: area.y, width: px(width), height: area.height };
        // A pane too low for it has no line at its top.
        let high = f64::from(area.height) / scale;
        let mut head_high = if line || high >= 260. { super::reading::HEAD * window / scale } else { 0. };
        let mut strip_high = strip(width);
        let fit = |head: f64, strip: f64| {
            let room = high - DOCK_TOP - DOCK_BOTTOM - head - strip;
            let docked = dock(width, room);
            (docked, room - docked)
        };
        let (mut docked, mut left) = fit(head_high, strip_high);
        // Where what is asked at the foot leaves the feed less than it
        // keeps, the strip gives way (as the plan over the field did); the
        // head only where the feed would have less than its least.
        if left < FEED_KEPT && strip_high > 0. {
            strip_high = 0.;
            (docked, left) = fit(head_high, strip_high);
        }
        if left < FEED_LEAST && head_high > 0. && !line {
            head_high = 0.;
            (docked, _) = fit(head_high, strip_high);
        }
        let dock_height = px(DOCK_TOP + docked + DOCK_BOTTOM);
        let dock = Rect { x: column.x, y: area.y + area.height - dock_height, width: column.width, height: dock_height };
        let head = Rect { x: area.x, y: area.y, width: area.width, height: if head_high > 0. { at_window(super::reading::HEAD) } else { 0 } };
        let strip_height = px(strip_high).min((dock.y - head.y - head.height).max(0));
        let strip = Rect { x: column.x, y: dock.y - strip_height, width: column.width, height: strip_height };
        let feed = Rect { x: area.x, y: area.y + head.height, width: area.width, height: (strip.y - area.y - head.height).max(0) };
        Frame { area, room: shown.room, feed, column, dock, scale, window, head, strip, line, kept: None }
    }

    /// The same for what does not grow with the chat's text: the line at its
    /// top, beside those of other Panes, and a picture shown large, whose
    /// head is as a page's. While the second lives, text is measured and
    /// drawn at the usual size.
    pub fn usual(&self) -> (Frame, Held) {
        (Frame { scale: self.window, ..*self }, Size::USUAL.hold())
    }

    pub fn px(&self, v: f64) -> i32 {
        (v * self.scale).round() as i32
    }

    pub(super) fn width(&self) -> f64 {
        f64::from(self.column.width) / self.scale
    }

    pub(super) fn height(&self) -> f64 {
        f64::from(self.feed.height) / self.scale
    }

    /// How much of the feed's top a `card` over it takes, and a little room
    /// under it, in points: none where it stands beside the column.
    fn taken_by(&self, card: Rect) -> f64 {
        if card.x >= self.column.x + self.column.width {
            return 0.;
        }
        (f64::from(card.y + card.height - self.feed.y) / self.scale + 8.).max(0.)
    }
}

/// A place in the text of the feed: a row, a line of it, a character.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Point {
    pub row: usize,
    pub line: usize,
    pub char: usize,
}

/// What a press takes at once: a place between two characters, the word
/// there, or the whole line, with what only the column broke of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Grain {
    Place,
    Word,
    Line,
}

/// The ends of the word of `text` at `at`: what is joined within it stays
/// in it, as in "talk.rs", "well-known" and "don’t", and a sentence's stop
/// does not. A sign is one of its own, and blanks are one together.
fn word_at(text: &[char], at: usize) -> (usize, usize) {
    let letter = |k: usize| text.get(k).is_some_and(|c| c.is_alphanumeric() || *c == '_');
    let joins = |k: usize| k > 0 && letter(k - 1) && letter(k + 1) && matches!(text.get(k), Some('.' | '-' | '\'' | '’'));
    let word = |k: usize| letter(k) || joins(k);
    // A press on a word's last half letter is at its end.
    let at = if !word(at) && at > 0 && word(at - 1) { at - 1 } else { at.min(text.len().saturating_sub(1)) };
    let same = |k: usize| if word(at) { word(k) } else { k == at || text.get(k).is_some_and(|c| c.is_whitespace()) && text[at].is_whitespace() };
    let (mut from, mut to) = (at, at);
    while from > 0 && same(from - 1) {
        from -= 1;
    }
    while to < text.len() && same(to) {
        to += 1;
    }
    (from, to)
}

/// What a press at `point` takes at once of the text it is in.
fn taken_in(laid: &text::Laid, point: &Point, grain: Grain) -> (Point, Point) {
    let nothing = (point.clone(), point.clone());
    if grain == Grain::Place {
        return nothing;
    }
    let goes_on = |n: usize| laid.lines.get(n).is_some_and(|line| line.goes_on.is_some());
    let (mut first, mut last) = (point.line, point.line);
    while first > 0 && goes_on(first) {
        first -= 1;
    }
    while goes_on(last + 1) {
        last += 1;
    }
    // The line as it was before the column broke it, and of each of its
    // characters where it stands, and whether it is of code: those of a blank
    // left out at a break stand at the end of the line before.
    let (mut text, mut places, mut coded, mut at) = (vec![], vec![], vec![], 0);
    for (n, line) in laid.lines.iter().enumerate().take(last + 1).skip(first) {
        for _ in 0..line.goes_on.filter(|_| n > first).unwrap_or(0) {
            text.push(' ');
            places.push(places.last().cloned().unwrap_or((n, 0)));
            coded.push(false);
        }
        let before = text.len();
        for run in &line.runs {
            for c in run.text.chars() {
                places.push((n, text.len() - before));
                text.push(c);
                coded.push(run.code);
            }
        }
        if n == point.line {
            at = before + point.char.min(text.len() - before);
        }
    }
    if text.is_empty() {
        return nothing;
    }
    let (from, to) = match grain {
        Grain::Word => code_at(&text, &coded, at).unwrap_or_else(|| word_at(&text, at)),
        _ => (0, text.len()),
    };
    let point = |(line, char): (usize, usize), end: bool| Point { row: point.row, line, char: text::whole(&laid.lines[line], char, end) };
    let (start, (line, char)) = (places[from.min(places.len() - 1)], places[to.max(1) - 1]);
    (point(start, false), point((line, char + 1), true))
}

/// All of the code in a line that the character `at` is of, or that ends
/// right before it: `coded` tells which are.
fn code_at(text: &[char], coded: &[bool], at: usize) -> Option<(usize, usize)> {
    let code = |k: usize| coded.get(k) == Some(&true);
    let at = if code(at) { at } else { at.checked_sub(1).filter(|&k| code(k) && !text.get(at).is_some_and(|c| c.is_alphanumeric()))? };
    let from = (0..at).rev().find(|&k| !code(k)).map_or(0, |k| k + 1);
    let to = (at..coded.len()).find(|&k| !code(k)).unwrap_or(coded.len());
    Some((from, to))
}

/// What a press finds.
#[derive(Debug, Clone, PartialEq)]
pub enum Hit {
    Act(Act),
    Link(String),
    File(String, usize),
    /// The same, to open in Files and not over the chat (0.53).
    InFiles(String, usize),
    Copy(String),
    /// A picture of an item, by its number there.
    Picture(String, usize),
    /// A part of a film or a sound of an item, by its number there (0.54).
    Film(String, usize, super::films::Part),
    /// The picture on the web at this address, to load it (0.53).
    Load(String),
    /// A word over or under a drawing in an item.
    Drawing(String, super::drawing::Press),
    /// A part of an item's text, as the head of a block of code has it.
    Part(String, super::parts::Press),
    /// A page an item shows, by its card or its title; and one that stands
    /// there itself.
    Page(String, super::visual::Shown),
    Web(String, super::visual::Shown),
    Jump,
    /// A button of the small bar at the words chosen (0.53).
    Chosen(super::chosen_bar::Does),
    /// The foot of the box under a step, to be pulled (0.54).
    Grip(String),
    Text(Point),
    /// A part of the head, the rail, the strip or the card about the
    /// conversation.
    Read(super::reading::Spot),
    /// Beside a line of a plan that takes notes, or a part of a note's card.
    Plan(super::plan_notes::Spot),
}

impl Hit {
    /// The same with the key held that opens a link: a file of a turn in
    /// Changes, one that is named in Files.
    pub fn elsewhere(self) -> Hit {
        match self {
            Hit::Act(Act::File(turn, n)) => Hit::Act(Act::FileThere(turn, n)),
            Hit::File(path, line) => Hit::InFiles(path, line),
            other => other,
        }
    }
}

/// What the rows laid out are of: the conversation as it was, what stood
/// open in it, the column's width, the text's size, the second while a turn
/// runs, and how often drawings changed what a text is laid out as.
type BuiltFor = (u64, u64, i64, Size, u64, u64);

/// Up to how many items it is looked at whether what is built anew is as if
/// all of it were.
#[cfg(debug_assertions)]
const WHOLE_MOST: usize = 3000;

pub struct Talk {
    pub terminal: u32,
    /// Whether the conversation goes on in the Terminal's own program.
    pub followed: bool,
    /// Whether an older program behind it was asked to give way to a newer
    /// one and stays; and since when one that is to be asked holds nothing
    /// (`renews`).
    stays: bool,
    rests: Option<Instant>,
    /// When it went on elsewhere, where the person said since to send here all
    /// the same.
    pub(super) here: Option<f64>,
    /// The computer it is to go on on, as its person said so just now and its
    /// program has yet to say.
    pub(super) leaving: Option<String>,
    /// The session of one that is followed, as its computer tells of it now:
    /// what is asked is meant for it, and for none shown there later.
    pub session: Option<String>,
    pub route: Connection,
    pub(super) line: Option<Line>,
    pub conv: Conversation,
    pub(super) opened: feed::Opened,
    pub(super) cache: feed::Cache,
    pub(super) built: Option<(BuiltFor, Built)>,
    /// The time those rows tell, by the clock of its program: all of them the
    /// same, whichever were built anew since.
    told: f64,
    /// How far the feed is scrolled, in points from its top; whether it
    /// follows the end; and what is kept in its place when it does not.
    pub(super) top: f64,
    pub(super) follow: bool,
    pub(super) place: super::place::Place,
    /// How many items it held as it was looked last at which can go.
    pub(super) kept: usize,
    /// What moves the view by itself.
    pub(super) moving: Option<super::moving::Moving>,
    /// Where the view stands once something was sent.
    pub(super) after_sending: AfterSending,
    pub(super) paths: super::paths::Paths,
    pub(super) numbers: super::pulls::numbers::Numbers,
    pub(super) pages: super::visual::Pages,
    /// The item a jump led to, and when.
    pub(super) landed: Option<(String, Instant)>,
    /// Where in its text that was written, where it led to a part of it; and
    /// what a press leads to that was made since the last frame.
    pub(super) landed_at: Option<std::ops::Range<usize>>,
    pub(super) leads: Option<super::leads::Leads>,
    pub(super) left_off: super::left_off::LeftOff,
    /// The card of its find, over the feed's top right, in pixels of the
    /// window: the first rows can be scrolled out from under it.
    pub(super) find_card: Option<Rect>,
    /// Requests asked and not answered, by key.
    pub(super) asked: Vec<(String, J)>,
    /// Where a person writes, and where its parts were drawn last.
    pub composer: super::composer::Composer,
    pub(super) spelling: super::spelling::Spelling,
    pub(super) dock: super::composer::Dock,
    pub(super) dock_hits: Vec<(super::composer::Press, Rect)>,
    /// Since when Stop stands where Send stood.
    pub(super) turned: Option<Instant>,
    /// When a message last went from the field.
    pub(super) went: Option<Instant>,
    /// When Esc last closed something over the field.
    pub(super) closed: Option<Instant>,
    pub(super) dock_hover: Option<super::composer::Press>,
    /// The thing in the field's words that was pressed.
    pub(super) thing_pressed: Option<(crate::app::multiline::pieces::Piece, usize)>,
    pub(super) dock_pressed: Option<super::composer::Press>,
    /// The effort a key stepped to, until the agent has it.
    pub(super) level: Option<super::stepping::Level>,
    /// When a key or a word was last typed in it.
    pub typed: Option<Instant>,
    /// Whether something is being said into it now.
    pub(super) saying: bool,
    pub(super) said: super::said::Said,
    /// The conversations to go on with instead, while nothing was said here.
    pub(super) to_resume: super::to_resume::ToResume,
    /// Where the person is in the card the agent asks with, and what of
    /// it can be pressed.
    pub(super) asking: Option<super::asking::Asking>,
    /// When a card was last answered here.
    pub(super) answer_sent: Option<Instant>,
    /// Why the answer before did not go, as it is said over the field.
    pub(super) not_taken: Option<String>,
    pub(super) card_hits: Vec<(super::asking::Pick, Rect)>,
    /// The folders the card asks about where they are several: where each
    /// stands, whole and as it is shown.
    pub(super) card_folders: Vec<(Rect, String, String)>,
    pub(super) card_hover: Option<super::asking::Pick>,
    pub(super) card_pressed: Option<(Option<String>, super::asking::Pick)>,
    /// What is typed on a card that asks for a key.
    pub(super) keying: super::secret::Keying,
    /// What the person is to do elsewhere, as it stood over the field last.
    pub(super) waits: super::waits::Waits,
    /// Questions answered here whose card went before their answer was
    /// taken or refused: whole, for one that was refused was never answered.
    pub(super) answering: Vec<super::asking::Asking>,
    /// Where they were in the cards that wait while another one stands over
    /// the field.
    pub(super) aside: Vec<super::asking::Asking>,
    /// The question shown last, a question the agent no longer shows that
    /// stays in sight a moment, and questions that went with what was
    /// chosen and written for them, should they be asked again (0.30.2).
    pub(super) shown_ask: Option<super::model::Item>,
    pub(super) lingering: Option<(super::model::Item, Instant)>,
    pub(super) left: Vec<super::answers::Left>,
    /// Since when the chat is ready with questions kept on the disk not
    /// asked again (0.31).
    pub(super) kept_since: Option<Instant>,
    pub(super) spin: u8,
    /// What it drew last has the ring of tests that still run.
    pub(super) turns: bool,
    /// A form asked for while it worked, to ask for once it stopped.
    pub(super) form_after_stop: Option<&'static str>,
    /// How high the card may be, where the dock would leave the feed too
    /// little, and how far its inside is scrolled.
    pub(super) card_cap: std::cell::Cell<Option<f64>>,
    pub(super) card_scroll: f64,
    pub(super) card_rect: Option<Rect>,
    /// How high it was, uncut, as it was drawn last.
    pub(super) card_full: f64,
    /// What waits, at the conversation's end, as it was drawn last.
    pub(super) slot: super::queue::Slot,
    /// How wide the column was measured, and how many rows of an
    /// approval's command there is room for.
    pub(super) card_width: std::cell::Cell<f64>,
    pub(super) code_room: std::cell::Cell<Option<usize>>,
    /// The line over the field gave way, in a window too low for it
    /// beside what is asked at the foot (0.30).
    pub(super) line_dropped: std::cell::Cell<bool>,
    /// Where the cards were drawn last: their column and their foot.
    pub(super) cards_place: Option<(Rect, i32)>,
    /// The field as it was drawn last, with all that stands over it.
    pub foot: Option<Rect>,
    /// The approval asked for whole, having come cut, and the one whose
    /// whole came: what it still lacks past 4 MB is not to be had.
    whole_asked: Option<String>,
    /// The step whose output is copied once all of it is here, and since when.
    copies: Option<(String, Instant)>,
    pub(super) whole_got: Option<String>,
    /// The messages before those held.
    pub(super) earlier: super::earlier::Earlier,
    /// What is on its way of turns that were told folded.
    pub(super) missing: super::turns::Missing,
    /// What turns changed in a file, on its way.
    pub(super) reads: super::of_turn::Reads,
    pub lost: Option<String>,
    /// When it was, until that is said (`lost_yet`).
    pub(super) lost_at: Option<Instant>,
    /// What the window says of the computer while it does not answer, and
    /// the button that leads back to it.
    pub(super) away: Option<(String, Option<&'static str>)>,
    /// What is said of its row while that is out of the list, and the button
    /// that brings it back.
    pub(super) put_away: Option<(String, &'static str)>,
    /// Whether its agent can be put to sleep now, as the list has it.
    pub(super) can_sleep: bool,
    /// What the agent says of itself stands whole, one under another.
    pub(super) says_all: bool,
    /// How many other agents were given the same task, each in a workspace
    /// of its own, until the person chose among them.
    pub(super) abreast: usize,
    /// One of those works on it now.
    pub(super) abreast_works: bool,
    /// Codex is still to be told whether it may run Moonship's hook, and no
    /// chat said so before.
    pub(super) unapproved: bool,
    /// The notices over the field as they were drawn last: what each
    /// tells, where it stands and its words.
    pub(super) notices_said: Vec<(&'static str, Rect, String)>,
    pub hover: Option<Hit>,
    /// The keyboard in the conversation, and what it is at there.
    pub(super) walk: super::stops::Walk,
    /// What of it a screen reader was told.
    pub(super) spoken: super::heard::Said,
    /// The item the pointer is over, where it can be copied; and what was
    /// copied last, which says so for a moment.
    pub over: Option<String>,
    pub(super) copied: Option<(String, Instant)>,
    /// The message whose buttons under it were pressed last, and when.
    pub(super) pressed_below: Option<(String, Instant)>,
    /// What was just taken out of those that wait, or dismissed.
    pub(super) taken: Vec<super::taken::Taken>,
    pub(super) pressed: Option<Hit>,
    pub selection: Option<(Point, Point)>,
    /// What a press took and still holds, for a drag to go on from.
    selecting: Option<(Grain, (Point, Point))>,
    /// When it was last shown: a chat not shown for a while lets its line
    /// go, and keeps what it holds.
    pub seen: Instant,
    /// What was asked of the window, for it to do: open Changes, a link.
    pub wants: Vec<Want>,
    /// Who holds the conversation, as the window knows it when it draws:
    /// for the model's chip.
    pub held_by: Option<super::composer::HeldBy>,
    keys: u64,
    /// When it was opened, and how long until its first part was read.
    opened_at: Instant,
    ready: Option<std::time::Duration>,
    /// How far each table that moves sideways was moved, by its row.
    pub(super) pans: std::collections::HashMap<(String, u8), Vec<f64>>,
    /// Where the field's caret was drawn, for the input method.
    pub caret: Option<Rect>,
    /// The folders of the workspace beside the one the agent works in, where
    /// its files go by repository.
    pub beside: Vec<String>,
    /// The files of the workspace, for "@", as the window last knew them,
    /// their list being read, the place of the "@" it is read for, when it
    /// is to be read (no time once it was), and how often that failed.
    pub files: Option<std::sync::Arc<crate::review::files::Catalog>>,
    pub(super) files_coming: Option<std::sync::mpsc::Receiver<Option<crate::review::files::Catalog>>>,
    pub(super) files_at: Option<usize>,
    pub(super) files_due: Option<Instant>,
    /// Since when a name is written before they are read.
    pub(super) files_awaited: Option<Instant>,
    pub(super) files_failed: u32,
    /// Whether it has the keys: the Pane in front.
    pub focused: bool,
    /// What its find bar looks for, and how many matches were drawn last.
    pub(super) find: Option<super::find::Find>,
    found_drawn: usize,
    /// Pictures sent and to be sent, as thumbnails; and how a thread that
    /// made one wakes the window.
    pub(super) pictures: super::pictures::Pictures,
    /// What it has seen of its diagrams and formulas.
    drawings: super::drawing::Seen,
    /// The picture shown large in the chat's place, and what of it the
    /// pointer is over and pressed.
    pub(super) looking: Option<super::looking::Which>,
    /// The file that is looked at over the chat, or on its way there.
    pub(super) glance: Option<super::glance::Glance>,
    /// What of the web's pictures this chat is laid out with.
    pub(super) web_seen: u64,
    pub(super) other: super::other_branch::OtherBranch,
    pub(super) look_hover: Option<super::looking::Spot>,
    pub(super) look_pressed: Option<super::looking::Spot>,
    /// How close it is looked at, and where.
    pub(super) look_lens: crate::app::lens::Lens,
    /// What was asked of which picture before its bytes were here, done as
    /// they come.
    pub(super) look_asked: Option<(super::looking::Which, &'static str)>,
    pub(super) waker: desktop::window::Waker,
    /// The head, the rail, the strip and the card about the conversation.
    pub(super) reading: super::reading::Reading,
    /// What of it is read aloud (0.52).
    pub(super) read: super::aloud::Read,
    pub(super) messages: super::messages::Messages,
    /// The panel a command opened over the field (0.29), and where the
    /// pointer is, for it to light what it is over.
    pub panel: Option<super::panel::Open>,
    pub panel_pointer: Option<(f64, f64)>,
    /// What the open panel's part under the pointer says in its tip.
    pub panel_tip: Option<String>,
    /// A picture being marked up in the chat's place (0.29).
    pub marking: Option<Box<super::marking::Marking>>,
    /// What taking back keeps of this chat (0.29).
    pub(super) takeback: super::takeback::Kept,
    /// Where the conversation came from and what came of it (0.52).
    pub(super) kin: super::kin::Kin,
    /// Of the other conversations its agent's program was had to show in
    /// the Terminal.
    pub(super) there: super::there::There,
    /// Words after `/plan`, until the agent plans.
    pub(super) planning: Option<super::planning::Planning>,
    /// The line over the field while its plan is used up.
    pub(super) going: super::going_on::Line,
    /// What was begun about a turn that failed.
    pub(super) mending: super::failure::Mending,
    /// A sign-in that was begun here, which its program goes on with (0.57).
    pub(super) begun: Option<super::signs::Begun>,
    /// The notes on the lines of its plans.
    pub(super) plans: super::plan_notes::Plans,
    /// The files that stayed behind which are brought from here, where they
    /// were ticked, and what of them is on its way (0.50).
    pub(super) brings: Option<super::asking::Behind>,
    pub(super) bringing: Vec<String>,
    /// Whether somebody looks on as its answers are written, and the words may
    /// come one after another.
    pub even: bool,
    /// The conversation of a sub-agent that is open beside this one or over
    /// it (0.52). In that one: that it lies in another, which draws what
    /// stands around it; and the sub-agent in it whose own is to be opened.
    pub(super) side: Option<Box<super::side::Side>>,
    pub(super) inner: bool,
    pub(super) into: Option<String>,
    pub(super) chosen_bar: super::chosen_bar::ChosenBar,
    /// The row that was right-clicked last, and its kind.
    kind_there: Option<(String, crate::settings::hides::RowKind)>,
    /// The box that is pulled higher or lower.
    pub(super) pulled: Option<super::grip::Pulled>,
    /// The film or the sound that plays in it, and the pictures of the others.
    pub(super) films: super::films::Films,
    /// Where the pointer was first moved with a picture or a file held.
    pub(super) drag_from: Option<(f64, f64)>,
    /// The pull requests of the repositories it changed something in, as they
    /// were told of last.
    pub(super) repositories: Vec<(String, String)>,
}

/// The action of a card or a note that the window does itself: it shows the
/// Terminal.
pub(super) const TERMINAL: &str = "terminal";
/// What a step's line has more letters than may be cut in it, and how many of
/// them its tip has at most.
const LONG_LINE: usize = 40;
const LONGEST_LINE: usize = 400;
/// That of a note about a file that was not copied: once more (0.50).
pub(super) const COPY_AGAIN: &str = "copy-again";

/// The one of a note that says it could not start, which starts it again.
const START_AGAIN: &str = "start-again";

/// What a chat asks the window to do.
#[derive(Debug, Clone)]
pub enum Want {
    /// A link pressed in the chat of a Terminal.
    Open(u32, String),
    /// What comes of another agent going on, and of a scheduled task.
    OtherAgent(super::other_agent::Ask),
    /// Files dragged out of a chat, to where they are let go (0.54).
    DragOut(Vec<String>),
    /// A page an MCP server asked for: it opens in the person's own browser,
    /// where they are signed in, wherever it is.
    OpenOutside(u32, String),
    /// The page where a person signs its agent in to an MCP server.
    SignIn(u32, String),
    /// The list of MCP servers of the chat's computer: at a server of it, or
    /// where one is added.
    Servers(Option<String>),
    /// What came of a call of a page: the page's number as it is open, that
    /// of the call in it, and what it is told.
    PageTold(u32, f64, J),
    /// The pull request its agent opened, by its address.
    Pull(u32, String),
    /// A file its agent changed, by the name the agent gave it.
    Changed(u32, String),
    /// Files to choose, for the chat in front: to go with its message, or
    /// to be `named` in a Helper's; and `folders` where they can be named.
    Choose { named: bool, folders: bool },
    /// A folder of the computer of the chat in a Terminal: to be named in its
    /// message, or for the chat to go on in.
    Folder(u32, bool),
    /// A menu of an option of the chat in a Terminal, under a place.
    Menu(u32, String, Rect),
    /// A file of the folder of the chat in a Terminal, at a line.
    File(u32, String, usize),
    /// The same, over the chat (`glance`).
    Glance(u32, String, usize),
    /// A file elsewhere on this computer, shown in its folder.
    Show(String),
    Changes,
    /// Put to Sleep, of the agent of a Terminal.
    Sleep(u32),
    /// The Terminal of the conversation shown, in its place.
    Terminal(u32),
    /// Another conversation of this chat's computer, by its Terminal.
    Visit(u32),
    Clipboard(String),
    /// The same with its look, where that is more than its words.
    Words(Copied),
    /// A picture of the conversation, by its name, to be opened as the
    /// system opens one; and one to be copied.
    Picture(String, std::sync::Arc<Vec<u8>>),
    CopyPicture(std::sync::Arc<Vec<u8>>),
    /// One to be kept as a file, by its name, where the person says.
    SavePicture(String, std::sync::Arc<Vec<u8>>),
    /// What reading a conversation asks: a menu, a new name.
    Reading(super::reading::Read),
    /// A command of Moonship's the window does, typed in the chat of a
    /// Terminal: its name and the words after it (0.29).
    Slash(u32, String, String),
    /// A menu of the chat's own, under a place, or at the pointer where a
    /// right click asked for it: each line's title, whether it holds now,
    /// and the key it answers `Talk::picked` with.
    Pick(u32, Vec<(String, bool, String)>, Option<Rect>),
    /// A file of this computer to read, as the system opens one.
    Read(String),
    /// What taking back asks of the window (0.29).
    Takeback(super::takeback::Ask),
    /// All of the conversation as a file, by its name, or why there is none.
    Exported(u32, Result<(String, std::sync::Arc<Vec<u8>>), String>),
    /// The agent of the chat of a Terminal needs something of Moonship's
    /// first: the question that names it.
    SetUp(u32),
    /// The computer the chat is on, that does not answer, again.
    Reach,
    /// Codex itself, which asks at its start whether it may run Moonship's
    /// hook; and that this chat said that it does.
    Approve(u32),
    Heard(u32),
    /// A chat its plan stopped goes on now with another profile, chosen
    /// under a place where it names none, handed these words.
    Carry(u32, Rect, String),
    /// The account the chat of a Terminal runs with is signed in, so that the
    /// turn that failed for it, by its item, goes on; and another agent or
    /// account is chosen to go on with that conversation (0.51).
    Login(u32, String),
    /// The agent of the chat of this Terminal is too old for it: it is to be
    /// updated (0.53).
    Update(u32),
    Another(u32),
    /// The conversation of a Terminal is put away in the list for so many
    /// seconds, until its plan starts anew (0.51).
    Snooze(u32, u64),
    /// A file of this computer outside the chat's folder, to read as text
    /// (0.29, parity).
    Text(String),
    /// The menu of a message of the chat in a Terminal, right-clicked: the
    /// person's, an answer or a note, by its item (0.29), where it was one;
    /// first in it the link or the file that lay under the pointer.
    Message(u32, Option<String>, Option<Hit>),
    /// The conversation of a Terminal back in the folder it was in before it
    /// turned into a project (0.50).
    Undo(u32),
    /// That one is to go on in a folder its agent made, as a project.
    Turn(u32, String),
    /// A command from the chat of a Terminal, at the prompt of a new one in
    /// its folder.
    Run(u32, String),
    /// A file that stayed behind in the project `root` on the computer
    /// `from`, for the chat of a Terminal (0.50).
    Bring { terminal: u32, from: String, root: String, path: String },
    /// What was sent from the chat of a Terminal out of sight has not gone:
    /// a file of it did not get there.
    Stays { computer: String, terminal: u32, why: String },
    /// What was sent went: on to the next waiting agent.
    Onward,
    /// A conversation named in the words of a message, to open; and where
    /// these stand.
    Talked(super::pills::Talked, Rect),
    /// The row of this conversation back into the list.
    BringBack(u32),
    /// What the agents that were given the same task as this conversation made
    /// of it, beside each other; or the work of this one is to be kept (0.53).
    Compare(u32),
    KeepOne(u32),
    /// Something in the chat that is talked into waits for the words: talking
    /// ends (0.51).
    EndsSaying,
    /// A page an agent drew into its answer in the chat of a Terminal, to be
    /// opened large.
    Page(u32, Box<super::visual::Whole>),
    /// The scheduled task that sent a message, by its id; and a page of
    /// Moonship's browser a step worked with, by its number (0.53).
    Task(String),
    ShowPage(u32),
    /// What came of saving a plan in the project (0.53).
    PlanFile(u32, super::under::PlanFile),
    /// What reads aloud is to do so another way, or from somewhere else
    /// (0.52).
    Aloud(super::aloud::Asks),
    /// What one that goes on elsewhere asks (0.52).
    Carried(super::carried::Ask),
    /// The press the window is at is for the page that stands in this place.
    PressPage(u32),
    /// A command of the menus, for the chat of a Terminal and the words that
    /// are chosen in it (0.53).
    Command(u32, Command),
    /// Another conversation of its computer goes on in the place of the chat
    /// of a Terminal, in which nothing was said; and what a right click on
    /// one offers, beside its row (0.55).
    Resume(u32, Box<crate::app::conversations::Conversation>),
    ResumeMenu(Box<crate::app::conversations::Conversation>, Rect),
}

impl Talk {
    /// `name` is what its unsent words are kept by; `followed` whether the
    /// conversation goes on in the Terminal's own program.
    pub fn new(view: View, route: &Connection, terminal: u32, name: Option<&str>, followed: bool) -> Talk {
        let mut talk = Self::made(view.waker(), route, terminal, name, followed);
        talk.line = Some(Line::open(view, route, terminal, followed));
        talk.restore_files();
        // What an earlier window kept of its questions (0.31).
        talk.read_kept_asks();
        talk
    }

    /// The same, with no line to its program yet.
    pub(super) fn made(waker: desktop::window::Waker, route: &Connection, terminal: u32, name: Option<&str>, followed: bool) -> Talk {
        let mut composer = super::composer::Composer::new(name);
        composer.elsewhere = (!route.remote()).then(|| super::elsewhere::Elsewhere::new(&waker));
        Talk {
            terminal,
            followed,
            stays: false,
            rests: None,
            here: None,
            leaving: None,
            session: name.filter(|_| followed).map(str::to_owned),
            route: route.clone(),
            line: None,
            conv: Conversation::default(),
            composer,
            spelling: Default::default(),
            dock: Default::default(),
            dock_hits: vec![],
            turned: None,
            went: None,
            closed: None,
            dock_hover: None,
            thing_pressed: None,
            dock_pressed: None,
            level: None,
            typed: None,
            asking: None,
            aside: vec![],
            answer_sent: None,
            not_taken: None,
            card_hits: vec![],
            card_folders: vec![],
            card_hover: None,
            card_pressed: None,
            keying: Default::default(),
            waits: Default::default(),
            answering: Vec::new(),
            shown_ask: None,
            lingering: None,
            left: Vec::new(),
            kept_since: None,
            spin: 0,
            turns: false,
            form_after_stop: None,
            card_cap: std::cell::Cell::new(None),
            card_scroll: 0.,
            card_rect: None,
            card_full: 0.,
            slot: super::queue::Slot::default(),
            card_width: std::cell::Cell::new(720.),
            code_room: std::cell::Cell::new(None),
            line_dropped: std::cell::Cell::new(false),
            cards_place: None,
            foot: None,
            whole_asked: None,
            copies: None,
            whole_got: None,
            opened: feed::Opened::default(),
            cache: feed::Cache::default(),
            built: None,
            top: 0.,
            find_card: None,
            follow: true,
            place: Default::default(),
            kept: 0,
            moving: None,
            after_sending: Default::default(),
            told: 0.,
            paths: Default::default(),
            numbers: Default::default(),
            pages: Default::default(),
            landed: None,
            landed_at: None,
            leads: None,
            left_off: Default::default(),
            asked: vec![],
            earlier: Default::default(),
            missing: Default::default(),
            reads: Default::default(),
            lost: None,
            lost_at: None,
            away: None,
            put_away: None,
            can_sleep: false,
            says_all: false,
            abreast: 0,
            abreast_works: false,
            unapproved: false,
            notices_said: vec![],
            hover: None,
            walk: super::stops::Walk::default(),
            spoken: Default::default(),
            over: None,
            copied: None,
            pressed_below: None,
            taken: Vec::new(),
            pressed: None,
            selection: None,
            selecting: None,
            seen: Instant::now(),
            wants: vec![],
            held_by: None,
            saying: false,
            said: Default::default(),
            to_resume: Default::default(),
            keys: 0,
            opened_at: Instant::now(),
            ready: None,
            pans: Default::default(),
            caret: None,
            focused: false,
            find: None,
            found_drawn: 0,
            pictures: Default::default(),
            drawings: Default::default(),
            looking: None,
            glance: None,
            web_seen: 0,
            other: super::other_branch::OtherBranch::default(),
            look_hover: None,
            look_pressed: None,
            look_lens: Default::default(),
            look_asked: None,
            reading: Default::default(),
            read: Default::default(),
            messages: Default::default(),
            takeback: Default::default(),
            kin: Default::default(),
            there: Default::default(),
            planning: None,
            waker,
            going: Default::default(),
            mending: Default::default(),
            begun: None,
            plans: super::plan_notes::Plans::new(name.filter(|_| !followed)),
            brings: None,
            bringing: Vec::new(),
            beside: Vec::new(),
            files: None,
            files_coming: None,
            files_at: None,
            files_due: None,
            files_awaited: None,
            files_failed: 0,
            panel: None,
            panel_pointer: None,
            panel_tip: None,
            marking: None,
            even: false,
            side: None,
            inner: false,
            into: None,
            chosen_bar: Default::default(),
            kind_there: None,
            pulled: None,
            films: Default::default(),
            drag_from: None,
            repositories: Vec::new(),
        }
    }

    /// Opens the line again after it was let go.
    pub fn wake(&mut self, view: View) {
        if self.line.is_none() {
            self.left_off.waits();
            let line = Line::open(view, &self.route, self.terminal, self.followed);
            line.hold(&self.conv.epoch, self.conv.n);
            self.line = Some(line);
        }
    }

    /// Its window is another now. Nothing of it begins anew: its line goes
    /// on, and what goes on for it wakes this one.
    pub fn moved(&mut self, view: View) {
        self.waker = view.waker();
        if let Some(marking) = &mut self.marking {
            marking.waker = view.waker();
        }
        if let Some(line) = &self.line {
            line.wakes(view.waker());
        }
        if let Some(side) = self.side_talk() {
            side.moved(view);
        }
        // What the pointer is over and what a press holds were of the other
        // window.
        (self.hover, self.pressed, self.selecting, self.over) = (None, None, None, None);
        (self.dock_hover, self.dock_pressed, self.card_hover, self.card_pressed) = (None, None, None, None);
        (self.look_hover, self.look_pressed, self.panel_pointer) = (None, None, None);
        self.seen = Instant::now();
    }

    /// How much of the work it shows, as the settings say.
    pub fn set_shows(&mut self, steps: crate::settings::Steps, hides: &crate::settings::hides::Hides) {
        if let Some(side) = self.side_talk() {
            side.set_shows(if steps.said_only() { crate::settings::Steps::Everything } else { steps }, hides);
        }
        if self.opened.shows != steps || self.opened.hides != *hides {
            self.opened.shows = steps;
            self.opened.hides.clone_from(hides);
            self.opened.revealed.clear();
            self.opened.rev += 1;
        }
    }

    /// Lets the line go; what is held stays.
    pub fn rest(&mut self) {
        (self.line, self.rests) = (None, None);
    }

    /// Opens the line anew where a newer program can be behind it. The one
    /// that follows a conversation goes on over an update as it was, and
    /// gives way to the installed one where a line is opened while it holds
    /// nothing of its own (`chat::reach`). A window that goes on with an older
    /// one asks again once that rests.
    pub(super) fn renew(&mut self, view: View) {
        if self.line.is_some() && self.renews() {
            self.rest();
            self.wake(view);
        }
    }

    /// Whether an older program behind it is asked now: once it has held
    /// nothing for a moment. One at work again as it is asked is let be, and
    /// asked at its next rest; one that stays though it holds nothing is asked
    /// no more, for its computer may have none that is newer. None is under a
    /// person who reads further up or has something open here, for the new one
    /// tells the whole anew, or while something is on its way or a file lies
    /// with the words: the older one has that.
    fn renews(&mut self) -> bool {
        use crate::update::Version;
        let older = || self.conv.hello.str("version").and_then(Version::parse).is_some_and(|version| version < Version::current());
        let open = || !self.follow || self.opened.any() || self.selection.is_some() || self.find.is_some() || self.looking.is_some() || self.marking.is_some() || self.glance.is_some() || self.panel.is_some() || self.side.is_some();
        let waits = || !self.asked.is_empty() || self.planning.is_some() || self.lingering.is_some() || self.composer.editing.is_some() || self.composer.files.iter().any(|file| !file.there);
        if !self.followed || self.stays || !self.conv.ready || self.lost.is_some() || !older() || open() || waits() || !self.holds_nothing() {
            self.rests = None;
            return false;
        }
        // Nothing else may move in the window until then.
        let waker = &self.waker;
        let since = self.rests.get_or_insert_with(|| {
            waker.wake_after(RESTS + Duration::from_millis(5));
            Instant::now()
        });
        self.stays = since.elapsed() >= RESTS;
        self.stays
    }

    /// Whether the program behind it holds nothing that would go with it.
    fn holds_nothing(&self) -> bool {
        crate::chat::quiet(&self.conv.state, self.conv.items.iter().map(|item| &item.j))
    }

    /// Whether an Agent opened it as its Helper: it takes words alone, and
    /// what it may do is chosen for one message at a time.
    pub(super) fn helper(&self) -> bool {
        self.conv.state.flag("helper")
    }

    pub fn dock_pressed_any(&self) -> bool {
        self.dock_pressed.is_some() || self.card_pressed.is_some() || self.panel.as_ref().is_some_and(|o| o.pressed)
    }

    pub fn resting(&self) -> bool {
        self.line.is_none()
    }

    pub(super) fn new_key(&mut self) -> String {
        self.keys += 1;
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        format!("w{:x}-{}-{}", nanos, std::process::id(), self.keys)
    }

    /// Asks the program; the answer comes back as a line with its key.
    pub fn ask(&mut self, request: J) -> String {
        let key = self.new_key();
        self.ask_by(key.clone(), request);
        key
    }

    /// The same, by a key of an earlier request.
    pub(super) fn ask_by(&mut self, key: String, request: J) {
        let request = self.addressed(&key, request);
        self.say(key, request);
    }

    /// `request` with its `key`, for the conversation shown now; what the
    /// agent is told, and what goes to it, for the folder shown now: where it
    /// works in another by then, the program holds it (0.50).
    pub(super) fn addressed(&self, key: &str, request: J) -> J {
        let mut request = request.with("key", key);
        let folder = self.conv.folder();
        if matches!(request.str("do"), Some("send" | "answer" | "now")) && request.get("in").is_none() && !folder.is_empty() {
            request.set("in", folder);
        }
        match &self.session {
            Some(session) => request.with("for", session.as_str()),
            None => request,
        }
    }

    pub(super) fn say(&mut self, key: String, request: J) {
        if matches!(request.str("do"), Some("send" | "answer" | "shell")) {
            self.has_read();
        }
        if request.str("do") == Some("send") {
            self.taken.clear();
        }
        if let Some(line) = &self.line {
            line.say(&request);
        }
        self.asked.push((key, request));
    }

    /// Takes what the line heard; whether anything changed.
    pub fn poll(&mut self) -> bool {
        self.ask_find();
        // Nothing may be drawn while a page is not there yet.
        self.pages_later();
        // A picture made meanwhile is drawn; what was copied is a button
        // again, and so is what was done to a pull request.
        let again = self.copied.take_if(|(_, at)| at.elapsed() >= COPIED).is_some() | self.taken_over() | self.steps_on() | self.ring_goes() | self.turns_stand() | self.earlier_stands() | self.files_read() | self.pulls_look(self.conv.now());
        let drawn = self.drawings.poll();
        if drawn {
            self.look_came();
        }
        let made = self.pictures.poll() | self.marking_poll() | self.planning_tick() | self.jpegs_came() | self.elsewhere_came() | self.number_waits() | self.web_came() | self.chosen_comes() | self.film_goes_on() || again || drawn;
        let heard = self.line.as_ref().map(Line::take).unwrap_or_default();
        let told = if heard.is_empty() { made } else { self.hear(heard) };
        self.code_comes();
        self.writes_on() | told | self.side_goes_on()
    }

    /// What its program said since it was heard last, in its order; whether
    /// anything changed.
    pub(super) fn hear(&mut self, heard: Vec<Heard>) -> bool {
        let mut changed = Changed::default();
        let mut redraw = false;
        let mut again = false;
        let changing = self.changing();
        for heard in heard {
            let Some(heard) = self.side_hears(heard) else { continue };
            match heard {
                Heard::Open => {
                    (self.lost, self.lost_at) = (None, None);
                    self.earlier.anew();
                    self.missing.anew();
                    redraw = true;
                    // What was asked and not answered is asked again: its
                    // key makes it count once.
                    for (_, request) in &self.asked {
                        if let Some(line) = &self.line {
                            line.say(request);
                        }
                    }
                }
                Heard::Lost(why) => {
                    (self.lost, self.lost_at) = (Some(why), Some(Instant::now()));
                    self.left_off.waits();
                    self.lost_planning();
                    redraw = true;
                }
                Heard::Line(value) => {
                    if let Some(key) = value.str("re").map(str::to_owned) {
                        let asked = self.asked.iter().position(|(k, _)| *k == key).map(|at| self.asked.remove(at).1);
                        let before = asked.as_ref().and_then(|request| request.str("before")).map(str::to_owned);
                        if let Some(request) = &asked {
                            redraw |= self.answered(request, &value);
                        }
                        if asked.is_some_and(|request| self.note_ask_told(&request, &value)) {
                        } else if self.turn_told(&key, &value) {
                            changed.items = true;
                        } else if let Some(came) = self.earlier_told(&key, before.as_deref(), &value) {
                            changed.older = true;
                            changed.items |= came;
                        } else if let Some(item) = value.get("item") {
                            if let Some(id) = item.str("id").filter(|id| self.whole_asked.as_deref() == Some(*id)) {
                                self.whole_got = Some(id.to_owned());
                            }
                            // More of what it printed is over what was read.
                            let id = item.str("id").unwrap_or_default().to_owned();
                            if self.opened.out.contains_key(&id) {
                                self.hold_under(&id);
                            } else if self.opened.steps.contains(&id) {
                                self.hold_opening(&Act::Step(id.clone()));
                            }
                            changed.items |= self.conv.whole(&value).items;
                            // As it is now: asked for once more it is the
                            // same. After a while something else was copied.
                            if self.copies.take_if(|(waits, _)| *waits == id).is_some_and(|(_, since)| since.elapsed() < COPIES) {
                                self.copy_here(&id);
                            }
                        }
                    } else {
                        // Another connection, maybe to another program: it
                        // has had no draft of this field yet (0.30.2).
                        if value.get("hello").is_some() {
                            let had = self.composer.synced.take();
                            self.composer.synced_before = had.or(self.composer.synced_before.take());
                        }
                        let c = self.conv.apply(&value);
                        if value.flag("ready") {
                            self.left_off.ready();
                            again = true;
                        }
                        // At work again as it was asked to give way.
                        if value.flag("ready") && !self.holds_nothing() {
                            self.stays = false;
                        }
                        changed.items |= c.items;
                        changed.state |= c.state;
                        changed.epoch |= c.epoch;
                        changed.other |= c.other;
                    }
                }
            }
        }
        if again {
            self.change_on();
        }
        if changed.state {
            self.bring_wanted();
        }
        if self.ready.is_none() && self.conv.ready {
            self.ready = Some(self.opened_at.elapsed());
        }
        self.began_anew();
        super::kin::tend(self);
        if self.conv.ready {
            super::panels::read(self);
        }
        if changed.epoch {
            if changed.other {
                self.close_side();
            }
            self.stay(changed.other);
            self.selection = None;
            self.missing = Default::default();
            self.earlier.anew();
            self.paths = Default::default();
            self.pages.renew(changed.other);
            self.messages = Default::default();
            self.find.iter_mut().for_each(super::find::Find::renew);
            self.asked.retain(|(_, request)| !matches!(request.str("do"), Some("picture" | "media" | "paths" | "visual" | "find" | "page-tool")));
            self.page_calls_over();
            self.pictures.renew();
            self.films.renew(changed.other);
            self.cache.pace = Default::default();
            super::takeback::opened(self);
        }
        if changed.epoch || again {
            self.pages_anew();
        }
        self.follow_ask();
        // An approval past 64 KB came as its beginning: it is fetched whole
        // before anything can be allowed.
        if let Some(ask) = self.open_ask().filter(|a| a.j.flag("cut")).map(|a| a.id.clone())
            && self.whole_asked.as_deref() != Some(ask.as_str())
        {
            self.whole_asked = Some(ask.clone());
            self.ask(J::obj().with("do", "item").with("id", ask));
        }
        self.after_stop();
        for id in std::mem::take(&mut self.conv.stale) {
            self.ask(J::obj().with("do", "item").with("id", id));
        }
        if let Some(line) = &self.line {
            line.hold(&self.conv.epoch, self.conv.n);
        }
        self.heard_there(changing);
        if changed.any() {
            self.reading.heard(&self.conv, self.follow, changed.epoch);
            self.stopped_stands();
        }
        self.came_back() || redraw || changed.any()
    }

    /// The rows, built anew when the items, what is opened, the column, the
    /// text's size or a running time changed: only those of what changed,
    /// where that can be told.
    pub(super) fn rows(&mut self, width: f64) -> &Built {
        let _size = super::size::held();
        self.lay_notes(width);
        let now = self.conv.now();
        self.pulls_look(now);
        let told = || ["now", "compacting"].iter().any(|told| self.conv.state.get(told).is_some());
        // What a turn left going counts on as well: over it, and in its row.
        let ticking = self.conv.running().is_some() || told() || self.conv.turn_waits() || self.built.as_ref().is_some_and(|(_, built)| built.ticks);
        let tick = if ticking { (now / 1000.) as u64 } else { 0 };
        let key = (self.conv.version(), self.opened.rev, (width * 4.).round() as i64, Size::now(), tick, super::drawing::turned());
        if self.built.as_ref().is_none_or(|(k, _)| *k != key) {
            let top = self.top;
            self.keep_whole();
            // Pictures of this computer's chats can be read to be shown.
            self.cache.thumbs = !self.route.remote();
            let news = self.conv.news();
            let mut before = self.built.take();
            let same = |was: &BuiltFor| (was.1, was.2, was.3, was.5) == (key.1, key.2, key.3, key.5);
            let anew = before.as_mut().filter(|(was, _)| same(was) && !self.place.holds()).and_then(|(was, built)| built.anew(&self.conv, &news, was.4 != key.4));
            match (before, anew) {
                (Some((was, built)), Some(anew)) => {
                    if was.4 != key.4 {
                        self.told = now;
                    }
                    self.rows_anew(key, built, anew, width, self.told);
                }
                (before, _) => {
                    self.told = now;
                    let mut built = feed::build(&self.conv, &mut self.cache, &self.opened, width, now);
                    self.say_around(&mut built, width, now);
                    built.fresh = 0..built.rows.len();
                    let held = super::messages::held(&self.conv, &built);
                    self.messages.renew(&self.conv, held);
                    self.built = Some((key, built));
                    let sight = self.place.holds_sight();
                    if let Some((was, mut before)) = before {
                        let chosen = self.chosen_rows(&before.rows, 0);
                        self.keep_place(&mut before, (was.2, was.3) == (key.2, key.3));
                        // One drawn may lie over what is read, in the same row.
                        if !self.follow && (was.5 != key.5 || sight) {
                            self.keep_in_sight(top, &before.rows);
                        }
                        self.carry_chosen(0, chosen);
                    }
                }
            }
        }
        &self.built.as_ref().unwrap().1
    }

    /// Builds only what `anew` says, and moves what stands under it: what is
    /// read and what is chosen stay where they are.
    fn rows_anew(&mut self, key: BuiltFor, mut built: Built, anew: feed::Anew, width: f64, now: f64) {
        let changed = anew.rows.clone();
        let (chosen, read) = (self.chosen_rows(&built.rows, changed.start), self.read_rows(&built, &changed));
        built.build_anew(anew, &self.conv, &mut self.cache, &self.opened, width, now);
        self.say_around(&mut built, width, now);
        // What came before and was not looked at yet is among them.
        let from = if built.fresh.is_empty() { changed.start } else { built.fresh.start.min(changed.start) };
        built.fresh = from..built.rows.len();
        self.messages.moves(&built.rows, changed.start);
        self.built = Some((key, built));
        if let Some(read) = read {
            self.keep_read(read);
        }
        self.carry_chosen(changed.start, chosen);
        #[cfg(debug_assertions)]
        self.as_a_whole(width, now);
    }

    /// Puts around the rows of what was said what the state says of it, and
    /// over what is new its line.
    fn say_around(&self, built: &mut Built, width: f64, now: f64) {
        let chip = !self.line_dropped.get() && super::reading::works(&self.conv).iter().any(|work| work.agent);
        super::arriving::say(&self.conv, built, width);
        super::now::say(&self.conv, built, width, now, chip);
        self.mark_new(built, width);
    }

    /// While it is made and tested: the rows are the same as if all of them
    /// had been built anew.
    #[cfg(debug_assertions)]
    fn as_a_whole(&mut self, width: f64, now: f64) {
        if self.conv.items.len() > WHOLE_MOST {
            return;
        }
        // Told what no Core tells, as of an item that becomes one of another
        // kind, they may be others. Nothing ends by that but this look.
        #[cfg(all(test, target_os = "linux"))]
        if crate::app::dice::playing() {
            return;
        }
        #[cfg(test)]
        let counted = (feed::ROWS.get(), crate::chat::js::LOOKED.get());
        let mut whole = feed::build(&self.conv, &mut self.cache, &self.opened, width, now);
        self.say_around(&mut whole, width, now);
        let held = super::messages::held(&self.conv, &whole);
        let (_, built) = self.built.as_ref().unwrap();
        if let Some(other) = built.other_than(&whole) {
            panic!("the rows built anew are others than all of them would be: {other}");
        }
        assert!(self.messages.held.iter().zip(&held).all(|(a, b)| (&a.id, a.asked) == (&b.id, b.asked) && (a.y - b.y).abs() < 0.01) && self.messages.held.len() == held.len(), "the messages stand elsewhere");
        #[cfg(test)]
        {
            feed::ROWS.set(counted.0);
            crate::chat::js::LOOKED.set(counted.1);
        }
    }

    /// The rows from `from` on that what is chosen begins and ends in, each
    /// with its place.
    fn chosen_rows(&self, rows: &[Row], from: usize) -> Vec<(usize, Row)> {
        let ends = self.selection.iter().chain(self.selecting.iter().map(|(_, taken)| taken)).flat_map(|(from, to)| [from.row, to.row]);
        ends.filter(|&row| row >= from).filter_map(|row| Some((row, rows.get(row)?.clone()))).collect()
    }

    /// What is chosen in the text stays on its words as rows come and go
    /// around them, from `from` on, and the column gets another width: it
    /// began and ended in the rows `before`. It goes with a row that is not
    /// shown now.
    fn carry_chosen(&mut self, from: usize, mut before: Vec<(usize, Row)>) {
        if self.selection.is_none() && self.selecting.is_none() {
            return;
        }
        let Some((_, built)) = &mut self.built else { return };
        let mut carried = |point: Point| {
            if point.row < from {
                return Some(point);
            }
            let (_, was) = before.iter_mut().find(|(row, _)| *row == point.row)?;
            let (row, now) = built.rows.iter_mut().enumerate().skip(from).find(|(_, now)| now.id == was.id && now.part == was.part)?;
            if let (Body::Box { laid: was, .. }, Body::Box { laid: now, .. }) = (&was.body, &now.body) {
                let (line, char) = if std::rc::Rc::ptr_eq(was, now) { (point.line, point.char) } else { feed::carried(was, now, (point.line, point.char))? };
                return Some(Point { row, line, char });
            }
            let same = match (feed::laid_slot(&mut was.body), feed::laid_slot(&mut now.body)) {
                (Some(was), Some(now)) => std::rc::Rc::ptr_eq(was, now),
                _ => true,
            };
            if same {
                return Some(Point { row, ..point });
            }
            Self::ready_row(was, true, &self.conv, &mut self.cache, &self.opened);
            Self::ready_row(now, true, &self.conv, &mut self.cache, &self.opened);
            let (line, char) = place_after(laid_of(now)?, chars_before(laid_of(was)?, point.line, point.char));
            Some(Point { row, line, char })
        };
        let mut both = |(from, to): (Point, Point)| Some((carried(from)?, carried(to)?));
        self.selection = self.selection.take().and_then(&mut both);
        self.selecting = self.selecting.take().and_then(|(grain, taken)| Some((grain, both(taken)?)));
    }

    /// Where the feed's content starts, in pixels: at the foot of the feed
    /// while it is shorter.
    pub(super) fn origin(&self, frame: &Frame, height: f64) -> f64 {
        let room = frame.height();
        if height + self.room_over(frame) <= room { f64::from(frame.feed.y) / frame.scale + room - height } else { f64::from(frame.feed.y) / frame.scale - self.top }
    }

    /// A row that `holds`, with where its left edge and its top stand in the
    /// window: for a menu that opens at one of its buttons.
    pub(super) fn place_of_row(&mut self, frame: &Frame, holds: impl Fn(&Row) -> bool) -> Option<(&Row, i32, i32)> {
        let (height, _) = self.settle(frame);
        let origin = self.origin(frame, height);
        let row = self.built.as_ref()?.1.rows.iter().find(|row| holds(row))?;
        Some((row, frame.column.x + (row.x * frame.scale).round() as i32, ((origin + row.y) * frame.scale).round() as i32))
    }

    /// How far down the feed its find's card reaches, in points.
    pub(super) fn under_card(&self, frame: &Frame) -> f64 {
        self.find_card.map_or(0., |card| frame.taken_by(card))
    }

    pub(super) fn settle(&mut self, frame: &Frame) -> (f64, f64) {
        self.back_to_place(frame.width());
        // What was asked to be brought into view, by the strip or the rail:
        // a message of the person to the top, as one that was held.
        if let Some(id) = self.reading.bring.take_if(|id| !self.conv.items.is_empty() && !far(&self.conv, id)) {
            let said = |row: &&Row| row.id == id && matches!(row.body, Body::Bubble { .. });
            match self.rows(frame.width()).rows.iter().find(said).map(|row| row.y) {
                Some(y) => self.show_at(y),
                None => self.bring(frame, &id),
            }
            if self.awaits(frame, &id) {
                self.reading.bring = Some(id);
            } else {
                self.land(id);
            }
        }
        self.lead(frame);
        let width = frame.width();
        let room = frame.height();
        self.place_in(room);
        // What waits stands after the last row, in the feed's room.
        let waits = self.slot_height(width);
        self.opens_where_set(width, room, waits);
        self.rows(width);
        let sent = self.risen_row(width);
        if let Some((_, built)) = &mut self.built {
            built.stand_apart(room, waits, sent.is_some());
            built.stand_alone(room, waits, sent);
        }
        let height = self.rows(width).height + waits;
        let start = -self.room_over(frame);
        let end = (height - room).max(start);
        if self.shows_earlier() {
            (self.top, self.follow, self.moving) = (start, false, None);
            self.place.rising.lets_go();
        } else if let Some((top, there)) = sent.and_then(|k| self.risen_top(k, room, start)) {
            (self.top, self.follow) = (top, end - there <= 1.);
        } else if self.follow {
            self.top = end;
        } else if self.place.goes_to_top() {
            self.top = start;
            self.place.go_to_top(self.conv.more);
        }
        self.settle_note(room, end);
        self.top = crate::between(self.top, start, end);
        self.placed(self.origin(frame, height) - f64::from(frame.feed.y) / frame.scale, end);
        self.near(room);
        self.ask_paths(room);
        (height, end)
    }

    /// Lays out again the words of rows near the view, two screens either
    /// way, and lets go of those of the rest, keeping how high they are.
    fn near(&mut self, room: f64) {
        let Some((_, built)) = &mut self.built else { return };
        let near = built.between(self.top - 2. * room, self.top + 3. * room);
        let (were, fresh) = (std::mem::replace(&mut built.near, near.clone()), std::mem::take(&mut built.fresh));
        let end = built.rows.len();
        for k in were.chain(fresh).filter(|k| *k < end && !near.contains(k)).chain(near.clone()) {
            Self::ready_row(&mut built.rows[k], near.contains(&k), &self.conv, &mut self.cache, &self.opened);
        }
    }

    pub(super) fn ready_row(row: &mut Row, close: bool, conv: &Conversation, cache: &mut feed::Cache, opened: &feed::Opened) {
        let Some(how) = row.lay else { return };
        let _size = super::size::held();
        let (id, part) = (row.id.clone(), row.part);
        let Some(slot) = feed::laid_slot(&mut row.body) else { return };
        if close && slot.stub {
            if let Some(item) = conv.get(&id) {
                *slot = cache.near(item, part, how, opened);
            }
        } else if !close && !slot.stub
            && let Some(stub) = cache.far(&id, part)
        {
            *slot = stub;
        }
    }

    /// The words of row `k` laid out, wherever it is.
    pub(super) fn materialize(&mut self, k: usize) {
        if let Some((_, built)) = &mut self.built
            && let Some(row) = built.rows.get_mut(k)
        {
            Self::ready_row(row, true, &self.conv, &mut self.cache, &self.opened);
        }
    }

    pub(super) fn row(&self, k: usize) -> Option<&Row> {
        self.built.as_ref()?.1.rows.get(k)
    }

    /// Scrolls by `dy` points.
    pub fn scroll(&mut self, frame: &Frame, dy: f64) {
        self.moving = None;
        self.moves(frame, -dy);
    }

    /// Goes on by so many points, up for less than none; following again at
    /// the end.
    pub(super) fn moves(&mut self, frame: &Frame, by: f64) {
        let (_, end) = self.settle(frame);
        // Somebody who moves on by themself is taken nowhere any more.
        self.reading.bring = None;
        self.sped(by);
        self.chosen_moved();
        self.top = crate::between(self.top + by, -self.room_over(frame), end);
        self.follow = end - self.top <= 1.;
        if self.follow {
            self.reading.at_end(&self.conv);
        }
        self.place.moved();
        self.read.moves();
    }

    pub fn follow_end(&mut self) {
        (self.follow, self.moving) = (true, None);
        self.place.rising.lets_go();
        self.read.moves();
        self.reading.at_end(&self.conv);
    }

    /// The person sent something: they see what comes of it, at the end or
    /// under their message at the top, unless they are to stay where they
    /// read. One at the end stays there.
    pub(super) fn has_sent(&mut self) {
        match self.after_sending {
            AfterSending::End => self.follow_end(),
            AfterSending::Stay => {}
            AfterSending::Top => self.sends_to_the_top(),
        }
    }

    /// They gave the agent the answer it waits for, which is no message: it
    /// goes on with what it does, under the one that stands at the top.
    pub(super) fn has_answered(&mut self) {
        if self.after_sending != AfterSending::Stay && !self.stands_risen() {
            self.follow_end();
        }
    }

    /// Shows content point `y` at the top of the feed, a little below it.
    pub(super) fn show_at(&mut self, y: f64) {
        (self.follow, self.moving) = (false, None);
        self.place.moved();
        self.read.moves();
        self.top = (y - 12.).max(0.);
    }

    /// To the beginning of the conversation: as long as older items come, it
    /// goes on there with them.
    pub fn scroll_top(&mut self, frame: &Frame) {
        (self.follow, self.moving) = (false, None);
        self.top = -self.room_over(frame);
        self.reading.bring = None;
        self.place.moved();
        self.read.moves();
        // Asked for again, where they could not be loaded.
        self.earlier.anew();
        self.place.go_to_top(self.conv.more);
    }

    /// Where the match shown is in nothing that is held: whether that is on
    /// a page to come, and its turn.
    pub(super) fn find_page(&self) -> Option<(bool, Option<String>)> {
        let (at, turn) = self.find.as_ref()?.awaited(&self.conv)?;
        Some((self.has_older() && self.conv.first().is_none_or(|first| at < first.at), turn.map(str::to_owned)))
    }

    /// Whether the match shown still comes: its page does by itself, and what
    /// is missing of its turn is asked for here.
    pub(super) fn find_comes(&mut self) -> bool {
        match self.find_page() {
            Some((true, _)) => true,
            Some((false, Some(turn))) if self.misses(&turn) => true,
            _ => false,
        }
    }

    /// Which match of its find is shown of how many, and whether there is
    /// none: that is not said while older items, or the steps of a turn that
    /// was told folded, may have one, nor which it is while there may be more
    /// before it.
    pub fn found(&self) -> super::Found {
        let Some(find) = &self.find else { return (None, false) };
        let (count, missing) = find.count();
        let comes = self.has_older() || self.turns_come();
        (count.filter(|_| !(find.looks() && comes)), missing && !find.looks() && !(find.reads_all() && comes))
    }

    /// How far down the feed what is brought into view comes: a third, and
    /// clear of the find's card.
    pub(super) fn brought(&self, frame: &Frame) -> f64 {
        (frame.height() * 0.35).max(self.under_card(frame))
    }

    /// Opens what folds item `id` and brings it into view, a third down
    /// the feed: a long message whole.
    pub(super) fn bring(&mut self, frame: &Frame, id: &str) {
        let width = frame.width();
        if self.conv.get(id).is_some() && self.opened.whole.insert(id.to_owned()) {
            self.opened.rev += 1;
        }
        self.open_to(width, id);
        let Some(y) = self.row_for(width, id).map(|(_, y)| y) else { return };
        self.follow = false;
        self.place.rising.lets_go();
        self.read.moves();
        self.top = y - self.brought(frame);
    }

    /// The row that stands for item `id`, and where it begins.
    pub(super) fn row_for(&mut self, width: f64, id: &str) -> Option<(usize, f64)> {
        self.rows(width);
        let rows = &self.built.as_ref()?.1.rows;
        feed::row_of(rows, &self.conv, id).map(|at| (at, rows[at].y))
    }

    /// Opens what folds item `id`: its turn, the line that stands for it and
    /// other steps, the step of the sub-agent it is of, or its own words where
    /// it is a thought.
    pub(super) fn open_to(&mut self, width: f64, id: &str) {
        let id = id.to_owned();
        let Some(item) = self.conv.get(&id) else { return };
        // What a sub-agent did lies in its step, and that in a turn.
        let step = item.inside.clone();
        let outer = step.as_ref().and_then(|step| self.conv.get(step)).unwrap_or(item);
        let (turn, thought, outer) = (outer.turn.clone(), item.kind == "thought", outer.id.clone());
        if let Some(step) = step
            && self.opened.steps.insert(step)
        {
            self.opened.rev += 1;
        }
        if thought && self.opened.thoughts.insert(id.clone()) {
            self.opened.rev += 1;
        }
        // One of a kind that is hidden shows with the others of its turn, and
        // words that only the last ones stand for show themselves.
        if let Some(turn) = turn.as_deref().filter(|_| self.conv.get(&outer).is_some_and(|outer| self.opened.hides_kind(outer).is_some())) {
            self.reveal(turn, true);
        }
        if self.opened.shows == crate::settings::Steps::Answers && self.opened.read.insert(outer.clone()) {
            self.opened.rev += 1;
        }
        let Some(turn) = turn.filter(|_| self.row_for(width, &id).is_none()) else { return };
        self.open_turn(&turn);
        // The line that stands for it opens, and no other.
        let lines = match self.row_for(width, &id) {
            None => self.built.as_ref().map_or(Vec::new(), |(_, built)| feed::lines_near(&built.rows, &self.conv, &outer)),
            Some(_) => return,
        };
        for line in lines.into_iter().map(Act::Run) {
            self.opened.toggle(&line);
            if self.row_for(width, &id).is_some() {
                return;
            }
            self.opened.toggle(&line);
        }
    }

    /// Opens a turn, at one of its steps with what that printed, else at its
    /// beginning, and has it brought into view.
    pub(super) fn open_at(&mut self, turn: &str, step: Option<&str>) {
        self.open_turn(turn);
        if step.is_some_and(|step| self.goes_after(turn, step)) {
            self.opened.rev += 1;
            return;
        }
        let step = step.filter(|step| self.conv.get(step).is_some());
        self.opened.steps.extend(step.map(str::to_owned));
        self.opened.rev += 1;
        step.into_iter().for_each(|step| self.wants_whole(step));
        self.reading.bring = Some(step.unwrap_or(turn).to_owned());
    }

    /// What is at a point, in pixels.
    pub fn hit(&mut self, frame: &Frame, x: f64, y: f64) -> Option<Hit> {
        if !rect_has(frame.area, x, y) && !frame.kept.is_some_and(|kept| kept.contains(x, y)) {
            return None;
        }
        let (height, end) = self.settle(frame);
        if let Some(spot) = self.read_at(frame, x, y) {
            return Some(Hit::Read(spot));
        }
        if self.jump_shown(end) && rect_has(self.jump(frame), x, y) {
            return Some(Hit::Jump);
        }
        if let Some(hit) = self.chosen_at(frame, height, x, y) {
            return hit;
        }
        if !rect_has(frame.feed, x, y) {
            return None;
        }
        let origin = self.origin(frame, height);
        if let Some(spot) = self.note_at(frame, origin, x, y) {
            return spot.map(Hit::Plan);
        }
        if let Some(again) = self.earlier_at(frame, origin, x, y) {
            return Some(again).filter(|again| !self.off(again));
        }
        let (px, py) = (x / frame.scale - f64::from(frame.column.x) / frame.scale, y / frame.scale - origin);
        let built = &self.built.as_ref()?.1;
        let at = built.rows.partition_point(|r| r.y + r.height < py);
        // Several stand on one line under a finished turn.
        for (k, row) in built.rows.iter().enumerate().skip(at.saturating_sub(1)).take_while(|(_, row)| row.y <= py) {
            if py > row.y + row.height {
                continue;
            }
            let (rx, ry) = (px - row.x, py - row.y);
            // In a head that stays in sight, as where it was laid out.
            let edge = f64::from(frame.feed.y) / frame.scale - origin - row.y;
            let ry = laid_of(row).map_or(ry, |laid| super::code::under(laid, ry - text_top(row), edge - text_top(row)) + text_top(row));
            // The number of a line that was read opens its file there.
            if let Body::Change { laid, .. } = &row.body
                && let Some(line) = super::change::number_at(laid, rx, ry)
                && let Some(item) = self.conv.get(&row.id).filter(|item| super::given::read(item))
            {
                return Some(Hit::File(item.str("what").lines().next().unwrap_or_default().to_owned(), line));
            }
            if let Some(found) = self.films.at(row, rx, ry) {
                return Some(found);
            }
            if let Some(found) = inside(row, k, rx, ry, self.pans_of(row)) {
                return Some(found).filter(|found| !self.off(found));
            }
        }
        None
    }

    pub(super) fn pans_of(&self, row: &Row) -> &[f64] {
        self.pans.get(&(row.id.clone(), row.part)).map_or(&[], Vec::as_slice)
    }

    /// Moves the table under a point sideways by `dx` points; whether there
    /// was one that moves.
    pub fn pan(&mut self, frame: &Frame, x: f64, y: f64, dx: f64) -> bool {
        let (height, _) = self.settle(frame);
        let origin = self.origin(frame, height);
        let (px, py) = (x / frame.scale - f64::from(frame.column.x) / frame.scale, y / frame.scale - origin);
        let Some((_, built)) = &self.built else { return false };
        let k = built.rows.partition_point(|r| r.y + r.height < py);
        let Some(row) = built.rows.get(k).filter(|r| py >= r.y) else { return false };
        let Some(laid) = laid_of(row) else { return false };
        let (tx, ty) = (px - row.x - text_left(row), py - row.y - text_top(row));
        let Some((n, pan)) = laid.pans.iter().enumerate().find(|(_, p)| tx >= p.x && tx <= p.x + p.room && ty >= p.y && ty <= p.y + p.height && p.most() > 0.) else { return false };
        let offsets = self.pans.entry((row.id.clone(), row.part)).or_default();
        offsets.resize(laid.pans.len(), 0.);
        offsets[n] = crate::between(offsets[n] - dx, 0., pan.most());
        true
    }

    pub(super) fn jump_shown(&self, end: f64) -> bool {
        !self.follow && end - self.top > FAR
    }

    /// The words of item `id` into the clipboard, as they were written: what
    /// was said, or what a step ran.
    pub(super) fn copy_item(&mut self, id: &str) {
        let copied = self.conv.get(id).map(|item| Copied::of(item, feed::copied(item).into_owned()));
        if let Some(copied) = copied.filter(|copied| !copied.text.is_empty()) {
            self.wants.push(Want::Words(copied));
            self.has_copied(id.to_owned());
        }
    }

    /// What a step printed into the clipboard: all of it, once it is here.
    pub(super) fn copy_out(&mut self, id: &str) {
        let Some(item) = self.conv.get(id) else { return };
        if feed::lacks(item) || super::change::cut(item) {
            self.copies = Some((id.to_owned(), Instant::now()));
            self.ask_whole(id);
        } else {
            self.copy_here(id);
        }
    }

    /// The same as it is here now.
    fn copy_here(&mut self, id: &str) {
        let Some(item) = self.conv.get(id) else { return };
        // What an edit changed, as a patch.
        let out = match item.str("diff") {
            "" => crate::chat::printed::words(feed::said(item)),
            diff => diff.to_owned(),
        };
        self.copy(format!("{id}/out"), out);
    }

    /// Asks for all of an item, unless that is on its way.
    pub(super) fn ask_whole(&mut self, id: &str) {
        if !self.asked.iter().any(|(_, request)| request.str("do") == Some("item") && request.str("id") == Some(id)) {
            self.ask(J::obj().with("do", "item").with("id", id));
        }
    }

    /// What a step printed comes whole as that is opened, where it is read from
    /// its beginning, or where its command failed: of a long one only the end
    /// is held, and why it failed is told before that.
    fn wants_whole(&mut self, id: &str) {
        let wants = |item: &super::model::Item| feed::lacks(item) && (item.str("verb") != "run" || crate::chat::mended::bad(&item.j));
        if self.opened.steps.contains(id) && self.conv.get(id).is_some_and(wants) {
            self.ask_whole(id);
        }
    }

    /// The rest of a change comes under what stands there of it, once it is
    /// here.
    fn whole_change(&mut self, id: &str) {
        self.opened.whole.insert(id.to_owned());
        self.opened.rev += 1;
        self.hold_pressed(&Act::Whole(id.to_owned()));
        if self.conv.get(id).is_some_and(super::change::cut) {
            self.ask_whole(id);
        }
    }

    /// More of what a step printed, in place: over the lines there are, which
    /// stay where they are, or under them.
    fn more_out(&mut self, id: &str) {
        let Some(item) = self.conv.get(id) else { return };
        let (asks, run) = (feed::lacks(item), item.str("verb") == "run");
        *self.opened.out.entry(id.to_owned()).or_insert(feed::FIT) += feed::FIT_MORE;
        self.opened.rev += 1;
        if run {
            self.hold_under(id);
        } else {
            self.hold_pressed(&Act::Step(id.to_owned()));
        }
        if asks {
            self.ask_whole(id);
        }
    }

    /// What the pointer over a button says, where its sign alone would not.
    pub fn tip_of(&self, act: &Act) -> Option<String> {
        match act {
            Act::Copy(_) => Some("Copy".to_owned()),
            Act::CopyOut(id) => {
                let item = self.conv.get(id);
                let changed = item.is_some_and(|item| !item.str("diff").is_empty());
                Some(if changed { "Copy Patch" } else if item.is_some_and(|item| item.str("verb") == "agent") { "Copy" } else { "Copy Output" }.to_owned())
            }
            Act::Step(id) => self.tip_of_step(id),
            Act::Aside(id) if self.conv.get(id).and_then(feed::page_of).is_some() => Some("Show this page of Moonship’s browser".to_owned()),
            Act::Ran(_) => Some(super::ran::TITLE.to_owned()),
            Act::Becomes(turn) => self.made_in(turn),
            Act::First => {
                let branch = self.conv.hello.get("from")?.str("branch").filter(|branch| !branch.is_empty());
                Some(format!("What is said here does not go there{}. Press to show it", branch.map_or(String::new(), |branch| format!(", and its files are on {branch}"))))
            }
            Act::Pull(url, does) => self.tip_of_pull(url, *does),
            Act::File(turn, n) | Act::FileThere(turn, n) => Some(super::of_turn::files_of(&self.conv, turn)?.named.get(*n)?.told()),
            Act::Under(item, id) => {
                let rows = &self.built.as_ref()?.1.rows;
                rows.iter().filter(|r| r.id == *item).find_map(|r| match &r.body {
                    Body::Foot { actions } | Body::Bubble { actions, .. } => actions.iter().find(|a| a.id == *id).map(|a| a.tip.clone()),
                    _ => None,
                })
            }
            _ => None,
        }
    }

    /// When a step was, and all of its line where that may be cut (0.53).
    pub fn tip_of_step(&self, id: &str) -> Option<String> {
        let item = self.conv.get(id).filter(|item| item.kind == "step")?;
        let when = item.j.num("when").and_then(|at| super::under::when(at, crate::chat::js::now_ms(), crate::sys::utc_offset((at / 1000.) as u64)));
        // A command stands whole where it is opened.
        let what = Some(feed::copied(item)).filter(|what| item.str("verb") != "run" && what.chars().count() > LONG_LINE);
        let what = what.map(|what| what.lines().next().unwrap_or_default().chars().take(LONGEST_LINE).collect::<String>());
        let said: Vec<String> = when.into_iter().chain(what).collect();
        (!said.is_empty()).then(|| said.join(" · "))
    }

    /// The folder that was made in a turn, by its whole path.
    fn made_in(&self, turn: &str) -> Option<String> {
        Some(self.conv.get(turn)?.made()?.folder)
    }

    /// Puts words into the clipboard; the button of `what` says so.
    pub(super) fn copy(&mut self, what: String, text: String) {
        self.wants.push(Want::Clipboard(text));
        self.has_copied(what);
    }

    /// The button of `what` says for a moment that it copied.
    pub(super) fn has_copied(&mut self, what: String) {
        self.copied = Some((what, Instant::now()));
        self.waker.wake_after(COPIED + std::time::Duration::from_millis(5));
    }

    /// The item at a point whose words can be copied: what was said, what a
    /// turn came to, a step with a command or a file.
    pub fn over_at(&mut self, frame: &Frame, x: f64, y: f64) -> Option<String> {
        if !rect_has(frame.feed, x, y) {
            return None;
        }
        let (height, _) = self.settle(frame);
        let at = y / frame.scale - self.origin(frame, height);
        let rows = &self.built.as_ref()?.1.rows;
        let first = rows.partition_point(|r| r.y + r.height < at);
        let row = rows.get(first).filter(|r| r.y <= at)?;
        match &row.body {
            Body::Step { what, talks, .. } if !what.is_empty() || *talks => Some(row.id.clone()),
            Body::Bubble { .. } | Body::Text { .. } | Body::Foot { .. } | Body::Box { out: Some(_), .. } | Body::Change { .. } => Some(row.id.clone()),
            // The foot beside what it changed and what ran in it.
            Body::Summary { .. } | Body::Named { .. } | Body::Becomes { .. } | Body::Ran { .. } => {
                let foot = rows[first..].iter().find(|r| !matches!(r.body, Body::Summary { .. } | Body::Named { .. } | Body::Becomes { .. } | Body::Ran { .. }))?;
                matches!(foot.body, Body::Foot { .. }).then(|| foot.id.clone())
            }
            _ => None,
        }
    }

    /// The lines of a plan that a point is over, where they take notes.
    pub fn plan_lines_at(&mut self, frame: &Frame, x: f64, y: f64) -> Option<(String, usize, usize)> {
        if !rect_has(frame.feed, x, y) {
            return None;
        }
        let (height, _) = self.settle(frame);
        self.lines_over(frame, self.origin(frame, height), x, y)
    }

    /// The message whose menu a right click at a point opens: one of the
    /// person's, the words of an answer, or a note (0.29).
    pub fn message_at(&mut self, frame: &Frame, x: f64, y: f64) -> Option<String> {
        if !rect_has(frame.feed, x, y) {
            return None;
        }
        let (height, _) = self.settle(frame);
        let at = y / frame.scale - self.origin(frame, height);
        let rows = &self.built.as_ref()?.1.rows;
        let row = rows.get(rows.partition_point(|r| r.y + r.height < at)).filter(|r| r.y <= at)?;
        (matches!(row.body, Body::Bubble { .. } | Body::Text { .. } | Body::Foot { .. } | Body::Note { .. }) && !row.reports()).then(|| row.id.clone())
    }

    /// The step a right click at a point is on, or the line under a turn,
    /// where rows of its kind can be hidden from the chats (0.54).
    pub fn hides_at(&mut self, frame: &Frame, x: f64, y: f64) -> Option<String> {
        self.kind_there = None;
        if !rect_has(frame.feed, x, y) {
            return None;
        }
        let (height, _) = self.settle(frame);
        let (at, across) = (y / frame.scale - self.origin(frame, height), (x - f64::from(frame.column.x)) / frame.scale);
        let rows = &self.built.as_ref()?.1.rows;
        let mut there = rows[rows.partition_point(|r| r.y + r.height < at)..].iter().take_while(|r| r.y <= at);
        let (row, kind) = there.find_map(|row| {
            let within = (row.x..=row.x + row.width).contains(&across);
            Some((row, feed::kind_at(row, self.conv.get(&row.id)?).filter(|_| within)?))
        })?;
        self.kind_there = Some((row.id.clone(), kind));
        Some(row.id.clone())
    }

    /// What is copied of the row that was right-clicked last, and its kind.
    pub fn kind_of(&self, id: &str) -> Option<(crate::settings::hides::RowKind, Option<String>)> {
        let (_, kind) = self.kind_there.as_ref().filter(|(there, _)| there == id)?;
        let what = self.conv.get(id).filter(|item| item.kind == "step").map(|item| feed::copied(item).into_owned()).filter(|what| !what.trim().is_empty());
        Some((*kind, what))
    }

    /// Does what a press on `hit` does.
    pub fn press(&mut self, hit: &Hit) {
        // One that waits for an answer brings its card, where another stands
        // over the field.
        if let Hit::Act(Act::Step(id)) = hit
            && let Some(ask) = self.card_of(id)
        {
            return self.bring_forward(ask);
        }
        match hit {
            Hit::Act(Act::Whole(id)) if self.conv.get(id).is_some_and(|item| !item.str("diff").is_empty()) => self.whole_change(&id.clone()),
            Hit::Act(act) => {
                if self.toggle(act) {
                    // Each line of it stands as the others do from now on.
                    if let Act::All(turn) = act {
                        let conv = &self.conv;
                        self.opened.runs.retain(|run| conv.get(run).is_none_or(|item| item.turn.as_ref() != Some(turn)));
                    }
                    if let Act::Turn(turn) | Act::Part(turn, _) = act {
                        for turn in feed::together(&self.conv, turn) {
                            self.missing.wanted_again(&turn);
                        }
                    }
                    if let Act::Step(id) = act {
                        self.wants_inside(id);
                        self.wants_whole(id);
                    }
                    // What is thought now goes on at the end, and that stays
                    // in sight; all else stays under the pointer.
                    let goes_on = matches!(act, Act::Thought(id) if self.conv.get(id).is_some_and(|item| item.open()));
                    if !(goes_on && self.follow) {
                        self.hold_pressed(act);
                    }
                    return;
                }
                match act {
                    Act::Hidden(turn) => {
                        self.reveal(turn, !self.opened.revealed.contains(turn));
                        self.hold_pressed(act);
                    }
                    Act::Note(id, action) if self.helps_press(id, action) => {}
                    Act::File(turn, n) => self.press_changed(turn, *n),
                    Act::FileThere(turn, n) => super::takeback::changed(self, turn, *n),
                    Act::Changes(turn) if super::takeback::changes(self, turn) => {}
                    // The rest of what a turn changed in a file.
                    Act::More(id) if let Some((turn, file)) = feed::changed::turn_of(id).and_then(|turn| Some((turn, self.opened.file.get(turn)?.file.clone()))) => super::takeback::changed_in(self, turn, file),
                    Act::Changes(_) | Act::More(_) => self.wants.push(Want::Changes),
                    Act::Note(_, action) if action == TERMINAL => self.wants.push(Want::Terminal(self.terminal)),
                    Act::Note(id, action) if action == super::below::TASK => {
                        let task = self.conv.get(id).and_then(|item| item.j.get("task")?.str("id").map(str::to_owned));
                        self.wants.extend(task.map(Want::Task));
                    }
                    Act::Note(id, action) if self.press_news(id, action) => {}
                    Act::Note(id, action) if id == feed::NO_FOLDER && action == feed::CHOOSE_FOLDER => self.wants.push(Want::Folder(self.terminal, false)),
                    // What was not copied is brought once more, from here.
                    Act::Note(id, action) if action == COPY_AGAIN => {
                        self.bring_again(id);
                        self.ask(J::obj().with("do", "act").with("id", id.as_str()).with("action", action.as_str()));
                    }
                    Act::Note(id, action) => {
                        self.ask(J::obj().with("do", "act").with("id", id.as_str()).with("action", action.as_str()));
                        // It starts, with the first message.
                        if action == START_AGAIN {
                            self.has_sent();
                        }
                    }
                    Act::Copy(id) => self.copy_item(id),
                    Act::CopyOut(id) => self.copy_out(id),
                    Act::Out(id) => self.more_out(id),
                    Act::CopyLog(id) => {
                        let path = self.conv.get(id).map_or("", |item| item.str("log")).to_owned();
                        self.copy(format!("{id}/log"), path);
                    }
                    Act::Halt(id) => self.halt(id),
                    Act::Aside(id) => match self.conv.get(id).and_then(feed::page_of) {
                        Some(page) => self.wants.push(Want::ShowPage(page)),
                        None => self.open_side(id),
                    },
                    Act::Under(item, action) => super::under::press(self, item, action),
                    // What may have arrived goes once more, as a message of
                    // its own: the person chose to.
                    Act::SendAgain(id) => {
                        let id = id.clone();
                        self.send_again(&id);
                    }
                    Act::DontSend(id) => {
                        let id = id.clone();
                        self.dont_send(&id);
                    }
                    Act::Dismiss(id) => {
                        let id = id.clone();
                        self.dismiss(&id);
                    }
                    Act::Into(turn, step) => self.open_at(turn, step.as_deref()),
                    Act::Again(turn) => self.load_again(turn.clone().as_deref()),
                    Act::Stop => self.stop(),
                    Act::First => self.go_to_first(),
                    Act::Undo => self.wants.push(Want::Undo(self.terminal)),
                    Act::Becomes(turn) => self.wants.extend(self.made_in(turn).map(|folder| Want::Turn(self.terminal, folder))),
                    Act::Play(path) => {
                        let path = path.clone();
                        self.play(&path);
                    }
                    Act::Pull(url, does) => {
                        let (url, does) = (url.clone(), *does);
                        self.pull_press(&url, does);
                    }
                    _ => {}
                }
            }
            Hit::Link(url) if super::paths::several(url).is_some() => self.ask_which(url),
            Hit::Link(url) if super::pulls::numbers::of(url).is_some() => self.press_number(url),
            Hit::Link(url) => self.wants.push(Want::Open(self.terminal, url.clone())),
            Hit::File(path, line) => {
                let (path, line) = (path.clone(), *line);
                self.press_file(&path, line);
            }
            Hit::InFiles(path, line) => {
                let (path, line) = (path.clone(), *line);
                self.press_file_there(&path, line);
            }
            Hit::Copy(text) => self.copy(text.clone(), text.clone()),
            Hit::Picture(id, n) => self.look(id, *n),
            Hit::Film(id, n, part) => self.film_pressed(id, *n, *part),
            Hit::Load(address) => self.load_picture(address),
            Hit::Drawing(id, press) => self.drawing_pressed(id, press),
            Hit::Part(id, press) => self.part_pressed(id, press),
            Hit::Page(id, page) => self.open_drawn(id, page),
            Hit::Web(id, page) => self.page_again(id, page),
            Hit::Jump => self.follow_end(),
            Hit::Read(spot) => self.read_press(spot),
            Hit::Plan(spot) => self.note_press(spot),
            Hit::Chosen(does) => self.chosen_does(*does),
            Hit::Text(_) | Hit::Grip(_) => {}
        }
    }

    /// A press: in text it begins a selection, of the word there with the
    /// second click and of the line with the third.
    pub fn mouse_down(&mut self, hit: Option<Hit>, shift: bool, clicks: usize) {
        self.drag_from = None;
        match hit {
            Some(Hit::Text(point)) => {
                self.read_pressed();
                let (grain, taken) = match (&self.selection, shift) {
                    (Some((a, _)), true) => (Grain::Place, (a.clone(), point)),
                    _ => {
                        let grain = match clicks {
                            0 | 1 => Grain::Place,
                            2 => Grain::Word,
                            _ => Grain::Line,
                        };
                        (grain, self.taken(&point, grain))
                    }
                };
                self.selection = Some(taken.clone());
                self.selecting = Some((grain, taken));
                self.pressed = None;
                self.nothing_in_the_fields();
            }
            Some(Hit::Plan(super::plan_notes::Spot::Line(plan, from, to))) => {
                self.pressed = None;
                self.begin_lines(&plan, from, to);
            }
            // The page has it from here on, until the button is up.
            Some(Hit::Web(id, page)) if let Some(spot) = self.page_pressed(&id, &page) => {
                self.pressed = None;
                self.wants.push(Want::PressPage(spot));
            }
            // The first press of a double click opened its row.
            Some(Hit::Act(Act::Step(id))) if clicks == 2 && self.opens_side(&id) => {
                self.pressed = None;
                self.open_side(&id);
            }
            other => {
                // The second press of a double click on a pull request's line
                // is for what stood there at the first, however slow it is.
                self.pressed = other.filter(|hit| clicks < 2 || super::pulls::of(hit).is_none());
                if self.selection.as_ref().is_some_and(|(a, b)| a == b) {
                    self.selection = None;
                }
            }
        }
    }

    /// Words chosen in the conversation are all that is chosen: Copy takes
    /// those of a field first.
    fn nothing_in_the_fields(&mut self) {
        if let Some(line) = self.line_written() {
            line.set_cursor(line.cursor, false);
        }
        let field = &mut self.field().field;
        field.set_cursor(field.cursor, false);
    }

    /// Whether a selection in the text, or of lines of a plan, goes on with
    /// the pointer.
    pub fn selecting(&self) -> bool {
        self.selecting.is_some() || self.choosing_lines()
    }

    /// What the pointer went on choosing, in the text or in the message's
    /// field, stays as it is now.
    pub fn end_selecting(&mut self) {
        (self.selecting, self.moving) = (None, None);
        self.choose_no_lines();
        self.field().field.dragging = false;
    }

    /// The words or the lines go on by words or lines, and what the press
    /// took stays in.
    pub fn mouse_drag(&mut self, frame: &Frame, x: f64, y: f64) -> bool {
        if self.pulls_grip(frame.scale, y) || self.pulls_track(x) || self.drags_out(frame.scale, x, y) {
            return true;
        }
        let chooses = self.choose_on(frame, x, y);
        if chooses {
            self.pulls(frame, x, y);
        }
        chooses
    }

    /// The same, as the conversation goes on under a pointer that is held.
    pub(super) fn choose_on(&mut self, frame: &Frame, x: f64, y: f64) -> bool {
        let (height, _) = self.settle(frame);
        // In a low pane its head and its field may leave it nothing, and there
        // is nothing to choose then.
        if frame.feed.height <= 0 {
            return false;
        }
        let y = crate::between(y, f64::from(frame.feed.y), f64::from(frame.feed.y + frame.feed.height - 1));
        if self.choose_to(self.origin(frame, height), frame.scale, y) {
            return true;
        }
        let Some((grain, (from, to))) = self.selecting.clone() else { return false };
        if let Some(point) = self.text_at(frame, x, y, from.row) {
            self.selection = Some(if grain == Grain::Place {
                (from, point)
            } else {
                let (first, last) = self.taken(&point, grain);
                (from.min(first), to.max(last))
            });
        }
        true
    }

    /// What a press at `point` takes at once.
    pub(super) fn taken(&self, point: &Point, grain: Grain) -> (Point, Point) {
        let laid = self.built.as_ref().and_then(|(_, built)| built.rows.get(point.row)).and_then(words_in);
        laid.map_or_else(|| (point.clone(), point.clone()), |laid| taken_in(laid, point, grain))
    }

    pub fn mouse_up(&mut self, hit: Option<Hit>) {
        self.moving = None;
        self.drag_from = None;
        self.note_left();
        if self.leaves_grip() || self.leaves_track() || self.chose_lines() {
            return;
        }
        if self.selecting.take().is_some() {
            if let Some((at, _)) = self.selection.take_if(|(a, b)| a == b) {
                self.read_on_from(&at);
            } else if self.selection.is_some() {
                self.chosen_rests();
            }
            return;
        }
        if let Some(pressed) = self.pressed.take()
            && Some(&pressed) == hit.as_ref()
        {
            self.press(&pressed);
        }
    }

    /// The nearest place in text to a point, for a selection from the row
    /// `began` that is dragged past what is drawn. Over a row with no text,
    /// as one of buttons, it is the end or the beginning of the last text
    /// that was crossed on the way there.
    fn text_at(&mut self, frame: &Frame, x: f64, y: f64, began: usize) -> Option<Point> {
        let (height, _) = self.settle(frame);
        let origin = self.origin(frame, height);
        let (px, py) = (x / frame.scale - f64::from(frame.column.x) / frame.scale, y / frame.scale - origin);
        let rows = &self.built.as_ref()?.1.rows;
        let k = rows.partition_point(|r| r.y + r.height < py).min(rows.len().checked_sub(1)?);
        let has_text = |k: &usize| rows.get(*k).and_then(words_in).is_some();
        let (k, past) = if has_text(&k) {
            (k, None)
        } else if k > began {
            ((began..k).rev().find(has_text)?, Some(f64::INFINITY))
        } else {
            ((k..=began).find(has_text)?, Some(f64::NEG_INFINITY))
        };
        let row = rows.get(k)?;
        let (rx, ry) = past.map_or((px - row.x - text_left(row), py - row.y - text_top(row)), |past| (past, past));
        Some(place(words_in(row)?, k, rx, ry, self.pans_of(row)))
    }

    /// The selection, copied as it was written: the source of what it
    /// covers in each item, whole items whole.
    pub fn copied(&mut self) -> Option<Copied> {
        let (a, b) = self.selection.clone()?;
        let (a, b) = if a <= b { (a, b) } else { (b, a) };
        for k in a.row..=b.row {
            self.materialize(k);
        }
        let built = &self.built.as_ref()?.1;
        let mut out: Vec<String> = vec![];
        let mut read: Vec<Block> = vec![];
        for (k, row) in built.rows.iter().enumerate().take(b.row + 1).skip(a.row).filter(|(_, row)| !matches!(row.body, Body::Foot { .. })) {
            let from = if k == a.row { Some((a.line, a.char)) } else { None };
            let to = if k == b.row { Some((b.line, b.char)) } else { None };
            let item = self.conv.get(&row.id);
            let written = |i: &&super::model::Item| matches!(row.body, Body::Text { .. } | Body::Bubble { .. }) || matches!(row.body, Body::Thought { .. }) && i.kind == "thought";
            let source = item.filter(written).map(feed::written);
            let mut has_look = false;
            if let Some(words) = feed::chosen_of(row, from, to) {
                read.extend(rich::plainly(&words, true));
                out.push(words);
                continue;
            }
            match (laid_of(row), source) {
                (Some(laid), _) if matches!(row.body, Body::Change { .. }) => {
                    let diff = item.map_or("", |item| item.str("diff"));
                    let last = laid.lines.len().saturating_sub(1);
                    // All of it goes with its signs, a part of it as the
                    // file has it.
                    out.push(if from.or(to).is_none() { super::change::signed(diff) } else { super::change::chosen(laid, from.unwrap_or((0, 0)), to.unwrap_or((last, usize::MAX)), diff) });
                }
                (Some(laid), Some(source)) => {
                    let start = from.map_or(0, |from| src_from(laid, from, to, source));
                    let end = to.map_or(source.len(), |(l, c)| src_at(laid, l, c, source));
                    let chosen = start..end.max(start);
                    read.extend(rich::within(item.map(rich::read).unwrap_or_default(), &chosen));
                    has_look = true;
                    out.push(if item.is_some_and(|item| item.kind == "text") { crate::chat::visuals::line::chosen(source, chosen).into_owned() } else { source[chosen].to_owned() });
                }
                (Some(laid), None) => {
                    let lines: Vec<String> = laid
                        .lines
                        .iter()
                        .enumerate()
                        .filter_map(|(n, line)| {
                            let text = feed::line_text(line);
                            let chars = text.chars().count();
                            let s = from.filter(|(l, _)| *l == n).map_or(0, |(_, c)| c);
                            let e = to.filter(|(l, _)| *l == n).map_or(chars, |(_, c)| c);
                            let inside = from.is_none_or(|(l, _)| n >= l) && to.is_none_or(|(l, _)| n <= l);
                            inside.then(|| text.chars().skip(s).take(e.saturating_sub(s)).collect())
                        })
                        .collect();
                    out.push(lines.join("\n"));
                }
                _ => out.push(feed::words(row)),
            }
            // What is between two answers goes with them as it reads.
            if !has_look && let Some(words) = out.last() {
                read.extend(rich::plainly(words, matches!(row.body, Body::Change { .. })));
            }
        }
        let text = out.join("\n\n");
        (!text.is_empty()).then(|| Copied { html: rich::html(&read), text })
    }

    /// The first line of the selection as it reads, for a find to look for:
    /// what is copied has its marks, which no find sees. A line the column
    /// broke is one.
    pub fn chosen_line(&mut self) -> Option<String> {
        let (a, b) = self.selection.clone()?;
        let (a, b) = if a <= b { (a, b) } else { (b, a) };
        let mut chosen = String::new();
        'rows: for k in a.row..=b.row {
            self.materialize(k);
            let lines = self.built.as_ref()?.1.rows.get(k).and_then(words_in).map_or(&[][..], |laid| &laid.lines);
            for (n, line) in lines.iter().enumerate().filter(|(n, _)| (a.row, a.line) <= (k, *n) && (k, *n) <= (b.row, b.line)) {
                match line.goes_on {
                    Some(blanks) => chosen.extend(std::iter::repeat_n(' ', blanks)),
                    None if chosen.trim().is_empty() => {}
                    None => break 'rows,
                }
                let from = if (k, n) == (a.row, a.line) { a.char } else { 0 };
                let to = if (k, n) == (b.row, b.line) { b.char } else { usize::MAX };
                chosen.extend(feed::line_text(line).chars().skip(from).take(to.saturating_sub(from)));
            }
        }
        // Of one that is drawn, the first line as it was written.
        let chosen = chosen.trim().split('\n').next()?.trim_end();
        (!chosen.is_empty()).then(|| chosen.to_owned())
    }

    pub fn select_all(&mut self) {
        let Some((_, built)) = &self.built else { return };
        let last = built.rows.len().saturating_sub(1);
        let end = built.rows.last().and_then(words_in).map_or(Point { row: last, line: 0, char: usize::MAX }, |laid| {
            let line = laid.lines.len().saturating_sub(1);
            Point { row: last, line, char: laid.lines.last().map_or(0, |l| feed::line_text(l).chars().count()) }
        });
        self.selection = Some((Point { row: 0, line: 0, char: 0 }, end));
        self.nothing_in_the_fields();
    }

    /// Draws the chat over its pane.
    pub fn paint(&mut self, frame: &Frame, p: &mut Paint<'_, '_>, t: &Theme, spin: u8) {
        self.spin = spin;
        // What stands over the field, where that is drawn at all.
        self.notices_said.clear();
        self.foot = None;
        self.turns = false;
        self.pictures.begin();
        // One to copy or to open is fetched wherever the chat stands.
        if self.look_asked.is_some() {
            self.look_came();
        }
        self.plans.begin();
        self.cache.pace.seen.set(false);
        p.fill(frame.room, 0., tint(t.background, 0xff));
        if self.glance_stands() {
            let (frame, _size) = &frame.usual();
            self.paint_glance(frame, &mut Paint { marks: p.marks, scale: frame.scale }, t);
            self.fetch();
            return;
        }
        if self.marking.is_some() || self.looks() {
            let (frame, _size) = &frame.usual();
            let p = &mut Paint { marks: p.marks, scale: frame.scale };
            if self.marking.is_some() {
                self.caret = self.paint_marking(frame, p, t);
                return;
            }
            self.paint_look(frame, p, t);
            self.caret = None;
            self.fetch();
            return;
        }
        self.earlier_stands();
        self.turns_stand();
        let (mut height, mut end) = self.settle(frame);
        // Pages that came or grew bring others near, which may be here too.
        for _ in 0..3 {
            if !self.pages_stand(frame) {
                break;
            }
            (height, end) = self.settle(frame);
        }
        self.draw_near(frame, t);
        let origin = self.origin(frame, height);
        self.pages_wanted(frame, origin);
        let scale = frame.scale;
        let px = |v: f64| (v * scale).round() as i32;
        let column_x = frame.column.x;
        let hover = self.hover.clone();
        let selection = self.selection.clone().map(|(a, b)| if a <= b { (a, b) } else { (b, a) });
        if let Some(find) = &mut self.find {
            find.refresh(&self.conv);
        }
        let mut drawn = 0;
        let noted = self.plans_noted();
        let read = self.read_now().cloned();
        let mut turns = false;
        let Some((_, built)) = &self.built else { return };
        let copied = self.copied.as_ref().map(|(what, _)| what.as_str());
        let walked = self.walked().map(str::to_owned);
        // The last answer can be copied at a glance, those before it once the
        // pointer is over them, or the keyboard at them.
        let newest = at_the_end(&built.rows, self.conv.running().is_some());
        p.marks.push(Mark::Clip(Some(frame.feed)));
        let top = (f64::from(frame.feed.y) / scale - origin).max(0.);
        let first = built.rows.partition_point(|r| r.y + r.height < top);
        for (k, row) in built.rows.iter().enumerate().skip(first) {
            let y = px(origin + row.y);
            if y > frame.feed.y + frame.feed.height {
                break;
            }
            let x = column_x + px(row.x);
            let lit = match (&hover, &row.act) {
                (Some(Hit::Act(h)), Some(a)) => h == a,
                _ => false,
            };
            let found = self.lits(row);
            let (pictures, waker) = (&mut self.pictures, &self.waker);
            let mut want = |chip: &feed::Chip, w: i32, h: i32| {
                let source = match &chip.of {
                    Some((id, n)) => Source::Item(id.clone(), *n),
                    None => Source::File(chip.path.clone()),
                };
                let (w, h) = (w.max(0) as usize, h.max(0) as usize);
                pictures.want(waker, &source, w, h, feed::THUMB_RADIUS * scale).ok_or_else(|| pictures.never(&source, w, h))
            };
            let near = Near {
                lit,
                act: if let Some(Hit::Act(act)) = &hover { Some(act) } else { None },
                code: match &hover {
                    Some(Hit::Copy(text)) => Some(text),
                    Some(Hit::Read(super::reading::Spot::Table(table))) => Some(&table.markdown),
                    Some(Hit::Drawing(_, press)) => Some(&press.mark),
                    Some(Hit::Part(id, press)) if *id == row.id => Some(&press.mark),
                    Some(Hit::Page(_, page)) => Some(&page.file),
                    Some(Hit::Grip(id)) if *id == row.id => Some(id),
                    _ => None,
                },
                stopped: if let Some(Hit::Web(id, page)) = &hover { (*id == row.id).then_some(page.at) } else { None },
                over: newest == Some(k) || [self.over.as_deref(), walked.as_deref(), copied].contains(&Some(row.id.as_str())),
                copied,
                lost: self.lost.is_some(),
                now: self.conv.now(),
                said: matches!(row.body, Body::Foot { .. } | Body::Bubble { .. } | Body::Note { .. }).then(|| self.conv.said(&row.id)).flatten(),
                pages: &self.pages,
            };
            // A plan with notes, or that takes some: their lines on a ground
            // under its words, and their cards in the room between them. One
            // that is folded fades over its cards too.
            let words = Rect { x, y, width: px(row.width), height: px(row.height) };
            let sheet = laid_of(row).and_then(|laid| Some((laid.plan.as_deref()?, row.height < laid.height - 0.5))).map(|(lines, folded)| {
                let takes = noted.iter().any(|(plan, _)| *plan == row.id);
                let sight = if folded { intersect(frame.feed, Rect { x: frame.feed.x, width: frame.feed.width, ..words }) } else { frame.feed };
                (super::plan_notes::Sheet { plan: &row.id, lines, words, area: frame.area.x, sight, takes }, folded)
            });
            let on = if let Some(Hit::Plan(spot)) = &hover { Some(spot) } else { None };
            if let Some((sheet, folded)) = &sheet {
                self.plans.paint_grounds(p, t, sheet);
                if *folded {
                    self.plans.paint_cards(p, t, sheet, on, self.focused);
                }
                p.marks.push(Mark::Clip(Some(frame.feed)));
            }
            turns |= super::ran::turns(&row.body) || super::pulls::turns(&row.body) || matches!(row.body, Body::Now { .. } | Body::Divider { running: true, .. });
            let pans = self.pans.get(&(row.id.clone(), row.part)).map_or(&[][..], Vec::as_slice);
            if let Some(read) = read.as_ref().filter(|read| read.lit.item == row.id) {
                super::aloud::light(p, t, row, read, (x, y), frame.feed, pans);
            }
            drawn += found.0.len();
            paint_row(row, k, p, t, x, y, frame, spin, &near, (selection.as_ref(), &found), pans, &mut want);
            for (film, [left, top, wide, high]) in super::films::in_row(row) {
                let at = Rect { x: x + px(left), y: y + px(top), width: px(wide), height: px(high) };
                if intersect(at, frame.feed).height > 0 {
                    let lit = if let Some(Hit::Film(id, n, part)) = &hover { film.is(id, *n).then_some(*part) } else { None };
                    self.films.paint(film, at, p, t, lit, &mut |path, w, h| want(&feed::Chip { path: path.to_owned(), ..feed::Chip::default() }, w, h));
                }
            }
            if let Some((sheet, false)) = &sheet {
                self.plans.paint_cards(p, t, sheet, on, self.focused);
                p.marks.push(Mark::Clip(Some(frame.feed)));
            }
            if let Body::Text { laid } | Body::Thought { laid } = &row.body {
                self.cache.pace.veil(&row.id, laid, p, t, (x, y), frame.feed);
            }
        }
        for row in built.rows[built.between(top, top + frame.height())].iter().filter(|row| self.landed.as_ref().is_some_and(|(id, _)| *id == row.id)).take(1) {
            self.ring(row, (column_x + px(row.x), px(origin + row.y)), p, t);
            // It fades with each frame.
            turns = true;
        }
        self.found_drawn = drawn;
        self.turns = turns | self.paint_earlier(frame, p, t, origin, spin);
        let rows_height = built.height;
        self.paint_slot(frame, p, t, px(origin + rows_height));
        self.paint_walk(frame, p, t, origin);
        p.marks.push(Mark::Clip(None));
        self.paint_reading(frame, p, t, spin);
        if self.jump_shown(end) {
            self.paint_jump(frame, p, t);
        }
        self.paint_chosen(frame, height, p, t);
        let caret = self.paint_writing(frame, p, t);
        let named = self.paint_over(frame, p, t, spin);
        self.paint_beside(frame, p, t);
        self.caret = named.or(self.caret_on_card()).or(self.note_caret()).or(caret).filter(|_| !self.walks());
        self.fetch();
    }

    /// Asks for the pictures in sight that are not here yet.
    fn fetch(&mut self) {
        for request in self.pictures.next().into_iter().chain(self.films.next()) {
            self.ask(request);
        }
    }

    /// The chat in words, for the control channel.
    pub fn describe(&mut self, frame: &Frame, out: &mut String) {
        let (height, end) = self.settle(frame);
        let origin = self.origin(frame, height);
        let _ = writeln!(out, "talk-column {} {} {} {} {}", self.terminal, frame.column.x, frame.column.y, frame.column.width, frame.column.height);
        let points = |v: i32| (f64::from(v) / frame.scale).round();
        let _ = writeln!(out, "talk-feed {} {} {} {} {} points {} wide {} high", self.terminal, frame.feed.x, frame.feed.y, frame.feed.width, frame.feed.height, points(frame.column.width), points(frame.feed.height));
        let (asked, made, failed) = self.pictures.counts();
        if asked > 0 {
            let _ = writeln!(out, "talk-pictures {} 0 0 0 0 asked {asked} made {made} failed {failed}", self.terminal);
        }
        if let Some(find) = &self.find {
            let (count, missing) = self.found();
            let at = find.current().map_or(String::new(), |(id, n)| format!(" at {id} {n}"));
            let count = count.map_or(if missing { "missing".to_owned() } else { "nothing".to_owned() }, |(k, n)| format!("{k} of {n}"));
            let _ = writeln!(out, "talk-find {} 0 0 0 0 {count}{at} drawn {}", self.terminal, self.found_drawn);
        }
        if let Some((k, lit)) = self.found_place(frame.width())
            && let Some(row) = self.built.as_ref().and_then(|(_, built)| built.rows.get(k))
            && let Some([x, y, wide, high]) = lit.parts.first()
        {
            let px = |v: f64| (v * frame.scale).round() as i32;
            let _ = writeln!(out, "talk-found {} {} {} {} {}", self.terminal, frame.column.x + px(row.x + x), px(origin + row.y + y), px(*wide), px(*high));
        }
        match &self.hover {
            Some(Hit::Act(Act::Copy(id))) => {
                let _ = writeln!(out, "talk-copies {id} 0 0 0 0");
            }
            Some(Hit::Act(Act::Under(id, action))) => {
                let _ = writeln!(out, "talk-copies {id} 0 0 0 0 {action}");
            }
            _ => {}
        }
        let ready = self.ready.map_or("no".to_owned(), |d| format!("{:.1}", d.as_secs_f64() * 1000.));
        let _ = writeln!(
            out,
            "talk-state {} 0 0 0 0 {} items {} follow {} more {} ready-ms {ready} lost {}",
            self.terminal,
            self.conv.phase(),
            self.conv.items.len(),
            self.follow,
            self.conv.more,
            self.lost.as_deref().unwrap_or("no")
        );
        if self.jump_shown(end) {
            let r = self.jump(frame);
            let latest = if self.reading.unseen { " Jump to Latest" } else { "" };
            let _ = writeln!(out, "talk-jump {} {} {} {} {}{latest}", self.terminal, r.x, r.y, r.width, r.height);
        }
        self.describe_chosen(frame, height, out);
        if let Some((id, _)) = &self.landed {
            let _ = writeln!(out, "talk-landed {id} 0 0 0 0");
        }
        self.describe_reading(frame, out);
        self.describe_read(frame, origin, out);
        self.describe_walk(frame, origin, out);
        self.describe_beside(frame, out);
        self.describe_glance(frame, out);
        if self.glance_stands() {
            return;
        }
        if self.marking.is_some() {
            self.describe_marking(&frame.usual().0, out);
            return;
        }
        if self.looking.is_some() {
            self.describe_look(&frame.usual().0, out);
            return;
        }
        self.describe_writing(out);
        self.describe_slot(out);
        self.describe_cards(out);
        self.describe_notes(frame, origin, out);
        self.describe_earlier(frame, origin, out);
        let Some((_, built)) = &self.built else { return };
        let scale = frame.scale;
        for row in &built.rows {
            let y = ((origin + row.y) * scale).round() as i32;
            let h = (row.height * scale).round() as i32;
            if y + h < frame.feed.y || y > frame.feed.y + frame.feed.height {
                continue;
            }
            let x = frame.column.x + (row.x * scale).round() as i32;
            let w = (row.width * scale).round() as i32;
            let kind = match &row.body {
                Body::Bubble { .. } => "said",
                Body::Below(below) => below.of,
                Body::Ways { .. } => "ways",
                Body::Text { .. } => "text",
                Body::Fold { open: true, .. } => "fold-open",
                Body::Fold { .. } => "fold",
                Body::Quoted { .. } => "quoted",
                Body::Step { .. } => "step",
                Body::Box { .. } | Body::Change { .. } => "box",
                Body::Thought { .. } => "thought",
                Body::Plan { .. } => "plan",
                Body::Note { .. } => "note",
                Body::Answered { .. } | Body::Given { .. } => "answered",
                Body::Summary { .. } => "changes",
                Body::Named { .. } => "named",
                Body::Becomes { .. } => "becomes",
                Body::Ran { open: true, .. } => "ran-open",
                Body::Ran { .. } => "ran",
                Body::WhatRan { .. } => "what-ran",
                Body::Pulls { .. } => "pulls",
                Body::Foot { .. } => "foot",
                Body::Other { .. } => "other",
                Body::Divider { .. } => "divider",
                Body::Unloaded => "unloaded",
                Body::New => "new",
                Body::From { .. } => "from",
                Body::Told(_) => "told",
                Body::Now { .. } => "now",
                Body::Files { .. } => "files",
                Body::Film(_) => "film",
            };
            let words = feed::words(row).replace('\n', "⏎");
            let words: String = words.chars().take(160).collect();
            // Which of the files of a turn it is.
            let of = if let Some(Act::File(_, n) | Act::FileThere(_, n)) = row.act.as_ref().filter(|_| kind == "named") { format!("/{n}") } else { String::new() };
            let _ = writeln!(out, "talk-{kind} {}{of} {x} {y} {w} {h} {words}", row.id);
            if super::earlier::unloaded(row) {
                super::earlier::describe_failed(&row.id, Rect { x, y, width: w, height: h }, &feed::words(row), self.lost.is_some(), scale, out);
            }
            if let Body::Told(told) = &row.body {
                told.describe(&row.id, (x, y), scale, out);
            }
            self.films.describe(row, (x, y), scale, out);
            if let Body::Change { more: Some(more), laid } = &row.body {
                let top = (laid.height * scale).round() as i32;
                let _ = writeln!(out, "talk-box-more {} {x} {} {w} {} {more}", row.id, y + top, h - top);
            }
            // The buttons under a message, by their names.
            if let Body::Below(below) = &row.body {
                let px = |v: f64| (v * scale).round() as i32;
                for (_, name, left, top, wide) in below.places(row.width) {
                    let what = name.to_lowercase().replace(' ', "-").replace('’', "");
                    let _ = writeln!(out, "talk-{} {}/{what} {} {} {} {} {name}", below.of, row.id, x + px(left), y + px(top), px(wide), px(super::below::BUTTON));
                }
            }
            if let Body::Ways { ways, says, .. } = &row.body {
                super::failure::describe(&row.id, (ways, says), (x, y), scale, out);
            }
            // A note's sign, by its tone, and its buttons.
            if let Body::Note { laid, tone, actions } = &row.body {
                let px = |v: f64| (v * scale).round() as i32;
                if tone != "plain" {
                    let _ = writeln!(out, "talk-note-sign {} {x} {} {} {} {tone}", row.id, y + px(2.), px(15.), px(20.));
                }
                let mut at = 0.;
                for (action, name) in actions {
                    let wide = note_button_width(name);
                    let off = if self.off(&Hit::Act(Act::Note(row.id.clone(), action.clone()))) { " off" } else { "" };
                    let _ = writeln!(out, "talk-note-button {}/{action} {} {} {} {} {name}{off}", row.id, x + px(at), y + px(laid.height.max(20.) + 16.), px(wide), px(32.));
                    at += wide + NOTE_GAP;
                }
            }
            // Each action on a message, where it stands.
            for (act, ax, ay, aw) in action_places(row) {
                if let Act::Under(_, action) = &act {
                    let px = |v: f64| (v * scale).round() as i32;
                    let tip = self.tip_of(&act).unwrap_or_default();
                    let _ = writeln!(out, "talk-under {}/{action} {} {} {} {} {tip}", row.id, x + px(ax), y + px(ay), px(aw), px(feed::FOOT));
                }
            }
            // Each line of What Ran.
            if let Body::WhatRan { lines } = &row.body {
                let px = |v: f64| (v * scale).round() as i32;
                for (n, line) in lines.iter().enumerate() {
                    let _ = writeln!(out, "talk-ran-line {}/{n} {x} {} {w} {} {}", row.id, y + px(line.y), px(line.height), line.told(crate::chat::js::now_ms()));
                }
            }
            if let Body::Pulls { lines, .. } = &row.body {
                super::pulls::describe(lines, (x, y, w), scale, out);
            }
            if let Some(chips) = chips_of(row) {
                let px = |v: f64| (v * scale).round() as i32;
                for chip in chips.iter().filter(|chip| chip.of.is_some()) {
                    let (id, n) = chip.of.as_ref().unwrap();
                    let name = if chip.more > 0 { format!("+{}", chip.more) } else { chip.name.clone() };
                    let _ = writeln!(out, "talk-picture {id}/{n} {} {} {} {} {name}", x + px(chip.x), y + px(chip.y), px(chip.width), px(chip.height));
                }
                // A picture an answer shows, by its path.
                for chip in chips.iter().filter(|chip| chip.of.is_none() && chip.picture && !chip.path.is_empty()) {
                    let _ = writeln!(out, "talk-picture-file {} {} {} {} {} {}", row.id, x + px(chip.x), y + px(chip.y), px(chip.width), px(chip.height), chip.path);
                }
            }
            if let Some(laid) = laid_of(row) {
                let px = |v: f64| (v * scale).round() as i32;
                for deco in &laid.decos {
                    if let text::Deco::Table { x: dx, y: dy, width, height, .. } = deco {
                        let _ = writeln!(out, "talk-table-copy {} {} {} {} {}", row.id, x + px(text_left(row) + dx), y + px(text_top(row) + dy), px(*width), px(*height));
                    }
                }
                super::drawing::describe(laid, &row.id, x + px(text_left(row)), y + px(text_top(row)), scale, out);
                super::paths::describe(laid, &row.id, x + px(text_left(row)), y + px(text_top(row)), scale, out);
                super::parts::describe(laid, &row.id, (x + px(text_left(row)), y + px(text_top(row))), frame.feed.y, scale, out);
                super::visual::describe(laid, &self.pages, &row.id, (x + px(text_left(row)), y + px(text_top(row))), scale, out);
                super::shown::describe(laid, &row.id, (x + px(text_left(row)), y + px(text_top(row))), scale, out);
            }
        }
    }
}

/// A path and the line after it: `render.rs:42`, also `render.rs:42:7`.
pub(crate) fn numbered(text: &str) -> (&str, Option<usize>) {
    let number = |text: &str| Some(text).filter(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())).and_then(|n| n.parse().ok());
    let one = |text| str::rsplit_once(text, ':').and_then(|(path, line)| Some((path, number(line)?)));
    match one(text) {
        Some((rest, column)) => one(rest).map_or((rest, Some(column)), |(path, line)| (path, Some(line))),
        None => (text, None),
    }
}

/// The file a link leads to, and the line: by its path or its address,
/// `file:///w/render.rs#L42`. None for what is no file, as a page.
pub(crate) fn linked(target: &str) -> Option<(String, usize)> {
    let (place, lines) = target.rsplit_once("#L").map_or((target, None), |(place, lines)| (place, lines.split(|c: char| !c.is_ascii_digit()).next()));
    let line = lines.and_then(|line| line.parse().ok());
    // In the home of the chat's computer (0.31).
    if place.starts_with("~/") && !place.split('/').any(|part| part == "..") {
        let (path, said) = numbered(place);
        return Some((path.to_owned(), line.or(said).unwrap_or(1).max(1)));
    }
    if !place.starts_with("file:///") && (!place.starts_with('/') || place.starts_with("//")) {
        return file_of(place).filter(|_| !place.contains("://")).map(|(path, said)| (path, line.unwrap_or(said)));
    }
    let path = crate::chat::path_of(place);
    let (path, said) = numbered(&path);
    (!path.split('/').any(|part| part == "..")).then(|| (path.to_owned(), line.or(said).unwrap_or(1).max(1)))
}

/// A path from the chat's folder, and a line in it, when `text` reads as
/// one: `src/render.rs`, `render.rs:42`, and `../server/render.rs` of a
/// repository beside its own.
fn file_of(text: &str) -> Option<(String, usize)> {
    let (path, line) = numbered(text);
    let line = line.unwrap_or(1);
    let name = path.rsplit('/').next()?;
    let (stem, extension) = name.rsplit_once('.')?;
    let fits = !path.is_empty()
        && !path.starts_with('/')
        && !path.trim_start_matches("../").contains("..")
        && !path.contains(char::is_whitespace)
        && !stem.is_empty()
        && (1..=8).contains(&extension.len())
        && extension.chars().all(|c| c.is_ascii_alphanumeric())
        && path.chars().all(|c| c.is_alphanumeric() || "/._-+@".contains(c));
    fits.then(|| (path.trim_start_matches("./").to_owned(), line.max(1)))
}

fn rect_has(r: Rect, x: f64, y: f64) -> bool {
    x >= f64::from(r.x) && x < f64::from(r.x + r.width) && y >= f64::from(r.y) && y < f64::from(r.y + r.height)
}

/// Whether the step `id` is from before the part that is held: its page comes
/// first.
pub(super) fn far(conv: &Conversation, id: &str) -> bool {
    conv.more && conv.get(id).is_none_or(|item| conv.alone(item))
}

/// The round button that leads to the end.
pub(super) fn jump(frame: &Frame) -> Rect {
    let side = frame.px(34.);
    Rect { x: frame.column.x + (frame.column.width - side) / 2, y: frame.feed.y + frame.feed.height - side - frame.px(10.), width: side, height: side }
}

/// The face of a card in a chat: the drawings' `--card`.
pub fn composer_face(t: &Theme) -> [u8; 3] {
    match (t.is_dark(), t.background == [0, 0, 0]) {
        (true, true) => [0x16, 0x16, 0x18],
        // Dark's planes are neutral since 0.29; Slate and themes made from
        // a palette keep the blue-grey.
        (true, false) if t.name == "dark" => [0x23, 0x23, 0x26],
        (true, false) => [0x2a, 0x2b, 0x31],
        (false, _) => [0xff, 0xff, 0xff],
    }
}

pub(super) fn laid_of(row: &Row) -> Option<&text::Laid> {
    match &row.body {
        Body::Bubble { laid, .. } | Body::Text { laid } | Body::Thought { laid } | Body::Note { laid, .. } | Body::Given { laid, .. } | Body::Change { laid, .. } => Some(laid),
        Body::Told(told) => Some(&told.laid),
        _ => None,
    }
}

/// The words of a row that are chosen by the letter: its text, and those in
/// the box under a step.
pub(super) fn words_in(row: &Row) -> Option<&text::Laid> {
    match &row.body {
        Body::Box { laid, .. } => Some(&**laid).filter(|laid| !laid.lines.is_empty()),
        _ => laid_of(row),
    }
}

/// Where a row's text starts in it, in points.
pub(super) fn text_left(row: &Row) -> f64 {
    match &row.body {
        Body::Box { .. } => feed::IN_BOX,
        Body::Bubble { .. } => 14.,
        Body::Note { tone, .. } if tone != "plain" => 24.,
        Body::Given { .. } => feed::GIVEN_LEFT,
        Body::Told(_) => feed::TOLD,
        _ => 0.,
    }
}

pub(super) fn text_top(row: &Row) -> f64 {
    match &row.body {
        Body::Bubble { .. } => 9.,
        Body::Note { .. } | Body::Given { .. } => 4.,
        Body::Told(_) => super::arriving::TOP,
        _ => 0.,
    }
}

/// The place in laid out text nearest a point, in points from its top left.
fn place(laid: &text::Laid, row: usize, x: f64, y: f64, pans: &[f64]) -> Point {
    let Some((line, x)) = laid.line_at(x, y, pans) else { return Point { row, line: 0, char: 0 } };
    let mut char = 0;
    for run in &laid.lines[line].runs {
        let count = run.text.chars().count();
        if x < run.x {
            break;
        }
        if x <= run.x + run.width {
            char += text::char_at(run, x - run.x);
            return Point { row, line, char };
        }
        char += count;
    }
    Point { row, line, char }
}

/// How many characters of laid out text are before the `char`th of a line,
/// with a line's end and the blanks left out where the column broke one: as
/// many whatever the column's width.
pub(super) fn chars_before(laid: &text::Laid, line: usize, char: usize) -> usize {
    let long = |line: &text::Line| line.runs.iter().map(|run| run.text.chars().count()).sum::<usize>();
    let whole: usize = laid.lines.iter().take(line).map(long).sum();
    let between: usize = laid.lines.iter().take(line + 1).skip(1).map(|line| line.goes_on.unwrap_or(1)).sum();
    whole + between + laid.lines.get(line).map_or(0, |line| char.min(long(line)))
}

/// The line and the character of it that so many characters are before,
/// counted as `chars_before` counts them.
pub(super) fn place_after(laid: &text::Laid, mut chars: usize) -> (usize, usize) {
    let mut last = (0, 0);
    for (n, line) in laid.lines.iter().enumerate() {
        let between = if n > 0 { line.goes_on.unwrap_or(1) } else { 0 };
        if chars < between {
            break;
        }
        chars -= between;
        let long: usize = line.runs.iter().map(|run| run.text.chars().count()).sum();
        if chars <= long {
            return (n, chars);
        }
        chars -= long;
        last = (n, long);
    }
    last
}

/// Where in `source` what is chosen from a place of laid out text on
/// begins: with the marks before the words there, but those alone where no
/// more than they, or a part of them, is chosen.
fn src_from(laid: &text::Laid, (line, char): (usize, usize), to: Option<(usize, usize)>, source: &str) -> usize {
    let Some(l) = laid.lines.get(line) else { return source.len() };
    let char = text::whole(l, char, false);
    if l.runs.is_empty() {
        // From a line with nothing in it on: from the next with words.
        return laid.lines.iter().skip(line).find_map(|l| l.runs.first()).map_or(source.len(), |run| written(run, 0, source));
    }
    let mut before = 0;
    for run in &l.runs {
        let count = run.text.chars().count();
        if before == char && char > 0 && to.is_some_and(|to| to.0 == line && to.1 <= char + count) {
            return written(run, 0, source);
        }
        before += count;
    }
    src_at(laid, line, char, source)
}

/// The byte of `source` where the `char`th character of a line was written,
/// or where the words before it end.
pub(super) fn src_at(laid: &text::Laid, line: usize, char: usize, source: &str) -> usize {
    let Some(l) = laid.lines.get(line) else { return source.len() };
    let mut left = text::whole(l, char, true);
    for run in &l.runs {
        let count = run.text.chars().count();
        if left <= count {
            return written(run, left, source);
        }
        left -= count;
    }
    // A line with nothing in it is where the words before it end.
    let last = laid.lines.iter().take(line + 1).rev().find_map(|l| l.runs.last());
    last.map_or(0, |run| written(run, usize::MAX, source))
}

/// The byte of `source` where the `count`th character of a run was written.
fn written(run: &text::Run, count: usize, source: &str) -> usize {
    // One that is drawn is written from there to its end.
    let from = run.drawn.as_ref().filter(|_| count > 0).map_or(run.src, |drawn| drawn.end);
    let mut at = from.min(source.len());
    while !source.is_char_boundary(at) {
        at += 1;
    }
    if run.drawn.is_some() || run.looks & super::markdown::ADDED != 0 {
        return at;
    }
    let mut shown = run.text.chars().take(count);
    while let Some(c) = shown.next() {
        match source[at..].chars().next() {
            // A tab in code is shown as four blanks, of which the first may
            // be on the line before.
            Some('\t') if c == ' ' => {
                at += 1;
                shown.nth(2);
            }
            Some(s) if s == c || c != ' ' => at += s.len_utf8(),
            Some(_) => {}
            None => break,
        }
    }
    at
}

/// How far a line's table was moved sideways.
pub(super) fn shift(line: &text::Line, pans: &[f64]) -> f64 {
    text::moved_by(line.pan, pans)
}

/// The room between a note's buttons.
pub(super) const NOTE_GAP: f64 = 8.;

pub(super) fn note_button_width(name: &str) -> f64 {
    text::wide(Style::Heading, name) + 26.
}

/// The action of the button of a note at `x` from its left, if any.
fn note_button(actions: &[(String, String)], x: f64) -> Option<&str> {
    let mut at = 0.;
    for (id, name) in actions {
        let width = note_button_width(name);
        if x >= at && x <= at + width {
            return Some(id);
        }
        at += width + NOTE_GAP;
    }
    None
}

/// How long a button says that it copied.
const COPIED: std::time::Duration = std::time::Duration::from_millis(1600);
/// How long what was asked for to be copied may take.
const COPIES: std::time::Duration = std::time::Duration::from_secs(20);

/// Where each action on a message stands, in points from its row's corner,
/// and how wide it is; `feed::FOOT` high. Under an answer from the left,
/// Copy first; beside what a person said from its bubble leftwards, Copy
/// nearest it.
pub(super) fn action_places(row: &Row) -> Vec<(Act, f64, f64, f64)> {
    let act = |a: &super::under::Action| Act::Under(row.id.clone(), a.id.clone());
    match &row.body {
        Body::Foot { actions } => {
            let mut at = 0.;
            let top = (row.height - feed::FOOT) / 2.;
            actions
                .iter()
                .map(|a| {
                    let place = (act(a), at, top, a.width());
                    at += a.width() + super::under::GAP;
                    place
                })
                .collect()
        }
        Body::Bubble { actions, .. } => {
            let mut at = -super::under::ASIDE;
            let top = (row.height.min(39.) - feed::FOOT) / 2.;
            actions
                .iter()
                .map(|a| {
                    at -= a.width();
                    let place = (act(a), at, top, a.width());
                    at -= super::under::GAP;
                    place
                })
                .collect()
        }
        _ => vec![],
    }
}

/// Where the button that copies a step's command is, in points from the
/// row's corner: after it, and none where the row has no room for it. It is
/// `feed::FOOT` wide and high.
pub(super) fn copy_place(row: &Row) -> Option<(f64, f64)> {
    match &row.body {
        // A line that stands for several has no command.
        Body::Step { .. } if matches!(row.act, Some(Act::Run(_))) => None,
        _ if copies_out(row) => Some((row.width - feed::FOOT - 5., ((row.height - feed::FOOT) / 2.).min(5.))),
        Body::Step { verb, told, what, letters, right, stop, .. } if !what.is_empty() => {
            let (at, end) = feed::step_room(row.width, verb, right, *stop);
            let end = open_place(row).unwrap_or(end);
            let (at, wide) = if *told { (feed::TOLD, text::wide(Style::Entry, verb)) } else { (at, text::wide(*letters, what)) };
            let room = end - at - feed::FOOT;
            (room >= 0.).then(|| (at + wide.min(room) + 1., 0.))
        }
        _ => None,
    }
}

/// Where the button that opens a sub-agent's conversation begins in its row,
/// before how long that took; none where the row has no room for it.
pub(super) fn open_place(row: &Row) -> Option<f64> {
    let Body::Step { verb, right, stop, talks: true, .. } = &row.body else { return None };
    let (_, end) = feed::step_room(row.width, verb, right, *stop);
    Some(end - feed::STOP).filter(|at| *at >= feed::TOLD + 120.)
}

/// Whether a row is what stands under a step, whose button copies that: what
/// was printed or changed, or what a sub-agent came back with.
fn copies_out(row: &Row) -> bool {
    matches!(row.body, Body::Box { out: Some(_), .. } | Body::Change { .. }) || row.reports()
}

/// The buttons under an answer that are in sight wherever the pointer is:
/// those of what the agent came to, once it has. While it goes on what stands
/// over that is no end.
fn at_the_end(rows: &[Row], goes_on: bool) -> Option<usize> {
    rows.iter().rposition(|r| matches!(r.body, Body::Foot { .. } | Body::Bubble { .. })).filter(|&k| !goes_on && matches!(rows[k].body, Body::Foot { .. }))
}

/// The files and pictures a row shows, where each is from its left and top.
fn chips_of(row: &Row) -> Option<Vec<feed::Chip>> {
    match &row.body {
        Body::Files { chips } => Some(chips.clone()),
        Body::WhatRan { lines } => Some(lines.iter().flat_map(|line| line.tiles.iter().map(|tile| feed::Chip { y: line.y + tile.y, ..tile.clone() })).collect()),
        _ => None,
    }
}

/// Where a press on words of a text leads: to another part of it, to what
/// they link to, or to the file that code names.
pub(super) fn run_leads(row: &Row, laid: &text::Laid, run: &text::Run) -> Option<Hit> {
    if let Some(link) = run.link.as_ref().filter(|l| l.len() > 1 && l.starts_with('#')) {
        return Some(Hit::Part(row.id.clone(), super::parts::Press::new(super::parts::Does::Go, run.src, link)));
    }
    if let Some(link) = run.link.as_ref().filter(|l| !l.is_empty()) {
        return Some(linked(link).map_or_else(|| Hit::Link(link.clone()), |(path, line)| Hit::File(path, line)));
    }
    if !run.code {
        return None;
    }
    let (path, line) = file_of(&run.text).filter(|_| !laid.told).or_else(|| {
        let whole = run.text.trim();
        (whole.starts_with('/') || whole.starts_with("~/") || whole.starts_with("file:///")).then(|| linked(whole)).flatten()
    })?;
    Some(Hit::File(path, line))
}

/// What a press at a point does with one of the files and pictures.
fn chip_at(chips: &[feed::Chip], x: f64, y: f64) -> Option<Hit> {
    let chip = chips.iter().find(|c| x >= c.x && x <= c.x + c.width && y >= c.y && y <= c.y + c.height)?;
    match (&chip.act, &chip.of) {
        (Some(act), _) => Some(Hit::Act(act.clone())),
        (None, Some((id, n))) => Some(Hit::Picture(id.clone(), *n)),
        (None, None) => (!chip.path.is_empty()).then(|| Hit::File(chip.path.clone(), 1)),
    }
}

pub(super) fn inside(row: &Row, k: usize, x: f64, y: f64, pans: &[f64]) -> Option<Hit> {
    if let Some((left, top)) = copy_place(row)
        && (left..=left + feed::FOOT).contains(&x)
        && (top..=top + feed::FOOT).contains(&y)
    {
        return Some(Hit::Act(if copies_out(row) { Act::CopyOut(row.id.clone()) } else { Act::Copy(row.id.clone()) }));
    }
    if let Some(at) = open_place(row)
        && (at..=at + feed::STOP).contains(&x)
    {
        return Some(Hit::Act(Act::Aside(row.id.clone())));
    }
    if let Body::Step { stop: true, .. } = &row.body
        && x >= row.width - feed::STOP
    {
        return Some(Hit::Act(Act::Halt(feed::halts(row))));
    }
    for (act, left, top, width) in action_places(row) {
        if (left..=left + width).contains(&x) && (top..=top + feed::FOOT).contains(&y) {
            return Some(Hit::Act(act));
        }
    }
    if let Body::Below(below) = &row.body {
        let over = |left: f64, top: f64, wide: f64| (left - 6.0..=left + wide + 6.).contains(&x) && (top - 4.0..=top + super::below::BUTTON + 4.).contains(&y);
        return below.places(row.width).into_iter().find(|(_, _, left, top, wide)| over(*left, *top, *wide)).map(|(act, ..)| Hit::Act(act.clone()));
    }
    if let Body::Ways { ways, .. } = &row.body {
        return super::failure::at(&row.id, ways, x, y);
    }
    if matches!(row.body, Body::Foot { .. }) {
        return None;
    }
    if super::earlier::unloaded(row) {
        return row.act.clone().filter(|_| super::earlier::on_button(&feed::words(row), row.width, (x, y))).map(Hit::Act);
    }
    if let Body::Told(told) = &row.body
        && let Some(act) = told.at(x, y)
    {
        return Some(Hit::Act(act));
    }
    // A file sent with a message opens as Files opens it, where the chat's
    // computer said where it is.
    if let Body::Files { chips } = &row.body {
        return chip_at(chips, x, y);
    }
    if let Body::Film(film) = &row.body {
        return super::films::at(film, (row.width, row.height), (x, y));
    }
    if let Body::WhatRan { lines } = &row.body {
        if !(0.0..=row.width).contains(&x) {
            return None;
        }
        let line = &lines[super::ran::line_at(lines, y)?];
        return line.act.clone().map(Hit::Act).or_else(|| chip_at(&line.tiles, x, y - line.y));
    }
    if let Body::Pulls { lines, left } = &row.body {
        let rest = || (*left > 0).then(|| Act::Run(super::pulls::opens(&row.id)));
        return Some(x).filter(|x| (0.0..=row.width).contains(x)).and_then(|x| super::pulls::at(lines, x, y).or_else(rest)).map(Hit::Act);
    }
    if let Body::Change { more: Some(_), laid } = &row.body
        && y > laid.height
    {
        return row.act.clone().map(Hit::Act);
    }
    if let Some(laid) = laid_of(row) {
        let (tx, ty) = (x - text_left(row), y - text_top(row));
        for deco in &laid.decos {
            if let text::Deco::Copy { x: dx, y: dy, width, height, text } = deco
                && tx >= *dx
                && tx <= dx + width
                && ty >= *dy
                && ty <= dy + height
            {
                return Some(Hit::Copy(text.clone()));
            }
            // A table's Copy offers it in every form.
            if let text::Deco::Table { x: dx, y: dy, width, height, table } = deco
                && tx >= *dx
                && tx <= dx + width
                && ty >= *dy
                && ty <= dy + height
            {
                return Some(Hit::Read(super::reading::Spot::Table(table.clone())));
            }
            if let text::Deco::Does { x: dx, y: dy, width, height, press } = deco
                && tx >= dx - 6.
                && tx <= dx + width + 6.
                && ty >= *dy
                && ty <= dy + height
            {
                return Some(Hit::Drawing(row.id.clone(), press.clone()));
            }
            if let text::Deco::Part { x: dx, y: dy, width, height, press } = deco
                && tx >= dx - 6.
                && tx <= dx + width + 6.
                && ty >= *dy
                && ty <= dy + height
            {
                return Some(Hit::Part(row.id.clone(), press.clone()));
            }
            // The file a code block is of opens.
            if let text::Deco::Named { x: dx, y: dy, width, height, path } = deco
                && tx >= *dx
                && tx <= dx + width
                && ty >= *dy
                && ty <= dy + height
                && let Some((path, line)) = linked(path)
            {
                return Some(Hit::File(path, line));
            }
        }
        if let Some(page) = super::visual::at(laid, &row.id, tx, ty) {
            return Some(page);
        }
        if let Some(formula) = laid.drawings.copy_at(tx, ty) {
            return Some(Hit::Copy(formula.clone()));
        }
        if let Some(picture) = super::shown::at(laid, tx, ty) {
            return Some(picture);
        }
        if let Some(leads) = laid.run_at(tx, ty, pans).and_then(|run| run_leads(row, laid, run)) {
            return Some(leads);
        }
        if let Body::Note { actions, laid, .. } = &row.body
            && !actions.is_empty()
            && y > laid.height + 8.
        {
            return note_button(actions, x).map(|id| Hit::Act(Act::Note(row.id.clone(), id.to_owned())));
        }
        return Some(Hit::Text(place(laid, k, tx, ty, pans)));
    }
    if let Some(grip) = super::grip::at(row, y) {
        return Some(grip);
    }
    if matches!(row.body, Body::Box { .. }) && row.part == 1 {
        let words = || words_in(row).map(|laid| Hit::Text(place(laid, k, x - text_left(row), y - text_top(row), pans)));
        return feed::in_box(row, y).map(Hit::Act).or_else(words);
    }
    // Others stand on the same line.
    if matches!(row.body, Body::Summary { .. } | Body::Named { .. } | Body::Becomes { .. } | Body::Ran { .. } | Body::From { .. }) && !(0.0..=row.width).contains(&x) {
        return None;
    }
    row.act.clone().map(Hit::Act)
}

/// What is marked in a row: what is selected, and what is looked for, with
/// the match shown where it is of the same item.
type Marked<'s> = (Option<&'s (Point, Point)>, &'s (Vec<super::found::Lit>, Option<usize>));

/// What of a row the pointer is over: what a press does there, the code it
/// would copy, whether the row shows its own button to copy; and what was
/// just copied.
struct Near<'s> {
    lit: bool,
    act: Option<&'s Act>,
    code: Option<&'s str>,
    over: bool,
    copied: Option<&'s str>,
    /// The computer cannot be reached.
    lost: bool,
    /// The time by the clock of the chat's computer.
    now: f64,
    /// When what the row says was said.
    said: Option<f64>,
    pages: &'s super::visual::Pages,
    /// The page that stopped, by where the row's text names it.
    stopped: Option<usize>,
}

#[allow(clippy::too_many_arguments)]
fn paint_row(row: &Row, k: usize, p: &mut Paint<'_, '_>, t: &Theme, x: i32, y: i32, frame: &Frame, spin: u8, near: &Near<'_>, (selection, found): Marked<'_>, pans: &[f64], want: &mut dyn FnMut(&feed::Chip, i32, i32) -> Result<u64, bool>) {
    let c = &t.chrome;
    let scale = frame.scale;
    let px = |v: f64| (v * scale).round() as i32;
    let w = px(row.width);
    let h = px(row.height);
    let clip = frame.feed;
    let (lit, hovered, hover) = (near.lit, near.act, (near.code, near.copied));
    let light = |p: &mut Paint<'_, '_>| super::found::light(p, t, found, (x, y), clip);
    let copies = |p: &mut Paint<'_, '_>| {
        let Some((left, top)) = copy_place(row).filter(|_| near.over) else { return };
        let r = Rect { x: x + px(left), y: y + px(top), width: px(feed::FOOT), height: px(feed::FOOT) };
        let out = copies_out(row);
        let pressed = matches!(hovered, Some(Act::Copy(id) | Act::CopyOut(id)) if *id == row.id);
        if out {
            // Over the lines, on the ground of their box.
            p.fill(r, 8., tint(t.background, 0xff));
            p.fill(r, 8., tint(c.label, 0x0d));
        }
        if pressed {
            p.fill(r, 8., tint(c.label, 0x10));
        }
        let copied = near.copied.is_some_and(|copied| copied.strip_prefix(row.id.as_str()) == Some(if out { "/out" } else { "" }));
        if copied {
            p.sized(r, Icon::Check, 14., c.label);
        } else {
            p.sized(r, Icon::Copy, 14., if pressed { c.label } else { c.tertiary });
        }
    };
    if !copies_out(row) {
        copies(p);
    }
    if near.over {
        let actions: &[super::under::Action] = match &row.body {
            Body::Foot { actions } | Body::Bubble { actions, .. } => actions,
            _ => &[],
        };
        let places = action_places(row);
        // When it was said, quiet, after an answer's buttons and before those
        // of a message: where there is room.
        if let Some(when) = near.said.and_then(|at| super::under::when(at, near.now, crate::sys::utc_offset((at / 1000.) as u64))) {
            let wide = text::wide(Style::Note, &when);
            let left = match (&row.body, places.last()) {
                (Body::Bubble { .. }, Some((_, left, ..))) => left - 8. - wide,
                (Body::Bubble { .. }, None) => -super::under::ASIDE - 4. - wide,
                // Behind the words of a note.
                (Body::Note { laid, .. }, _) => laid.lines.first().and_then(|line| line.runs.last()).map_or(0., |run| run.x + run.width) + 24. + 10.,
                (_, Some((_, left, _, width))) => left + width + 8.,
                (_, None) => 0.,
            };
            let (from, top) = (x + px(left), places.last().map_or(0., |(_, _, top, _)| *top));
            if from >= frame.column.x && from + px(wide) <= frame.column.x + frame.column.width {
                p.text(Rect { x: from, y: y + px(top), width: px(wide) + 2, height: px(feed::FOOT) }, &when, Style::Note, Align::Start, c.tertiary);
            }
        }
        for ((act, left, top, width), action) in places.into_iter().zip(actions) {
            let r = Rect { x: x + px(left), y: y + px(top), width: px(width), height: px(feed::FOOT) };
            let pressed = hovered == Some(&act);
            if pressed {
                p.fill(r, 8., tint(c.label, 0x10));
            }
            let ink = if pressed { c.label } else { c.tertiary };
            let done = action.id == super::under::COPY && near.copied == Some(row.id.as_str());
            let icon = if done { Icon::Check } else { action.icon };
            match &action.words {
                None => p.sized(r, icon, 14., if done { c.label } else { ink }),
                Some(words) => {
                    p.sized(Rect { x: r.x + px(10.), width: px(14.), ..r }, icon, 14., ink);
                    p.text(Rect { x: r.x + px(30.), width: r.width - px(34.), ..r }, words, Style::Note, Align::Start, if pressed { c.label } else { c.secondary });
                }
            }
        }
    }
    match &row.body {
        Body::Bubble { laid, .. } => {
            // A long one folded shows its beginning, fading at the foot.
            let high = row.height;
            let bubble = Rect { x, y, width: px(row.width), height: px(high) };
            p.fill(bubble, 16., tint(c.label, text::BUBBLE));
            let inner = intersect(clip, Rect { y: y + px(4.), height: px(high - 12.), ..bubble });
            p.marks.push(Mark::Clip(Some(inner)));
            selected(laid, k, selection, p, t, x + px(14.), y + px(9.), scale);
            light(p);
            text::paint(laid, p, t, x + px(14.), y + px(9.), inner, hover, pans);
            p.marks.push(Mark::Clip(Some(clip)));
            if high < laid.height + 18. - 0.5 {
                fade(p, Rect { x: bubble.x, y: bubble.y + bubble.height - px(40.), width: bubble.width, height: px(32.) }, laid.ground(t), 0.);
            }
        }
        Body::Below(below) => {
            if let Some(why) = &below.why {
                text::paint(why, p, t, x + px(row.width - why.widest), y + px(super::below::Below::TOP), clip, (None, None), &[]);
            }
            let line = |left: f64, top: f64, wide: f64| Rect { x: x + px(left), y: y + px(top), width: px(wide) + 2, height: px(super::below::BUTTON) };
            // The chat's own words, quiet; red only where it was not sent.
            if let Some((says, bad)) = below.says {
                let (left, top) = below.says_at(row.width);
                p.text(line(left, top, text::wide(Style::Message, says)), says, Style::Message, Align::Start, if bad { t.danger() } else { c.secondary });
            }
            for (act, name, left, top, wide) in below.places(row.width) {
                let lit = hovered.is_some_and(|h| h == act);
                p.text(line(left, top, wide), name, Style::Section, Align::Start, if lit { t.accent() } else { c.label });
            }
        }
        Body::Ways { ways, says, under } => super::failure::paint(p, t, Rect { x, y, width: w, height: h }, &row.id, (ways, says, *under), hovered),
        Body::Text { laid } | Body::Thought { laid } if row.height < laid.height - 0.5 => {
            // A long answer folded: its beginning, fading into the ground.
            let inner = intersect(clip, Rect { x: x - px(4.), y, width: w + px(8.), height: h });
            p.marks.push(Mark::Clip(Some(inner)));
            super::shown::paint(laid, p, t, (x, y), inner, want);
            selected(laid, k, selection, p, t, x, y, scale);
            light(p);
            text::paint(laid, p, t, x, y, inner, hover, pans);
            super::visual::paint(laid, (&row.id, near.pages), (near.code, near.stopped), p, t, (x, y), inner);
            if near.over {
                laid.drawings.paint_copies(p, t, x, y, hover);
            }
            p.marks.push(Mark::Clip(Some(clip)));
            fade(p, Rect { x: x - px(4.), y: y + h - px(72.), width: w + px(8.), height: px(72.) }, t.background, 0.);
            if copies_out(row) {
                copies(p);
            }
        }
        Body::Text { laid } | Body::Thought { laid } => {
            super::shown::paint(laid, p, t, (x, y), clip, want);
            selected(laid, k, selection, p, t, x, y, scale);
            light(p);
            text::paint(laid, p, t, x, y, clip, hover, pans);
            super::visual::paint(laid, (&row.id, near.pages), (near.code, near.stopped), p, t, (x, y), clip);
            if near.over {
                laid.drawings.paint_copies(p, t, x, y, hover);
            }
            if copies_out(row) {
                copies(p);
            }
        }
        Body::Fold { label, open, warn } => {
            let r = Rect { x, y, width: w, height: h };
            // What went wrong in it stands at its end, in red, whatever the
            // rest has room for.
            let (label, wrong) = label.split_at(feed::failing(label));
            let after = text::wide(Style::Fold, wrong);
            let said = text::wide(Style::Fold, label).min((row.width - 20. - after).max(0.));
            let width = said + after;
            let ink = match (lit, *warn) {
                (true, _) => c.label,
                (false, true) => t.status_label("blocked"),
                (false, false) => c.secondary,
            };
            p.text(Rect { width: px(said) + 2, ..r }, label, Style::Fold, Align::Start, ink);
            if !wrong.is_empty() {
                p.text(Rect { x: x + px(said), width: px(after) + 2, ..r }, wrong, Style::Fold, Align::Start, Ink::Red.rgb(t));
            }
            // A long message's opens down and closes up; the rest point to
            // what they open.
            let icon = match (row.part == 7, *open) {
                (true, false) => Icon::Down,
                (true, true) => Icon::Up,
                (false, true) => Icon::Down,
                (false, false) => Icon::Right,
            };
            if row.act.is_some() {
                p.sized(Rect { x: x + px(width + 7.), width: px(13.), ..r }, icon, 13., c.tertiary);
            }
        }
        Body::Quoted { from, first, open } => {
            let r = Rect { x, y, width: w, height: h };
            let ink = if lit { c.label } else { c.secondary };
            p.sized(Rect { width: px(14.), ..r }, Icon::Reply, 13., c.tertiary);
            let room = row.width - 22. - 20.;
            let wide = text::wide(Style::Entry, from).min(room);
            p.text(Rect { x: x + px(22.), width: px(wide) + 2, ..r }, from, Style::Entry, Align::Start, ink);
            if room - wide > 40. {
                p.text(Rect { x: x + px(22. + wide + 8.), width: px(room - wide - 8.) + 2, ..r }, first, Style::Entry, Align::Start, c.tertiary);
            }
            p.sized(Rect { x: x + w - px(13.), width: px(13.), ..r }, if *open { Icon::Up } else { Icon::Down }, 13., c.tertiary);
        }
        Body::Step { icon, ink, verb, told, what, letters, right, depth, opens, open, spins, stop, talks: _ } => {
            let r = Rect { x, y, width: w, height: h };
            if *depth > 0 {
                p.fill(Rect { x: x - px(12.5), y, width: px(1.5).max(1), height: h }, 0., c.edge);
            }
            let icon_box = Rect { width: px(15.), ..r };
            if *spins {
                p.sized(icon_box, Icon::Spinner(spin), 15., t.accent());
            } else {
                p.sized(icon_box, *icon, 15., ink.rgb(t));
            }
            light(p);
            let (from, to) = feed::step_room(row.width, verb, right, *stop);
            // The button that copies what it did stands after its words.
            let leads = open_place(row).filter(|_| near.over);
            let end = leads.unwrap_or(to);
            let end = if near.over && !what.is_empty() { end - feed::FOOT } else { end };
            if *told {
                p.text(Rect { x: x + px(feed::TOLD), width: px(end - feed::TOLD).max(0), ..r }, verb, Style::Entry, Align::Start, c.label);
            } else {
                p.text(Rect { x: x + px(feed::TOLD), width: (px(from - 33.) + 2).min(px(end - feed::TOLD)).max(0), ..r }, verb, Style::Tab, Align::Start, c.label);
            }
            if !what.is_empty() && !*told {
                let to = end;
                p.text(Rect { x: x + px(from), width: px(to - from).max(0), ..r }, what, *letters, Align::Start, if lit { c.label } else { c.secondary });
            }
            let mut rx = x + px(to + 12.);
            for (s, ink) in right {
                let sw = px(text::wide(Style::Figure, s));
                p.text(Rect { x: rx, width: sw + 2, ..r }, s, Style::Figure, Align::Start, ink.rgb(t));
                rx += sw + px(6.);
            }
            let _ = (opens, open);
            // What leads into a sub-agent's conversation.
            if let Some(at) = leads {
                let lit = matches!(hovered, Some(Act::Aside(id)) if *id == row.id);
                let b = Rect { x: x + px(at), y: y + (h - px(feed::STOP_HIGH)) / 2, width: px(feed::STOP), height: px(feed::STOP_HIGH) };
                p.fill(b, 7., tint(c.label, if lit { 0x26 } else { 0x14 }));
                p.text(b, "Open", Style::Note, Align::Center, c.label);
            }
            // Its own Stop, at its end.
            if *stop {
                let lit = matches!(hovered, Some(Act::Halt(id)) if *id == feed::halts(row));
                let b = Rect { x: x + w - px(feed::STOP), y: y + (h - px(feed::STOP_HIGH)) / 2, width: px(feed::STOP), height: px(feed::STOP_HIGH) };
                p.fill(b, 7., tint(c.label, if lit { 0x26 } else { 0x14 }));
                p.text(b, "Stop", Style::Note, Align::Center, c.label);
            }
        }
        Body::Change { laid, more } => {
            let r = Rect { x, y, width: w, height: h };
            super::change::paint(laid, p, t, r, clip);
            p.marks.push(Mark::Clip(Some(intersect(r, clip))));
            light(p);
            selected(laid, k, selection, p, t, x, y, scale);
            text::paint(laid, p, t, x, y, clip, hover, pans);
            if let Some(more) = more {
                let band = Rect { x: r.x + 1, y: y + px(laid.height), width: r.width - 2, height: px(super::change::REST) };
                p.fill(Rect { height: 1, ..band }, 0., c.rule);
                p.text(Rect { x: band.x + px(14.), width: band.width - px(20.), ..band }, more, Style::Note, Align::Start, if lit { c.label } else { c.secondary });
            }
            p.marks.push(Mark::Clip(Some(clip)));
            copies(p);
        }
        Body::Box { lines, more, out, laid } => {
            let r = Rect { x, y, width: w, height: h };
            p.fill(r, 11., tint(c.label, printed::BOX));
            light(p);
            selected(laid, k, selection, p, t, x + px(feed::IN_BOX), y, scale);
            let tops = feed::Tops::of(lines, more.is_some(), *out);
            let at = |top: f64| Rect { x: r.x + px(13.), y: r.y + px(top), width: r.width - px(26.), height: px(printed::row()) };
            let says = |p: &mut Paint<'_, '_>, top: f64, words: &str, act: Option<fn(String) -> Act>| {
                let lit = act.is_some_and(|act| hovered == Some(&act(row.id.clone())));
                p.text(at(top), words, Style::Note, Align::Start, if lit { c.label } else { c.tertiary });
            };
            if tops.gap > 0. {
                p.fill(Rect { height: 1.max(px(0.5)), ..at(10. + printed::row() * tops.ran as f64 + tops.gap / 2.) }, 0., c.rule);
            }
            if let Some(more) = more {
                says(p, tops.more, more, Some(Act::Out));
            }
            for (k, line) in lines.iter().enumerate() {
                let place = at(tops.line(k));
                if place.y + place.height <= clip.y || place.y >= clip.y + clip.height {
                    continue;
                }
                match line.sign {
                    feed::RAN => super::command::paint(p, t, &line.inks, place),
                    feed::CUT => says(p, tops.line(k), &line.text, Some(Act::Whole)),
                    feed::BETWEEN => says(p, tops.line(k), &line.text, Some(Act::Out)),
                    feed::CUT_SHORT if near.copied.is_some_and(|copied| copied.strip_prefix(row.id.as_str()) == Some("/log")) => says(p, tops.line(k), "Copied", None),
                    feed::CUT_SHORT => says(p, tops.line(k), &line.text, Some(Act::CopyLog)),
                    feed::NOTHING => says(p, tops.line(k), &line.text, None),
                    _ if line.look.is_empty() => p.text(place, &line.text, Style::Printed, Align::Start, c.secondary),
                    _ => printed::paint(p, t, &line.look, c.secondary, place),
                }
            }
            // Its foot can be pulled: a short line there says so.
            if row.part == 1 && near.code == Some(row.id.as_str()) {
                p.fill(Rect { x: r.x + (r.width - px(34.)) / 2, y: r.y + r.height - px(6.), width: px(34.), height: px(3.) }, 1.5, [c.tertiary[0], c.tertiary[1], c.tertiary[2], 255]);
            }
            copies(p);
        }
        Body::Plan { text, state } => {
            light(p);
            super::todos::paint_step(p, t, Rect { x, y, width: w, height: h }, (text, *state), false, spin);
        }
        Body::Note { laid, tone, actions } => {
            light(p);
            let (icon, ink) = match tone.as_str() {
                "warn" => (Some(Icon::Question), Ink::Amber),
                "bad" => (Some(Icon::Warn), Ink::Red),
                "passes" => (Some(Icon::Warn), Ink::Amber),
                "past" => (Some(Icon::Warn), Ink::Secondary),
                quiet => (super::asleep::sign(quiet, spin), Ink::Secondary),
            };
            let (icon, shade) = super::pulls::news::sign(tone, t).map_or((icon, ink.rgb(t)), |(icon, shade)| (Some(icon), shade));
            let left = if icon.is_some() { px(24.) } else { 0 };
            if let Some(icon) = icon {
                p.sized(Rect { x, y: y + px(2.), width: px(15.), height: px(20.) }, icon, 15., shade);
            }
            let tinted = text::Laid {
                lines: laid.lines.iter().cloned().map(|mut l| {
                    if l.runs.iter().all(|r| r.ink == Ink::Label) {
                        for r in &mut l.runs {
                            r.ink = if icon.is_some() { ink } else { Ink::Secondary };
                        }
                    }
                    l
                }).collect(),
                ..(**laid).clone()
            };
            text::paint(&tinted, p, t, x + left, y + px(4.), clip, hover, pans);
            let mut at = 0.;
            for (id, name) in actions {
                let bw = note_button_width(name);
                let b = Rect { x: x + px(at), y: y + px(laid.height.max(20.) + 8. + 8.), width: px(bw), height: px(32.) };
                let lit = hovered.is_some_and(|h| matches!(h, Act::Note(item, action) if *item == row.id && action == id));
                crate::app::look::button(p, b, name, None, crate::app::look::Kind::Plain, super::asleep::button(id, near.lost, lit), t);
                at += bw + NOTE_GAP;
            }
        }
        Body::Given { laid, tops } => {
            light(p);
            for top in tops {
                p.sized(Rect { x, y: y + px(4. + top), width: px(15.), height: px(text::high(text::THOUGHT.line)) }, Icon::Complete, 15., c.status[3]);
            }
            text::paint(laid, p, t, x + px(feed::GIVEN_LEFT), y + px(4.), clip, hover, pans);
        }
        Body::Answered { said, code, by, yes } => {
            light(p);
            let r = Rect { x, y, width: w, height: h };
            p.sized(Rect { width: px(15.), ..r }, if *yes { Icon::Complete } else { Icon::Close }, 15., if *yes { c.status[3] } else { c.tertiary });
            let mut at = x + px(23.);
            let sw = text::wide(Style::Message, said);
            p.text(Rect { x: at, width: px(sw) + 2, ..r }, said, Style::Message, Align::Start, c.secondary);
            at += px(sw + 6.);
            if !code.is_empty() {
                let cw = text::wide(Style::Mono, code).min(f64::from(w) / scale * 0.5);
                p.text(Rect { x: at, width: px(cw) + 2, ..r }, code, Style::Mono, Align::Start, c.secondary);
                at += px(cw + 6.);
            }
            if !by.is_empty() {
                let words = format!("· {by}");
                p.text(Rect { x: at, width: (x + w - at).max(0), ..r }, &words, Style::Message, Align::Start, c.secondary);
            }
        }
        Body::Files { chips } => paint_chips(chips, p, t, (x, y), want),
        // `Films::paint`, which knows what plays.
        Body::Film(_) => {}
        Body::Ran { sign, words, open } => super::ran::paint_button(p, t, Rect { x, y, width: w, height: h }, (*sign, words), *open, lit, spin),
        Body::WhatRan { lines } => {
            super::ran::paint(p, t, Rect { x, y, width: w, height: h }, lines, hovered, spin, near.now);
            for line in lines.iter().filter(|line| !line.tiles.is_empty()) {
                paint_chips(&line.tiles, p, t, (x, y + px(line.y)), want);
            }
        }
        Body::Pulls { lines, left } => super::pulls::paint(p, t, Rect { x, y, width: w, height: h }, (lines, *left), hovered, near.lost, spin),
        Body::Foot { .. } => {}
        Body::Summary { files, file, place, add, del, open } => {
            let r = Rect { x, y, width: w, height: h };
            p.fill(r, 9., tint(c.label, if lit || *open == Some(true) { 0x1c } else { 0x0f }));
            if let Some(open) = open {
                feed::changed::paint_arrow(p, t, r, *open);
            }
            let mut at = x + px(11.);
            p.sized(Rect { x: at, width: px(14.), ..r }, Icon::Branch, 14., c.label);
            at += px(14. + 8.);
            let counts = feed::counted(*add, *del).into_iter().map(|(words, came)| (words, c.status[if came { 3 } else { 4 }]));
            for (words, ink) in std::iter::once((feed::changed(*files, file.as_deref(), place), c.label)).chain(counts) {
                let ww = text::wide(Style::Entry, &words);
                p.text(Rect { x: at, width: px(ww) + 2, ..r }, &words, Style::Entry, Align::Start, ink);
                at += px(ww + 8.);
            }
        }
        Body::Named { words, place, add, del, open } => feed::changed::paint(p, t, Rect { x, y, width: w, height: h }, (words, place, (*add, *del)), *open, lit),
        Body::Becomes { name } => {
            let r = Rect { x, y, width: w, height: h };
            p.fill(r, 9., tint(c.label, if lit { 0x1c } else { 0x0f }));
            p.sized(Rect { x: x + px(11.), width: px(14.), ..r }, Icon::Folder, 14., c.label);
            let (at, wide) = (11. + 14. + 8., text::wide(Style::Tab, name));
            p.text(Rect { x: x + px(at), width: px(wide) + 2, ..r }, name, Style::Tab, Align::Start, c.label);
            p.text(Rect { x: x + px(at + wide + 4.), width: w - px(at + wide + 4.), ..r }, feed::BECOMES, Style::Entry, Align::Start, crate::app::look::link_ink(t));
        }
        Body::Other { title } => {
            light(p);
            p.text(Rect { x, y, width: w, height: h }, title, Style::Fold, Align::Start, c.secondary);
        }
        Body::Now { text, time, opens } => {
            let r = Rect { x, y, width: w, height: h };
            p.sized(Rect { width: px(15.), ..r }, Icon::Spinner(spin), 15., t.accent());
            let took = time.as_ref().map_or(0., |time| 8. + text::wide(Style::Figure, time));
            let end = if opens.is_some() { 20. } else { 0. };
            let wide = Style::Entry.wide_in(text, (row.width - feed::TOLD - took - end).max(0.));
            p.text(Rect { x: x + px(feed::TOLD), width: px(wide) + 2, ..r }, text, Style::Entry, Align::Start, if lit { c.label } else { c.secondary });
            if let Some(open) = opens {
                p.sized(Rect { x: x + px(feed::TOLD + wide + took + 7.), width: px(13.), ..r }, if *open { Icon::Down } else { Icon::Right }, 13., c.tertiary);
            }
            if let Some(time) = time {
                p.text(Rect { x: x + px(feed::TOLD + wide + 8.), width: px(took) + 2, ..r }, time, Style::Figure, Align::Start, c.tertiary);
            }
        }
        Body::Told(told) => {
            selected(&told.laid, k, selection, p, t, x + px(feed::TOLD), y + px(super::arriving::TOP), scale);
            light(p);
            told.paint(p, t, (x, y), frame, hovered);
        }
        // A rule over the whole column, its word in the middle.
        Body::New => {
            let wide = px(Style::Note.wide(feed::NEW) + 20.);
            let side = (w - wide).max(0) / 2;
            for x in [x, x + side + wide] {
                p.fill(Rect { x, y: y + h / 2, width: side, height: px(1.).max(1) }, 0., tint(t.accent(), 0x73));
            }
            p.text(Rect { x: x + side, y, width: wide, height: h }, feed::NEW, Style::Note, Align::Center, t.accent());
        }
        // Centred: the ring (turning while under way), the words and the
        // sizes, and a short rule on each side that fades toward them.
        Body::Divider { label, sizes, running } => {
            light(p);
            let words = if sizes.is_empty() { label.clone() } else { format!("{label} · {sizes}") };
            super::earlier::paint_divider(p, t, Rect { x, y, width: w, height: h }, &words, running.then_some(spin));
        }
        Body::From { before, name } => super::kin::paint(p, t, Rect { x, y, width: w, height: h }, before, name, near.lit),
        Body::Unloaded => {
            light(p);
            let state = crate::app::look::State::hover(near.lit).off(near.lost);
            super::earlier::paint_failed(p, t, Rect { x, y, width: w, height: h }, &feed::words(row), state);
        }
    }
}

/// The files and pictures of a row, from its corner: a picture as itself,
/// a file as its symbol and its name.
fn paint_chips(chips: &[feed::Chip], p: &mut Paint<'_, '_>, t: &Theme, (x, y): (i32, i32), want: &mut dyn FnMut(&feed::Chip, i32, i32) -> Result<u64, bool>) {
    let c = &t.chrome;
    let scale = p.scale;
    let px = |v: f64| (v * scale).round() as i32;
    for chip in chips {
        let r = Rect { x: x + px(chip.x), y: y + px(chip.y), width: px(chip.width), height: px(chip.height) };
        if chip.thumb {
            // The picture itself, once read; its place till then.
            match want(chip, r.width, r.height) {
                Ok(key) => {
                    feed::edge(p, r, c.label);
                    p.marks.push(Mark::Picture { key, x: r.x, y: r.y, width: r.width as u16, height: r.height as u16 });
                }
                // One of the chat's waits quietly; its symbol says
                // that it cannot be shown here.
                Err(never) if chip.of.is_some() => {
                    p.fill(r, feed::THUMB_RADIUS, tint(c.label, 0x0f));
                    if never {
                        p.sized(r, Icon::Picture, 18., c.tertiary);
                    }
                }
                // Till it is read, or where it cannot be: its
                // symbol and its name.
                Err(_) => {
                    p.fill(r, feed::THUMB_RADIUS, tint(c.label, 0x0f));
                    p.sized(Rect { height: r.height - px(18.), ..r }, Icon::Picture, 18., c.tertiary);
                    p.text(Rect { x: r.x + px(8.), y: r.y + r.height - px(30.), width: r.width - px(16.), height: px(18.) }, &chip.name, Style::Note, Align::Center, c.secondary);
                }
            }
            continue;
        }
        if chip.more > 0 {
            p.fill(r, feed::THUMB_RADIUS, tint(c.label, 0x14));
            p.text(r, &format!("+{}", chip.more), if chip.act.is_some() { Style::Entry } else { Style::Heading }, Align::Center, c.label);
            continue;
        }
        p.fill(r, 10., tint(c.label, 0x14));
        p.sized(Rect { x: r.x + px(11.), width: px(15.), ..r }, if chip.picture { Icon::Picture } else { Icon::File }, 15., c.secondary);
        let words = Rect { x: r.x + px(11. + 15. + 8.), width: r.width - px(11. + 15. + 8. + 10.), ..r };
        p.text(words, &chip.name, Style::Entry, Align::Start, c.label);
        if !chip.about.is_empty() {
            p.text(words, &chip.about, Style::Entry, Align::End, c.secondary);
        }
    }
}

/// A band that fades from nothing at its top to `ground` at its foot, over
/// what was drawn under it.
fn fade(p: &mut Paint<'_, '_>, band: Rect, ground: [u8; 3], radius: f64) {
    let steps = 12;
    let each = (band.height / steps).max(1);
    for s in 0..steps {
        let alpha = (255 * (s + 1) / (steps + 1)) as u8;
        let last = s + 1 == steps;
        let r = Rect { y: band.y + s * each, height: if last { band.height - s * each } else { each }, ..band };
        p.fill(r, if last { radius } else { 0. }, tint(ground, alpha));
    }
}

/// `over` laid over `ground` at `alpha`, as one colour.
pub(super) fn blend(ground: [u8; 3], over: [u8; 3], alpha: u8) -> [u8; 3] {
    let a = u32::from(alpha);
    let mix = |g: u8, o: u8| ((u32::from(g) * (255 - a) + u32::from(o) * a) / 255) as u8;
    [mix(ground[0], over[0]), mix(ground[1], over[1]), mix(ground[2], over[2])]
}

pub(super) fn intersect(a: Rect, b: Rect) -> Rect {
    let x = a.x.max(b.x);
    let y = a.y.max(b.y);
    let right = (a.x + a.width).min(b.x + b.width);
    let bottom = (a.y + a.height).min(b.y + b.height);
    Rect { x, y, width: (right - x).max(0), height: (bottom - y).max(0) }
}

/// Where `count` characters of a line end, from its start, in points.
pub(super) fn x_at(line: &text::Line, count: usize) -> f64 {
    let mut left = count;
    for run in &line.runs {
        let n = run.text.chars().count();
        if left <= n {
            return run.x + text::x_of(run, left);
        }
        left -= n;
    }
    line.runs.last().map_or(0., |r| r.x + r.width)
}

/// The part of a row's text a selection covers, under it.
#[allow(clippy::too_many_arguments)]
fn selected(laid: &text::Laid, k: usize, selection: Option<&(Point, Point)>, p: &mut Paint<'_, '_>, t: &Theme, x: i32, y: i32, scale: f64) {
    let Some((a, b)) = selection else { return };
    if k < a.row || k > b.row {
        return;
    }
    let px = |v: f64| (v * scale).round() as i32;
    let color = tint(t.accent(), if t.is_dark() { 0x55 } else { 0x40 });
    for (n, line) in laid.lines.iter().enumerate() {
        let after_start = k > a.row || n > a.line || n == a.line;
        let before_end = k < b.row || n < b.line || n == b.line;
        if !(after_start && before_end) || (k == a.row && n < a.line) || (k == b.row && n > b.line) {
            continue;
        }
        let chars = feed::line_text(line).chars().count();
        let from = if k == a.row && n == a.line { text::whole(line, a.char, false) } else { 0 };
        let to = if k == b.row && n == b.line { text::whole(line, b.char.min(chars), true) } else { chars };
        if to <= from && !(to == from && chars == 0 && (k != b.row || n != b.line)) {
            continue;
        }
        let at = |count: usize| -> f64 {
            let mut left = count;
            for run in &line.runs {
                let n = run.text.chars().count();
                if left <= n {
                    return run.x + text::x_of(run, left);
                }
                left -= n;
            }
            line.runs.last().map_or(0., |r| r.x + r.width)
        };
        let (x0, x1) = (at(from), if to > from { at(to) } else { at(from) + 4. });
        // Down to where the next line begins, whatever the size.
        let top = px(line.y);
        p.fill(Rect { x: x + px(line.x + x0), y: y + top, width: px(x1 - x0).max(1), height: px(line.y + line.height) - top }, 0., color);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_double_click_takes_the_word_with_what_is_joined_in_it_and_no_stop_after_it() {
        let taken = |text: &str, at: usize| {
            let chars: Vec<char> = text.chars().collect();
            let (from, to) = word_at(&chars, at);
            chars[from..to].iter().collect::<String>()
        };
        let text = "Don’t cut talk.rs: a well-known 0.33.1 (ünlü) end.";
        for (at, word) in [(0, "Don’t"), (5, "Don’t"), (6, "cut"), (12, "talk.rs"), (17, "talk.rs"), (22, "well-known"), (33, "0.33.1"), (40, "ünlü"), (47, "end"), (49, "end"), (50, ".")] {
            assert_eq!(taken(text, at), word, "at {at}");
        }
        assert_eq!((taken("a -> b", 2), taken("  --base", 3), taken("snake_case(x)", 10)), ("-".to_owned(), "-".to_owned(), "snake_case".to_owned()));
        assert_eq!((word_at(&[], 0), word_at(&[' ', ' '], 1)), ((0, 0), (0, 2)));
    }

    #[test]
    fn the_rest_of_a_command_opens_with_a_press_where_it_printed_nothing() {
        let what = (1..=9).map(|n| format!("touch {n}.txt")).collect::<Vec<_>>().join("\n");
        let step = J::obj().with("id", "s").with("kind", "step").with("verb", "run").with("title", "Ran").with("what", what).with("state", "done").with("exit", 0.).with("out", "");
        let mut conv = Conversation::default();
        conv.apply(&J::obj().with("n", 1.).with("set", J::Arr(vec![step])));
        let opened = feed::Opened { steps: ["s".to_owned()].into(), ..Default::default() };
        let laid = feed::build(&conv, &mut feed::Cache::default(), &opened, 700., 0.);
        let row = laid.rows.iter().find(|row| row.part == 1).unwrap();
        let press = |line: usize| match inside(row, 0, 40., 10. + 18. * line as f64 + 9., &[]) {
            Some(Hit::Act(act)) => Some(act),
            _ => None,
        };
        assert_eq!((press(3), press(4), press(5)), (None, Some(Act::Whole("s".into())), None));
    }

    /// The buttons of the newest answer are in sight, but not while its agent
    /// goes on under them, nor under what a sub-agent came back with.
    #[test]
    fn the_buttons_under_an_answer_stay_in_sight_only_at_the_end() {
        let mut conv = Conversation::default();
        let set = r#"{"n":1,"set":[{"id":"t","kind":"turn","at":1,"began":1,"ms":9000,"end":"done"},{"id":"a","kind":"step","turn":"t","at":2,"verb":"agent","what":"Look","state":"done","ms":3000,"out":"**Found.**"},{"id":"x","kind":"text","turn":"t","at":3,"text":"It is mended."}]}"#;
        conv.apply(&J::parse(set).unwrap());
        let opened = feed::Opened { steps: ["a".to_owned()].into(), turns: ["t".to_owned()].into(), ..Default::default() };
        let rows = feed::build(&conv, &mut feed::Cache::default(), &opened, 700., 0.).rows;
        let foot = rows.iter().position(|row| matches!(row.body, Body::Foot { .. }));
        assert!(foot.is_some() && at_the_end(&rows, false) == foot && at_the_end(&rows, true).is_none(), "{rows:?}");
        // The report's own button copies it, as that of a box does.
        let report = rows.iter().find(|row| row.reports()).unwrap();
        assert!(matches!(inside(report, 0, report.width - 12., 8., &[]), Some(Hit::Act(Act::CopyOut(id))) if id == "a"));
        assert!(!matches!(inside(report, 0, 12., 8., &[]), Some(Hit::Act(_))));
    }

    /// A turn is over, and its person waits for the tests it left running: the
    /// line over it counts on, and so does their row; that of a server, too.
    #[cfg(target_os = "linux")]
    #[test]
    fn what_a_turn_left_going_counts_on() {
        use super::super::asking::tests::heard::{chat, hears};
        for waits in [r#","waits":{"commands":1,"since":1}"#, ""] {
            let mut talk = chat();
            let began = crate::chat::js::now_ms() - 90_000.;
            let set = format!(
                r#"{{"id":"t","kind":"turn","at":1,"began":{began},"ms":9000,"end":"done"{waits}}},{{"id":"s","kind":"step","turn":"t","at":2,"verb":"run","title":"Running","what":"cargo test","began":{began},"state":"doing"}},{{"id":"x","kind":"text","turn":"t","at":3,"text":"I wait."}}"#
            );
            hears(&mut talk, &[format!(r#"{{"n":2,"set":[{set}]}}"#)]);
            let said = |talk: &mut Talk| talk.rows(700.).rows.iter().map(feed::words).collect::<Vec<_>>();
            let before = said(&mut talk);
            talk.conv.ahead += 60_000.;
            let after = said(&mut talk);
            assert_ne!(before.iter().find(|said| said.contains("cargo test")), after.iter().find(|said| said.contains("cargo test")));
            assert_eq!(before[0] != after[0], !waits.is_empty(), "{before:?} {after:?}");
        }
    }

    /// What is chosen of a sub-agent's report is copied as it was written, and
    /// with its looks beside that.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_sub_agents_report_is_copied_as_it_was_written() {
        use super::super::asking::tests::heard::{chat, hears};
        let mut talk = chat();
        let step = r#"{"id":"a","kind":"step","at":2,"verb":"agent","what":"Look at the cache","state":"done","ms":3000,"out":"**Found.** It is in `src/cache.ts:6`."}"#;
        hears(&mut talk, &[format!(r#"{{"n":2,"set":[{step}]}}"#)]);
        talk.press(&Hit::Act(Act::Step("a".into())));
        let row = talk.rows(700.).rows.iter().position(|row| row.reports()).unwrap();
        talk.selection = Some((Point { row, line: 0, char: 7 }, Point { row, line: 0, char: 31 }));
        let copied = talk.copied().unwrap();
        assert_eq!(copied.text, "It is in `src/cache.ts:6`.");
        assert!(copied.html.as_deref().is_some_and(|html| html.contains("<p>It is in <code ") && html.contains(">src/cache.ts:6</code>.</p>")), "{copied:?}");
        talk.press(&Hit::Act(Act::CopyOut("a".into())));
        assert!(talk.wants.iter().any(|want| matches!(want, Want::Clipboard(all) if all == "**Found.** It is in `src/cache.ts:6`.")));
    }

    /// Of a long output only the end is here, and why its command failed stands
    /// before that: all of it is asked for as it is opened, and only then.
    #[cfg(target_os = "linux")]
    #[test]
    fn what_a_failed_command_printed_comes_whole_as_it_is_opened() {
        use super::super::asking::tests::heard::{chat, hears};
        let mut talk = chat();
        let ran = |id: &str, more: &str| format!(r#"{{"id":"{id}","kind":"step","at":2,"verb":"run","title":"Ran","what":"cargo test","out":"the end",{more}}}"#);
        let steps = [ran("a", r#""state":"failed","exit":1,"cut":90000,"log":"/orbit/tasks/7.txt""#), ran("b", r#""state":"done","exit":0,"cut":90000"#), ran("c", r#""state":"failed","exit":1"#)];
        hears(&mut talk, &[format!(r#"{{"n":2,"set":[{}]}}"#, steps.join(","))]);
        for id in ["a", "b", "c"] {
            talk.press(&Hit::Act(Act::Step(id.into())));
        }
        let asked: Vec<&str> = talk.asked.iter().filter(|(_, request)| request.str("do") == Some("item")).filter_map(|(_, request)| request.str("id")).collect();
        assert_eq!(asked, ["a"]);
        talk.press(&Hit::Act(Act::CopyLog("a".into())));
        assert!(talk.wants.iter().any(|want| matches!(want, Want::Clipboard(path) if path == "/orbit/tasks/7.txt")));
    }

    #[test]
    fn a_double_click_on_code_in_a_line_takes_all_of_it_also_where_it_goes_on_in_the_next() {
        let text = "Run `git push origin main` or `make`, not **both** at once.";
        for room in [600., 120.] {
            let laid = super::super::drawing::markdown(text, false, room, Ink::Label, &Default::default());
            assert_eq!(laid.lines.len() > 1, room < 200.);
            let taken = |at: &str, grain: Grain| {
                let (line, char) = laid.lines.iter().enumerate().find_map(|(n, line)| feed::line_text(line).find(at).map(|k| (n, k))).unwrap();
                let (from, to) = taken_in(&laid, &Point { row: 0, line, char: char + 1 }, grain);
                let lines = laid.lines.iter().enumerate().skip(from.line).take(to.line + 1 - from.line).map(|(n, line)| {
                    let chars: Vec<char> = feed::line_text(line).chars().collect();
                    chars[if n == from.line { from.char } else { 0 }..if n == to.line { to.char } else { chars.len() }].iter().collect::<String>()
                });
                lines.collect::<Vec<_>>().join("|").replace([' ', '|'], "")
            };
            assert_eq!([taken("push", Grain::Word), taken("main", Grain::Word), taken("make", Grain::Word), taken("both", Grain::Word)], ["gitpushoriginmain", "gitpushoriginmain", "make", "both"], "{room}");
            assert_eq!(taken("push", Grain::Line), "Rungitpushoriginmainormake,notbothatonce.", "{room}");
        }
        // At its end, and before the first letter after it.
        let coded = [false, true, true, false, false];
        assert_eq!(["a--- b", "a--b b"].map(|text| code_at(&text.chars().collect::<Vec<_>>(), &coded, 3)), [Some((1, 3)), None]);
    }

    /// A page is asked for again on the next line where the one before was
    /// lost. By then the conversation can have begun anew, with the same ids,
    /// and its last items here: what the page brings lies further back.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_page_asked_for_before_the_conversation_began_anew_moves_nothing() {
        use super::super::asking::tests::heard::hears;
        let part = |from: usize, to: usize| (from..=to).map(|k| format!(r#"{{"id":"i{k}","kind":"text","at":{k},"text":"{k}"}}"#)).collect::<Vec<_>>().join(",");
        let first = |epoch: &str, from: usize, to: usize| [format!(r#"{{"hello":1,"epoch":"{epoch}","chat":"c"}}"#), format!(r#"{{"n":2,"set":[{}]}}"#, part(from, to)), r#"{"n":2,"ready":true}"#.into()];
        let mut talk = Talk::made(Default::default(), &Default::default(), 1, Some("c"), true);
        hears(&mut talk, &first("e1", 101, 160));
        let page = |talk: &mut Talk, before: &str| {
            let key = talk.ask(J::obj().with("do", "page").with("before", before));
            talk.earlier.awaits(&key);
            key
        };
        let key = page(&mut talk, "i101");
        hears(&mut talk, &first("e2", 941, 1000));
        hears(&mut talk, &[format!(r#"{{"re":"{key}","ok":true,"items":[{}],"more":true}}"#, part(41, 100))]);
        assert_eq!((talk.conv.first().unwrap().id.as_str(), talk.conv.items.len(), talk.earlier.awaited().is_none()), ("i941", 60, true));
        // The next one, from where the part held begins, is taken.
        let key = page(&mut talk, "i941");
        hears(&mut talk, &[format!(r#"{{"re":"{key}","ok":true,"items":[{}],"more":true}}"#, part(881, 940))]);
        assert_eq!((talk.conv.first().unwrap().id.as_str(), talk.conv.items.len()), ("i881", 120));
    }

    /// After an update the chat's program is another one, and tells the same
    /// conversation again from its end.
    #[cfg(target_os = "linux")]
    #[test]
    fn who_reads_further_up_stays_there_with_what_they_opened_as_the_program_begins_anew() {
        use super::super::asking::tests::heard::hears;
        let part = |from: usize, to: usize| (from..=to).map(|k| format!(r#"{{"id":"i{k}","kind":"text","at":{k},"text":"{k}"}}"#)).collect::<Vec<_>>().join(",");
        let first = |epoch: &str, chat: &str, from: usize| {
            let hello = format!(r#"{{"hello":1,"epoch":"{epoch}","chat":"{chat}","part":{{"from":{from},"more":{}}}}}"#, from > 1);
            [hello, format!(r#"{{"n":2,"set":[{}]}}"#, part(from, 160)), r#"{"n":2,"ready":true}"#.into()]
        };
        let y = |talk: &mut Talk, id: &str| talk.rows(700.).rows.iter().find(|row| row.id == id).unwrap().y;
        let mut talk = Talk::made(Default::default(), &Default::default(), 1, Some("c"), true);
        hears(&mut talk, &first("e1", "c", 1));
        (talk.top, talk.follow) = (y(&mut talk, "i80") + 5., false);
        talk.opened.steps.insert("s".into());
        hears(&mut talk, &first("e2", "c", 101));
        talk.back_to_place(700.);
        assert!(talk.back_is_far() && !talk.follow);
        let key = talk.ask(J::obj().with("do", "page").with("before", "i101"));
        talk.earlier.awaits(&key);
        hears(&mut talk, &[format!(r#"{{"re":"{key}","ok":true,"items":[{}],"more":true}}"#, part(41, 100))]);
        talk.back_to_place(700.);
        assert_eq!((talk.top - y(&mut talk, "i80"), talk.follow, talk.opened.steps.contains("s")), (5., false, true));
        // The same conversation without what was read, as once it is cleared,
        // and another one: both stand at their end.
        hears(&mut talk, &[r#"{"hello":1,"epoch":"e3","chat":"c"}"#.into(), r#"{"n":1,"ready":true}"#.into()]);
        talk.back_to_place(700.);
        assert!(talk.follow);
        talk.follow = false;
        hears(&mut talk, &first("e4", "d", 1));
        assert!(talk.follow && talk.opened.steps.is_empty());
    }

    /// How a line to a program of version `version` begins, one in `phase`.
    #[cfg(target_os = "linux")]
    fn begins(talk: &mut Talk, epoch: &str, version: &str, phase: &str) {
        let hello = format!(r#"{{"hello":1,"epoch":"{epoch}","chat":"c","version":"{version}"}}"#);
        super::super::asking::tests::heard::hears(talk, &[hello, tells(phase), r#"{"ready":true}"#.into()]);
    }

    #[cfg(target_os = "linux")]
    fn tells(phase: &str) -> String {
        format!(r#"{{"state":{{"phase":"{phase}"}}}}"#)
    }

    /// The program an older version left behind is asked to give way once it
    /// has held nothing for a moment, not between two messages; at its next
    /// rest again where it was at work by then; and no more where it stays.
    #[cfg(target_os = "linux")]
    #[test]
    fn an_older_program_is_asked_to_go_once_it_rests_and_again_only_where_it_was_at_work() {
        use super::super::asking::tests::heard::hears;
        // Whether it is, once nothing happened for that long: the line is let
        // go then, and opened anew.
        let asked = |talk: &mut Talk| {
            assert!(!talk.renews(), "at once");
            if let Some(since) = &mut talk.rests {
                *since -= RESTS;
            }
            let asked = talk.renews();
            if asked {
                talk.rest();
            }
            asked
        };
        let mut talk = Talk::made(Default::default(), &Default::default(), 1, Some("c"), true);
        begins(&mut talk, "e1", "0.0.1", "working");
        assert!(!asked(&mut talk));
        for _ in 0..2 {
            hears(&mut talk, &[tells("quiet")]);
            assert!(!talk.renews());
            hears(&mut talk, &[tells("working")]);
            assert!(!asked(&mut talk), "written to again at once");
            hears(&mut talk, &[tells("quiet")]);
            assert!(asked(&mut talk));
            // At work by the time it was asked.
            begins(&mut talk, "e1", "0.0.1", "working");
        }
        hears(&mut talk, &[tells("quiet")]);
        assert!(asked(&mut talk));
        // One that ended meanwhile, with another of its version in its place,
        // is not asked for ever either.
        for epoch in ["e1", "e2"] {
            begins(&mut talk, epoch, "0.0.1", "quiet");
            for phase in ["quiet", "working", "quiet"] {
                hears(&mut talk, &[tells(phase)]);
                assert!(!asked(&mut talk), "it stays");
            }
        }
        // One that held nothing as the line was opened may only have been slow
        // to answer then. This version's never is.
        for (version, is) in [("0.0.1", true), (version!(), false)] {
            let mut talk = Talk::made(Default::default(), &Default::default(), 1, Some("c"), true);
            begins(&mut talk, "e1", version, "quiet");
            assert_eq!(asked(&mut talk), is);
        }
    }

    /// The new one tells the conversation anew: it waits for a person who
    /// reads further up or has something open there, and for what is on its
    /// way. How much of the work a chat shows is as the settings say after it.
    #[cfg(target_os = "linux")]
    #[test]
    fn an_older_program_stays_while_something_is_open_that_another_would_close() {
        use super::super::asking::tests::heard::hears;
        type Does = fn(&mut Talk);
        let held: [(&str, Does, Does); 6] = [
            ("reads further up", |talk| talk.follow = false, |talk| talk.follow = true),
            ("a step unfolded", |talk| talk.press(&Hit::Act(Act::Step("s".into()))), |talk| talk.press(&Hit::Act(Act::Step("s".into())))),
            ("text selected", |talk| talk.selection = Some((Point { row: 0, line: 0, char: 0 }, Point { row: 0, line: 0, char: 1 })), |talk| talk.selection = None),
            ("a request on its way", |talk| drop(talk.ask(J::obj().with("do", "page"))), |talk| talk.asked.clear()),
            ("a file with the words", |talk| talk.composer.files.extend(super::super::composer::File::of(&std::env::current_exe().unwrap().to_string_lossy())), |talk| talk.composer.files.clear()),
            ("a question that went a moment ago", |talk| talk.lingering = super::super::model::Item::of(J::obj().with("id", "a").with("kind", "ask"), 1).map(|item| (item, Instant::now() + RESTS)), |talk| talk.lingering = None),
        ];
        for (what, opens, closes) in held {
            let mut talk = Talk::made(Default::default(), &Default::default(), 1, Some("c"), true);
            begins(&mut talk, "e1", "0.0.1", "working");
            hears(&mut talk, &[tells("quiet")]);
            assert!(!talk.renews() && talk.rests.is_some(), "{what}");
            opens(&mut talk);
            assert!(!talk.renews() && talk.rests.is_none(), "{what}");
            closes(&mut talk);
            assert!(!talk.renews() && talk.rests.is_some(), "{what}");
        }
        let mut talk = Talk::made(Default::default(), &Default::default(), 1, Some("c"), true);
        begins(&mut talk, "e1", "0.0.1", "quiet");
        talk.set_shows(crate::settings::Steps::Messages, &Default::default());
        begins(&mut talk, "e2", version!(), "quiet");
        assert_eq!(talk.opened.shows, crate::settings::Steps::Messages);
    }

    /// In a column with little room a turn's line keeps its arrow, and the
    /// button that copies a step's words stands beside what is at the row's
    /// end or not at all.
    #[test]
    fn nothing_at_the_end_of_a_line_leaves_a_narrow_column_or_stands_on_the_rest() {
        let row = |width: f64, body: Body| Row { id: "s".into(), part: 0, y: 0., height: 28., x: 0., width, body, act: None, lay: None };
        let right = vec![("+14".to_owned(), text::Ink::Green), ("−3".to_owned(), text::Ink::Red)];
        let mut copies = [0, 0];
        for width in (110..420).step_by(5).map(f64::from) {
            let step = row(width, Body::Step { icon: Icon::File, ink: text::Ink::Label, verb: "Edited".into(), told: false, what: "src/render.rs".into(), letters: Style::Mono, right: right.clone(), depth: 0, opens: true, open: false, spins: false, stop: false, talks: false });
            let end = feed::step_room(width, "Edited", &right, false).1;
            let copy = copy_place(&step);
            assert!(copy.is_none_or(|(left, _)| left + feed::FOOT <= end + 1.), "{width}: {copy:?} before {end}");
            copies[usize::from(copy.is_some())] += 1;
            let all = Rect { x: 0, y: 0, width: 2000, height: 2000 };
            let frame = Frame { area: all, room: all, head: Rect::default(), column: all, feed: all, dock: all, strip: Rect::default(), scale: 1., window: 1., line: false, kept: None };
            let near = Near { lit: false, act: None, code: None, over: false, copied: None, lost: false, now: 0., said: None, pages: &super::super::visual::Pages::default(), stopped: None };
            // One with nothing to open has no arrow.
            for act in [Some(Act::Turn("t".into())), None] {
                let mut marks = Vec::new();
                let fold = Row { act, ..row(width, Body::Fold { label: "Worked for 1 m 12 s · 2 steps".into(), open: false, warn: false }) };
                paint_row(&fold, 0, &mut Paint { marks: &mut marks, scale: 1. }, &crate::app::theme::DARK, 0, 0, &frame, 0, &near, (None, &Default::default()), &[], &mut |_, _, _| Err(false));
                let arrows: Vec<i32> = marks.iter().filter_map(|m| if let Mark::Icon { x, side, .. } = m { Some(x + i32::from(*side)) } else { None }).collect();
                assert!(arrows.len() == usize::from(fold.act.is_some()) && arrows.iter().all(|end| f64::from(*end) <= width), "{width}: {arrows:?}");
            }
        }
        assert!(copies.iter().all(|n| *n > 0), "{copies:?}");
    }

    /// Answers with letters of more than one byte, marks, tabs and lines that
    /// go on.
    const TEXTS: [&str; 7] = [
        "Boştaki kareler artık hiçbir şeye mal olmuyor — her bölme “kendi” değişikliğini tutuyor. **Değişmeyen bölme** `önceki.rs` çizimini geri veriyor 👩‍💻 ve [şu notlara](https://example.com/ş) bakılıyor.",
        "> ilk satır — uzun\n> ikinci satır\n>> üçüncü\n\nson",
        "1. birinci öğe\n   devamı şöyle\n2. ikinci\n\t- çocuk öğe\n\t  onun devamı\n- [x] öğle\n\n\tşu da onun",
        "Bir \\*yıldız\\* ve \\_çizgi\\_ böyle,\r\nyeni satırda ğ",
        "```go\nfunc çiz() {\n\tfmt.Println(\"ığüşöç\")\t// ş\n\n\t\tdönüş := 1\n}\n```\n\nson ş",
        "- şu:\n\t```\n\tığ\tüş\n\t\töç\n\t```",
        "| Ağaç | Yük |\n|---|---|\n| ş\\|ğ | `ö ü` |\n| ı | **ç** ş |",
    ];

    /// Every letter of an answer is copied from where it was written, in a
    /// column of any width: after letters of more than one byte, on a line of
    /// a quote or a list that goes on, beside marks and after a tab.
    #[test]
    fn every_letter_of_an_answer_knows_where_it_was_written() {
        for source in TEXTS {
            for width in [90., 260., 720.] {
                let laid = text::markdown(source, false, width, text::Ink::Label);
                for (n, line) in laid.lines.iter().enumerate() {
                    let letters: Vec<char> = feed::line_text(line).chars().collect();
                    let mut left = 0;
                    for (k, letter) in letters.iter().enumerate() {
                        let (from, to) = (src_from(&laid, (n, k), Some((n, k + 1)), source), src_at(&laid, n, k + 1, source));
                        let copied = &source[from..to.max(from)];
                        // A tab stands for four blanks, taken with the first.
                        left = if copied == "\t" { 3 } else { usize::saturating_sub(left, 1) };
                        assert!(copied == letter.to_string() || *letter == ' ' && (copied == "\t" || copied.is_empty() && left < 3), "{letter:?} of {letters:?} at {n} {k} is {copied:?}, {width} wide");
                    }
                }
            }
        }
    }

    /// What is drawn is chosen whole and copied as it was written, and so is
    /// what is around it.
    #[test]
    fn a_drawing_is_chosen_whole_and_copied_as_it_was_written() {
        use super::super::drawing::{self, What, tests::said};
        let source = "Önce $x^2$ sonra\n\n```mermaid\ngantt\n  a :1d\n```\n\n\\[\ny\n\\]\n\nson";
        said(What::Line, "x^2", Ok((30., 20.)));
        said(What::Diagram, "gantt\n  a :1d", Ok((300., 120.)));
        said(What::Block, "y", Ok((30., 20.)));
        let laid = drawing::markdown(source, false, 600., text::Ink::Label, &Default::default());
        let lines: Vec<String> = laid.lines.iter().map(feed::line_text).collect();
        assert_eq!(lines, ["Önce $x^2$ sonra", "gantt\n  a :1d", "\\[\ny\n\\]", "son"]);
        let copied = |from: (usize, usize), to: (usize, usize)| &source[src_from(&laid, from, Some(to), source)..src_at(&laid, to.0, to.1, source)];
        // From within it to within it, it is the whole of it.
        assert_eq!(copied((0, 7), (0, 8)), "$x^2$");
        assert_eq!(copied((0, 0), (0, 7)), "Önce $x^2$");
        assert_eq!(copied((1, 3), (1, 4)), "gantt\n  a :1d");
        assert_eq!(copied((2, 1), (2, 2)), "\\[\ny\n\\]");
        assert_eq!(copied((0, 11), (3, 3)), &source[source.find("sonra").unwrap()..]);
        // Its words are the same whether it is drawn or not, so that a place
        // after it stays.
        let bare = text::markdown(source, false, 600., text::Ink::Label);
        let to_the_last = |laid: &text::Laid| chars_before(laid, laid.lines.len() - 1, 1);
        assert_eq!(to_the_last(&laid), to_the_last(&bare));
    }

    /// So is a picture that stands in its answer, and one that is none.
    #[test]
    fn a_picture_in_an_answer_is_chosen_whole_and_copied_as_it_was_written() {
        use super::super::shown::tests::{answer, none, there};
        let source = "Look:\n\n![Page one](a.png \"now\") ![Page two](b.png)\n\n![](one.png)\n\nson";
        let item = answer(source, &[there("a.png", 100, 50), there("b.png", 100, 50), none("one.png", "gone")].join(","));
        let laid = feed::lay(&item, feed::Lay::Markdown(700.), &Default::default());
        let lines: Vec<String> = laid.lines.iter().map(feed::line_text).collect();
        assert_eq!(lines, ["Look:", "Page one Page two", "one.png", "son"]);
        let copied = |from: (usize, usize), to: (usize, usize)| &source[src_from(&laid, from, Some(to), source)..src_at(&laid, to.0, to.1, source)];
        assert_eq!(copied((1, 0), (1, 3)), "![Page one](a.png \"now\")");
        assert_eq!(copied((1, 11), (1, 12)), "![Page two](b.png)");
        assert_eq!(copied((0, 4), (1, 17)), ":\n\n![Page one](a.png \"now\") ![Page two](b.png)");
        assert_eq!(copied((0, 0), (3, 3)), source);
        // Before the program told of them its words were the same: a place
        // after them stays.
        let bare = text::markdown(source, false, 700., text::Ink::Label);
        let to_the_last = |laid: &text::Laid| chars_before(laid, laid.lines.len() - 1, 1);
        assert_eq!(to_the_last(&laid), to_the_last(&bare));
    }

    /// A place in an answer is at the same letter once the column is as wide
    /// as another.
    #[test]
    fn a_place_in_an_answer_stays_at_its_letter_as_the_column_changes() {
        for source in TEXTS {
            for (before, after) in [(90., 720.), (720., 90.), (260., 120.)] {
                let [was, now] = [before, after].map(|width| text::markdown(source, false, width, text::Ink::Label));
                let letters = |laid: &text::Laid| laid.lines.iter().map(|line| feed::line_text(line).chars().collect::<Vec<char>>()).collect::<Vec<_>>();
                let shown = letters(&now);
                for (n, line) in letters(&was).iter().enumerate() {
                    for (k, letter) in line.iter().enumerate().filter(|(_, letter)| **letter != ' ') {
                        let (line, char) = place_after(&now, chars_before(&was, n, k));
                        // Where a word is broken, its next letter is on the
                        // next line.
                        let at = shown[line].get(char).or_else(|| shown.get(line + 1)?.first());
                        assert_eq!(at, Some(letter), "{n} {k} is at {line} {char}: {before} {after} {source}");
                    }
                }
            }
        }
    }

    /// A file of a repository beside the chat's own is named as it is typed
    /// there; a way that turns back further on is no name an agent gives.
    #[test]
    fn a_way_out_of_the_chats_folder_leads_to_a_file() {
        assert_eq!(file_of("../server/src/draw.rs:4"), Some(("../server/src/draw.rs".into(), 4)));
        assert_eq!(linked("../../server/draw.rs#L7"), Some(("../../server/draw.rs".into(), 7)));
        for none in ["src/../draw.rs", "../", "..", "../..", "../a/../b.rs"] {
            assert_eq!(file_of(none), None, "{none}");
        }
    }

    #[test]
    fn a_link_leads_to_a_file_by_its_path_or_its_address_and_to_its_line() {
        let to = |target: &str| linked(target).map(|(path, line)| format!("{path} {line}")).unwrap_or_default();
        for (target, wanted) in [
            ("src/render.rs", "src/render.rs 1"),
            ("src/render.rs:42", "src/render.rs 42"),
            ("src/render.rs#L42", "src/render.rs 42"),
            ("/w/orbit/notes.txt:12:7", "/w/orbit/notes.txt 12"),
            ("/w/orbit/Makefile", "/w/orbit/Makefile 1"),
            ("file:///w/orbit/my%20notes%C4%9F.txt", "/w/orbit/my notesğ.txt 1"),
            ("file:///w/orbit/notes.txt#L12-L30", "/w/orbit/notes.txt 12"),
            ("file:///w/orbit/../secret.txt", ""),
            ("//example.com/a.txt", ""),
            ("https://example.com/a.txt#L4", ""),
            ("https://example.com/", ""),
        ] {
            assert_eq!(to(target), wanted, "{target}");
        }
    }

    /// The words a point in laid out text is in, by the line they stand on.
    fn words_at(laid: &text::Laid, x: f64, y: f64, pans: &[f64]) -> (String, usize) {
        let point = place(laid, 0, x, y, pans);
        (feed::line_text(&laid.lines[point.line]), point.char)
    }

    #[test]
    fn a_press_in_a_table_is_in_the_cell_it_is_on() {
        let md = "Before.\n\n| Step | Time | State |\n| --- | ---: | --- |\n| Parse | 12 ms | done |\n| Draw | | later |\n\nAfter.";
        let laid = text::markdown(md, false, 600., text::Ink::Label);
        // Each word where it stands: at its start, its end and beside it.
        for line in &laid.lines {
            let (said, count) = (feed::line_text(line), feed::line_text(line).chars().count());
            let (y, end) = (line.y + line.height / 2., line.runs.last().map_or(0., |run| run.x + run.width));
            for (x, char) in [(line.x + 0.5, 0), (line.x + end - 0.5, count), (line.x + end + 4., count)] {
                assert_eq!(words_at(&laid, x, y, &[]), (said.clone(), char), "{x} {y}");
            }
        }
        // Past the last cell it is at that one's end, and on an empty one at
        // the end of the one before.
        let row = |words: &str| laid.lines.iter().find(|line| feed::line_text(line) == words).map(|line| (line.x, line.y + 4.)).unwrap();
        assert_eq!(words_at(&laid, 580., row("Parse").1, &[]), ("done".to_owned(), 4));
        assert_eq!(words_at(&laid, row("12 ms").0, row("Draw").1, &[]), ("Draw".to_owned(), 4));
        assert_eq!(words_at(&laid, 0., row("After.").1, &[]), ("After.".to_owned(), 0));
    }

    #[test]
    fn a_press_in_a_cell_of_several_lines_and_in_a_table_moved_sideways_is_in_that_cell() {
        let md = "| Step | What it does |\n| --- | --- |\n| Parse the whole file again | It reads the rows it was told of, one after the other, and keeps those that did not change since the last frame |\n| Draw | done |";
        let laid = text::markdown(md, false, 260., text::Ink::Label);
        let of = |cell: usize| laid.rows[1].cells[cell].clone();
        let ((left, first), (right, second)) = (of(0), of(1));
        assert!(first.len() > 1 && second.len() > first.len(), "{first:?} {second:?}");
        for (x, lines) in [(left, &first), (right, &second)] {
            for line in lines.clone() {
                assert_eq!(place(&laid, 0, x + 1., laid.lines[line].y + 10., &[]).line, line);
            }
        }
        // Under the last line of the shorter one it stays in it.
        let last = laid.lines[second.end - 1].y + 10.;
        assert_eq!(place(&laid, 0, left + 1., last, &[]).line, first.end - 1);
        // A table wider than its room, moved by so much.
        let cells = ["averyveryverylongwordthatisnotbroken"; 4];
        let wide = format!("| {} |\n|{}\n| one | two | three | four |", cells.join(" | "), " --- |".repeat(4));
        let laid = text::markdown(&wide, false, 300., text::Ink::Label);
        assert_eq!(laid.pans.len(), 1);
        let four = laid.lines.iter().find(|line| feed::line_text(line) == "four").unwrap();
        let by = four.x - 40.;
        assert_eq!(words_at(&laid, 40.5, four.y + 4., &[by]), ("four".to_owned(), 0));
        assert_eq!(words_at(&laid, 0.5, four.y + 4., &[0.]), ("one".to_owned(), 0));
    }

    #[test]
    fn a_link_in_a_table_is_pressed_in_whichever_column_it_stands() {
        let md = "| Step | Where | Notes |\n| --- | --- | --- |\n| [Parse](https://a.test/1) | [it reads](https://a.test/2) | [first](https://a.test/3) |\n| Draw | `src/draw.rs` | [second](https://a.test/4) |";
        let link = |laid: &text::Laid, x: f64, y: f64, pans: &[f64]| laid.run_at(x, y, pans).and_then(|run| run.link.clone());
        let laid = text::markdown(md, false, 600., text::Ink::Label);
        let mut found = 0;
        for line in &laid.lines {
            for run in &line.runs {
                let (x, y) = (line.x + run.x + run.width / 2., line.y + line.height / 2.);
                assert_eq!(laid.run_at(x, y, &[]).map(|run| run.text.as_str()), Some(run.text.as_str()));
                assert_eq!(link(&laid, x, y, &[]), run.link);
                found += usize::from(run.link.is_some());
            }
        }
        assert_eq!(found, 4);
        // One a wide table hides past its edge is no link there, and is one
        // where it stands once the table is moved that far.
        let word = "averyveryverylongwordthatisnotbroken";
        let wide = format!("| {word} | {word} | [last](https://a.test/5) |\n| --- | --- | --- |\n| one | two | three |");
        let laid = text::markdown(&wide, false, 260., text::Ink::Label);
        let last = laid.lines.iter().find(|line| feed::line_text(line) == "last").unwrap();
        let (x, y, most) = (last.x + 4., last.y + 4., laid.pans[0].most());
        assert!(x > 260., "{x}");
        assert_eq!(link(&laid, x, y, &[]), None);
        assert_eq!(link(&laid, x - most, y, &[most]).as_deref(), Some("https://a.test/5"));
    }

    #[test]
    fn a_notes_buttons_are_found_where_each_is_and_nowhere_between() {
        let both = [("start".to_owned(), "Start Anyway".to_owned()), ("again".to_owned(), "Run Again".to_owned())];
        let first = note_button_width("Start Anyway");
        assert_eq!(note_button(&both, 4.), Some("start"));
        assert_eq!(note_button(&both, first + NOTE_GAP / 2.), None);
        assert_eq!(note_button(&both, first + NOTE_GAP + 4.), Some("again"));
        assert_eq!(note_button(&both, first + NOTE_GAP + note_button_width("Run Again") + 4.), None);
    }
}
