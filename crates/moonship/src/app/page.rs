//! The pieces every page is built of (0.32): one head, at most one row of
//! tools under it, and notices of one line. Each is laid out by one
//! function and drawn by another from that layout, and the drawing says
//! every part it draws, where, in words, through the page's `say`, so that
//! what is drawn, where a press lands and what the seams read never differ
//! (the rule of `shipping/scene.rs`).
//!
//! A page maps `Part` onto its own spots in one `match`, and passes its
//! seam names the same way: the closure it gives as `say` writes its own
//! ids (`pr merge`, `button Refresh`, …), so the tests' names stay.

use super::{
    card::{Paint, tint},
    glyphs::{BEFORE_A_CUT, Style},
    icons::Icon,
    look::{self, CLOSE_TIP, Kind, State},
    renderer::Align,
    sidebar::Rect,
    theme::{Rgb, Rgba, Theme, scale},
    windows::Each,
};
use std::{
    cell::{Cell, RefCell},
    time::{Duration, Instant},
};

/// A head of one line; of two, its state under its name.
pub const HEAD: f64 = 40.;
pub const HEAD_TWO: f64 = 56.;
/// The row of tools; the list pages' row of tabs.
pub const ROW: f64 = 38.;
pub const TAB_ROW: f64 = 40.;
/// A notice.
pub const NOTICE: f64 = 34.;
/// Between two controls.
pub const GAP: f64 = 8.;
/// Inside a head or a row, at its left and at its right.
pub const LEFT: f64 = 18.;
pub const RIGHT: f64 = 14.;
/// A control in a row of tools and a notice's button are a little lower
/// than the head's.
pub const LOW: f64 = 26.;
/// The room of the line between a row's link and its selects.
const LINK_GAP: f64 = 15.;

/// A part of a head, a row or a notice, the same for every page.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Part {
    /// What is drawn and read, not pressed.
    Tile,
    Name,
    Number,
    Tag,
    /// The `n`th of the state's bits.
    Bit(usize),
    /// A question's or a notice's sentence; the row's quiet words at its end.
    Words,
    End,
    /// The source chip in place of a name ("This Branch ⌄").
    Lead,
    /// A control the page draws itself in room the head keeps for it.
    Slot(usize),
    /// A control the page draws itself at the start of the state's line
    /// (a task's switch).
    Ahead,
    Search,
    Plain(usize),
    Main,
    MainArrow,
    More,
    Close,
    Cancel,
    Go,
    Tab(usize),
    /// The tabs that have no room, behind one "…".
    MoreTabs,
    Select(usize),
    Filters,
    Link,
    NoticeButton(usize),
}

impl Part {
    /// Whether a press on it does something.
    pub fn presses(self) -> bool {
        !matches!(self, Part::Tile | Part::Name | Part::Number | Part::Tag | Part::Bit(_) | Part::Words | Part::End)
    }

    /// A seam name for a page that has none of its own yet.
    pub fn name(self) -> String {
        match self {
            Part::Tile => "tile".into(),
            Part::Name => "name".into(),
            Part::Number => "number".into(),
            Part::Tag => "tag".into(),
            Part::Bit(n) => format!("state-{n}"),
            Part::Words => "words".into(),
            Part::End => "end".into(),
            Part::Lead => "lead".into(),
            Part::Slot(n) => format!("slot-{n}"),
            Part::Ahead => "ahead".into(),
            Part::Search => "search".into(),
            Part::Plain(n) => format!("button-{n}"),
            Part::Main => "main".into(),
            Part::MainArrow => "main-arrow".into(),
            Part::More => "more".into(),
            Part::Close => "close".into(),
            Part::Cancel => "cancel".into(),
            Part::Go => "go".into(),
            Part::Tab(n) => format!("tab-{n}"),
            Part::MoreTabs => "more-tabs".into(),
            Part::Select(n) => format!("select-{n}"),
            Part::Filters => "filters".into(),
            Part::Link => "link".into(),
            Part::NoticeButton(n) => format!("notice-button-{n}"),
        }
    }
}

/// Where the seams are told what is drawn: the part, where, its words.
pub type Say<'s> = dyn FnMut(Part, Rect, &str) + 's;

/// The page's `say` when nothing listens.
pub fn quiet(_: Part, _: Rect, _: &str) {}

/// What was written on in a field after `sent` went from it, where what is
/// in it begins with that.
pub fn after_sent(written: &str, sent: &str) -> Option<String> {
    Some(written.trim_start().strip_prefix(sent.trim())?.trim_start().to_owned())
}

/// Names in a sentence: "orbit", "orbit and atlas", "orbit, atlas and
/// lumen"; of more than three, two and how many more.
pub fn names(all: &[String]) -> String {
    match all {
        [] => String::new(),
        [one] => one.clone(),
        [one, two, rest @ ..] if rest.len() > 1 => format!("{one}, {two} and {} more", rest.len()),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// The projects that `what` is true of, as a page's head says it: "atlas is
/// not on GitHub", "atlas and lumen are not on GitHub". None of no project.
pub fn names_that(all: &[String], is: &str, are: &str) -> Option<String> {
    (!all.is_empty()).then(|| format!("{} {}", names(all), if all.len() == 1 { is } else { are }))
}

/// Which part the pointer is over, which is held down, and which has the
/// keys.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Lit {
    pub hover: Option<Part>,
    pub pressed: Option<Part>,
    pub keys: Option<Part>,
}

impl Lit {
    pub fn hover(hover: Option<Part>) -> Lit {
        Lit { hover, ..Lit::default() }
    }

    fn state(&self, part: Part) -> State {
        State { hover: self.hover == Some(part), pressed: self.pressed == Some(part), off: false, focus: self.keys == Some(part) }
    }
}

/// Where the parts of a piece lie, and what those drawn without words say
/// under the pointer.
#[derive(Clone, Debug, Default)]
pub struct Spots {
    pub parts: Vec<(Part, Rect)>,
    /// A tip with its key in brackets, as the window's tips take it
    /// ("Close (Esc)").
    pub tips: Vec<(Part, String)>,
}

impl Spots {
    pub fn rect(&self, part: Part) -> Option<Rect> {
        self.parts.iter().find(|(at, _)| *at == part).map(|(_, r)| *r)
    }

    /// The part a press at a pixel lands on.
    pub fn at(&self, x: i32, y: i32) -> Option<Part> {
        self.parts.iter().rev().find(|(part, r)| part.presses() && inside(*r, x, y)).map(|(part, _)| *part)
    }

    /// What the part under a pixel says in its tip.
    pub fn tip(&self, x: i32, y: i32) -> Option<String> {
        let part = self.at(x, y)?;
        self.tips.iter().find(|(at, _)| *at == part).map(|(_, tip)| tip.clone())
    }

    /// A part with no room is left out, never laid at no width.
    fn put(&mut self, part: Part, r: Rect) {
        if r.width > 0 && r.height > 0 {
            self.parts.push((part, r));
        }
    }
}

/// What a page's mouse-move gives the window: the tip of a head's, a
/// row's or a notice's part under the pointer.
pub fn tip_at(spots: &Spots, x: i32, y: i32) -> Option<String> {
    spots.tip(x, y)
}

fn inside(r: Rect, x: i32, y: i32) -> bool {
    x >= r.x && x < r.x + r.width && y >= r.y && y < r.y + r.height
}

fn overlaps(a: Rect, b: Rect) -> bool {
    a.x < b.x + b.width && b.x < a.x + a.width && a.y < b.y + b.height && b.y < a.y + a.height
}

fn wide(style: Style, text: &str, scale_: f64) -> i32 {
    (style.wide(text) * scale_).ceil() as i32
}

/// Words cut at their end with an ellipsis where they do not fit `room`
/// pixels; nothing where not even the ellipsis does.
pub fn cut(style: Style, text: &str, room: i32, scale_: f64) -> String {
    if wide(style, text, scale_) <= room {
        return text.to_owned();
    }
    // The longest start that fits with its ellipsis, found by halves: a long
    // text is measured a dozen times, not once for each of its letters.
    let shown = |end: usize| format!("{}…", text[..end].trim_end_matches(BEFORE_A_CUT));
    let ends: Vec<usize> = text.char_indices().map(|(at, _)| at).skip(1).collect();
    let (mut fits, mut over) = (0, ends.len());
    while fits < over {
        let mid = (fits + over).div_ceil(2);
        if wide(style, &shown(ends[mid - 1]), scale_) <= room {
            fits = mid;
        } else {
            over = mid - 1;
        }
    }
    if fits > 0 {
        return shown(ends[fits - 1]);
    }
    if wide(style, "…", scale_) <= room { "…".into() } else { String::new() }
}

/// What a notice or a bit of a head's state is about: given where it is
/// raised, never guessed from its words.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tone {
    #[default]
    Plain,
    Good,
    Warn,
    Bad,
    /// Under way: checks that run, a place in a merge queue. Blue, its
    /// icon a spinner the page turns by giving its step.
    Busy,
}

impl Tone {
    /// The ink of its icon.
    pub fn ink(self, theme: &Theme) -> Rgb {
        match self {
            Tone::Plain => theme.chrome.secondary,
            Tone::Good => theme.status_label("done"),
            Tone::Warn => theme.status_label("blocked"),
            Tone::Bad => theme.status_label("error"),
            Tone::Busy => theme.status_label("working"),
        }
    }

    /// Its icon where the caller gives none.
    pub fn icon(self) -> Icon {
        match self {
            Tone::Plain => Icon::Info,
            Tone::Good => Icon::Complete,
            Tone::Warn => Icon::Warn,
            Tone::Bad => Icon::Problem,
            Tone::Busy => Icon::Spinner(0),
        }
    }

    /// The ground of a notice in a box: faintly its colour, or the
    /// group's.
    pub fn ground(self, theme: &Theme) -> Rgba {
        let alpha = if theme.is_dark() { 0x17 } else { 0x1f };
        match self {
            Tone::Warn => tint(theme.chrome.status[2], alpha),
            Tone::Bad => tint(theme.chrome.status[4], alpha),
            Tone::Plain | Tone::Good | Tone::Busy => theme.over(),
        }
    }
}

/// A bit of a head's state: words, perhaps an icon and a tone; how it may
/// give room when the head narrows.
#[derive(Clone, Copy, Debug, Default)]
pub struct Bit<'a> {
    pub words: &'a str,
    pub icon: Option<Icon>,
    /// Its icon's ink; the words stay in the state's.
    pub tone: Tone,
    /// In the fixed-width face: a branch, a path.
    pub mono: bool,
    /// The head's tail: it goes first when there is no room ("by dev ·
    /// updated 6h ago").
    pub tail: bool,
    /// It may be shortened before what follows it goes (a branch).
    pub short: bool,
}

impl<'a> Bit<'a> {
    pub fn new(words: &'a str) -> Bit<'a> {
        Bit { words, ..Bit::default() }
    }
    pub fn icon(self, icon: Icon, tone: Tone) -> Bit<'a> {
        Bit { icon: Some(icon), tone, ..self }
    }
    pub fn mono(self) -> Bit<'a> {
        Bit { mono: true, ..self }
    }
    pub fn tail(self) -> Bit<'a> {
        Bit { tail: true, ..self }
    }
    pub fn short(self) -> Bit<'a> {
        Bit { short: true, ..self }
    }
}

/// A plain button of a head: words, or an icon alone with its tip.
#[derive(Clone, Copy, Debug, Default)]
pub struct Button<'a> {
    pub words: &'a str,
    pub icon: Option<Icon>,
    /// What it says under the pointer; an icon alone must have one.
    pub tip: &'a str,
    /// Its keys, said in the tip's cap.
    pub key: &'a str,
    pub off: bool,
    /// Bare words, no face until the pointer is on it: a form's Cancel
    /// beside its blue Save.
    pub quiet: bool,
}

impl<'a> Button<'a> {
    pub fn words(words: &'a str) -> Button<'a> {
        Button { words, ..Button::default() }
    }
    pub fn icon(icon: Icon, tip: &'a str) -> Button<'a> {
        Button { icon: Some(icon), tip, ..Button::default() }
    }
}

/// The one blue action of a head.
#[derive(Clone, Copy, Debug, Default)]
pub struct Main<'a> {
    pub words: &'a str,
    pub icon: Option<Icon>,
    /// A chevron at its end offers others of its kind.
    pub arrow: bool,
    /// What the chevron says under the pointer.
    pub arrow_tip: &'a str,
    /// Red, for what destroys or overrides.
    pub danger: bool,
    pub off: bool,
    /// Its keys, after its words in its face and in its tip.
    pub key: &'a str,
}

impl<'a> Main<'a> {
    pub fn new(words: &'a str) -> Main<'a> {
        Main { words, ..Main::default() }
    }
}

/// A search field at a head's right: its hint and key, the room it wants
/// and the least it can do with, in points.
#[derive(Clone, Copy, Debug, Default)]
pub struct Search<'a> {
    pub hint: &'a str,
    /// What is typed is drawn by the page, in `search_inner`.
    pub typed: bool,
    pub key: &'a str,
    pub wide: f64,
    pub least: f64,
}

/// A question asked in the head itself: it stands in for the state and the
/// buttons until it is answered.
#[derive(Clone, Copy, Debug, Default)]
pub struct Question<'a> {
    pub words: &'a str,
    pub cancel: &'a str,
    pub go: &'a str,
    /// Red words and a red Go, for what destroys or overrides.
    pub danger: bool,
}

/// A page's head: at its left the page's name and one line of its state;
/// at its right one blue main action and "…"; × where the page is closed.
#[derive(Clone, Copy, Debug, Default)]
pub struct Head<'a> {
    /// An icon on a tile of its ink, before the name (a pull request's).
    pub tile: Option<(Icon, Rgb)>,
    /// A source chip in place of the name.
    pub lead: Option<&'a str>,
    pub name: &'a str,
    /// "#128", in the name's size and the second ink.
    pub number: Option<&'a str>,
    /// A pill in its ink: "Open", "Draft", "Merged".
    pub tag: Option<(&'a str, Rgb)>,
    /// One line, in the second ink, joined by " · ", no final period.
    pub state: &'a [Bit<'a>],
    /// The state on a second line, under the name.
    pub second: bool,
    /// Room in points at the start of the state's line for a control the
    /// page draws itself (`Part::Ahead`).
    pub ahead: f64,
    /// Room in points for controls the page draws itself, before the
    /// search field.
    pub slots: &'a [f64],
    pub search: Option<Search<'a>>,
    /// At most two named plain buttons, or icons with tips.
    pub plain: &'a [Button<'a>],
    pub main: Option<Main<'a>>,
    pub more: bool,
    /// × (pages in the middle; a tab's own × closes a tab).
    pub close: bool,
    pub question: Option<Question<'a>>,
    /// A line under it.
    pub rule: bool,
    /// The head of one item, or of its form (a task, a pull request): its
    /// name is larger than a page's.
    pub item: bool,
    /// The state stresses what it is about: a bit with a tone (not Plain)
    /// has its words in the label's ink, and the tail is in the third (a
    /// pull request's).
    pub stress: bool,
    /// A question of a head of two lines stands under the name, in the
    /// state's place and size, red where it is a danger; "…" stays beside
    /// its answers. With no words the state stays (a pull request's).
    pub under: bool,
    /// An icon before the lead, which then stands bare, in the name's
    /// size, with a chevron after it, pressed as one (a diff's source).
    pub lead_icon: Option<Icon>,
    /// Lines added and removed, after the state: "+32" in the good ink,
    /// "−10" in the bad, each where it is not nought (a diff's).
    pub counts: Option<(usize, usize)>,
    /// What it leaves free at its start and at its end, in pixels: the
    /// window's own buttons stand there (a page's in the window's middle).
    pub clear: (i32, i32),
}

impl Head<'_> {
    /// How high it is, in points.
    pub fn high(&self) -> f64 {
        if self.second { HEAD_TWO } else { HEAD }
    }

    /// The style of its name.
    pub fn name_style(&self) -> Style {
        if self.item { Style::Dialog } else { Style::Headline }
    }
}

/// Where a head's parts lie.
#[derive(Clone, Debug, Default)]
pub struct HeadLaid {
    pub rect: Rect,
    pub spots: Spots,
    /// What has no room and belongs under "…": `Plain`, `Slot` and
    /// `Search`. "…" is shown when anything is here, asked for or not.
    pub folded: Vec<Part>,
    /// The words shown, as cut.
    words: Vec<(Part, String)>,
    /// Which button each part is that takes a press.
    buttons: Buttons,
}

impl HeadLaid {
    /// The words a part shows, as cut to its room.
    pub fn shown(&self, part: Part) -> Option<&str> {
        self.words.iter().find(|(at, _)| *at == part).map(|(_, words)| words.as_str())
    }

    /// Whether the button at a pixel is not the one seen there: what was
    /// heard since the last frame brought it, and only the next one shows
    /// it. A press there was meant for what is on the screen, so it does
    /// nothing. Every page asks this before it takes a press on its head,
    /// of the head as it finds the button in it.
    pub fn unseen(&self, x: f64, y: f64) -> bool {
        let (x, y) = (x as i32, y as i32);
        let Some(here) = button_at(&self.buttons, x, y) else { return false };
        let frame = FRAME.get();
        let unseen = DRAWN.with(|drawn| {
            let drawn = drawn.borrow();
            let mut there = drawn.iter().filter(|head| head.frame == frame && overlaps(head.head, self.rect)).peekable();
            // Where no head was, a page has only just opened.
            there.peek().is_some() && !there.any(|head| head.buttons.last().and_then(|(_, seen)| button_at(seen, x, y)) == Some(here))
        });
        if unseen {
            MISSED.set(true);
        }
        unseen
    }
}

/// Where what is typed goes in a head's search field.
pub fn search_inner(r: Rect, scale_: f64) -> Rect {
    let px = |n: f64| (n * scale_).round() as i32;
    Rect { x: r.x + px(30.), width: (r.width - px(38.)).max(0), ..r }
}

fn button_of(b: &Button<'_>, ctl: i32, scale_: f64) -> i32 {
    if b.words.is_empty() { ctl } else { look::button_wide(b.words, b.icon.is_some(), scale_) }
}

fn with_key(words: &str, key: &str) -> String {
    if key.is_empty() { words.to_owned() } else { format!("{words} ({key})") }
}

/// The state's bits, laid from `x` in `room` pixels on `line`: the tail
/// goes first, also where it is all there is, then what may be short is
/// shortened as long as it still says something, then the last of what
/// follows it goes; what is left is cut at its end. The first bit, no tail,
/// always shows as much as it can.
fn lay_bits(bits: &[Bit<'_>], line: Rect, room: i32, style: Style, scale_: f64) -> Vec<(usize, Rect, String)> {
    let px = |n: f64| (n * scale_).round() as i32;
    let sep = wide(style, " · ", scale_);
    let icon_w = px(14. + 5.);
    let style_of = |b: &Bit<'_>| if b.mono { Style::Mono } else { style };
    let mut widths: Vec<i32> = bits.iter().map(|b| wide(style_of(b), b.words, scale_) + if b.icon.is_some() { icon_w } else { 0 }).collect();
    let mut kept: Vec<bool> = vec![true; bits.len()];
    let total = |widths: &[i32], kept: &[bool]| widths.iter().zip(kept).filter(|(_, k)| **k).map(|(w, _)| w + sep).sum::<i32>() - sep;
    // The tail, from its end.
    for i in (0..bits.len()).rev() {
        if total(&widths, &kept) <= room {
            break;
        }
        if bits[i].tail {
            kept[i] = false;
        }
    }
    let shortened = |mut widths: Vec<i32>, kept: &[bool], least: i32| {
        for (i, b) in bits.iter().enumerate() {
            let over = total(&widths, kept) - room;
            if over > 0 && kept[i] && b.short {
                widths[i] = (widths[i] - over).max(least.min(widths[i]));
            }
        }
        widths
    };
    // The bits after it, from the last and all but the first of them, before
    // it is shortened to no more than its icon and a letter or two.
    while bits.iter().zip(&kept).any(|(b, kept)| *kept && b.short) && total(&shortened(widths.clone(), &kept, px(120.)), &kept) > room {
        let Some(last) = (2..bits.len()).rev().find(|i| kept[*i]) else { break };
        kept[last] = false;
    }
    widths = shortened(widths, &kept, px(120.));
    widths = shortened(widths, &kept, px(40.));
    let mut x = line.x;
    let end = line.x + room;
    let mut laid = Vec::new();
    for (i, b) in bits.iter().enumerate() {
        if !kept[i] {
            continue;
        }
        if !laid.is_empty() {
            x += sep;
        }
        let left = end - x;
        if left < px(24.) && !laid.is_empty() {
            break;
        }
        let w = widths[i].min(left.max(0));
        let words_room = w - if b.icon.is_some() { icon_w } else { 0 };
        laid.push((i, Rect { x, width: w, ..line }, cut(style_of(b), b.words, words_room, scale_)));
        x += w;
    }
    laid
}

/// Lays a head out in `r`, as high as `Head::high`.
pub fn head_at(r: Rect, h: &Head<'_>, scale_: f64) -> HeadLaid {
    let px = |n: f64| (n * scale_).round() as i32;
    let (gap, ctl) = (px(GAP), px(scale::CONTROL_HIGH));
    // Two lines: the name's 20 high, the state's 16 under it. An item's
    // stand further apart, and its controls in the name's line, as the
    // item's own words begin under its state.
    let (between, item_two) = if h.item { (29., h.second) } else { (23., false) };
    let top = r.y + (r.height - px(between + 16.)) / 2;
    let mid = if item_two { top + px(10.) } else { r.y + r.height / 2 };
    let at = |x: i32, width: i32| Rect { x, y: mid - ctl / 2, width, height: ctl };
    let left = r.x + px(LEFT) + h.clear.0;
    let mut right = r.x + r.width - px(RIGHT) - h.clear.1;
    let mut laid = HeadLaid { rect: r, ..HeadLaid::default() };
    if h.close {
        right -= ctl;
        laid.spots.put(Part::Close, at(right, ctl));
        laid.spots.tips.push((Part::Close, CLOSE_TIP.into()));
        right -= gap;
    }
    // The name's least room, with its number and tag, and the state's on
    // the same line: plain buttons fold before the name is cut.
    let named = h.lead.map_or_else(|| wide(h.name_style(), h.name, scale_), |lead| lead_wide(h, lead, scale_));
    let tagged = h.number.map_or(0, |n| wide(Style::Task, n, scale_) + px(10.)) + h.tag.map_or(0, |(t, _)| wide(Style::Count, t, scale_) + px(16. + 10.));
    let mut floor = left + if h.tile.is_some() { px(28. + 10.) } else { 0 } + named.min(px(200.)) + tagged;
    // A question beside the name, or a state after it, keeps some room.
    let beside = h.question.is_some() && !h.under || !h.second && !h.state.is_empty();
    if beside {
        floor += px(10. + 60.);
    }
    if let Some(q) = &h.question {
        let kind_w = |words: &str| look::button_wide(words, false, scale_);
        let (go_w, cancel_w) = (kind_w(q.go), kind_w(q.cancel));
        // Under the name, the question leaves "…" where it was, where its
        // answers leave room for it.
        if h.under && h.more && right - ctl - gap - go_w - gap - cancel_w - gap >= floor {
            right -= ctl;
            laid.spots.put(Part::More, at(right, ctl));
            laid.spots.tips.push((Part::More, "More".into()));
            right -= gap;
        }
        right -= go_w;
        laid.spots.put(Part::Go, at(right, go_w));
        right -= gap;
        right -= cancel_w;
        laid.spots.put(Part::Cancel, at(right, cancel_w));
        right -= gap;
    } else {
        // What wants room at the right, and what gives it up first.
        let mut main_w = h.main.map_or(0, |m| look::keyed_wide(m.words, m.icon.is_some(), m.key, scale_) + if m.arrow { ctl } else { 0 });
        let plain_w: Vec<i32> = h.plain.iter().map(|b| button_of(b, ctl, scale_)).collect();
        let slot_w: Vec<i32> = h.slots.iter().map(|&w| px(w)).collect();
        let mut search_w = h.search.map_or(0, |s| px(s.wide));
        let mut plain_on = vec![true; plain_w.len()];
        let mut slot_on = vec![true; slot_w.len()];
        let mut more = h.more;
        let budget = right - floor;
        let need = |more: bool, plain_on: &[bool], slot_on: &[bool], search_w: i32| {
            let some = |w: &[i32], on: &[bool]| w.iter().zip(on).filter(|(_, on)| **on).map(|(w, _)| w + gap).sum::<i32>();
            (if more { ctl + gap } else { 0 }) + if main_w > 0 { main_w + gap } else { 0 } + some(&plain_w, plain_on) + some(&slot_w, slot_on) + if search_w > 0 { search_w + gap } else { 0 }
        };
        loop {
            if need(more, &plain_on, &slot_on, search_w) <= budget {
                break;
            }
            // Plain buttons first, the first of them first; then the
            // page's own controls, the last first; then the search field
            // narrows, then it goes too.
            if let Some(i) = plain_on.iter().position(|on| *on) {
                plain_on[i] = false;
                laid.folded.push(Part::Plain(i));
            } else if let Some(i) = slot_on.iter().rposition(|on| *on) {
                slot_on[i] = false;
                laid.folded.push(Part::Slot(i));
            } else if let Some(s) = h.search.filter(|s| search_w > px(s.least)) {
                let over = need(more, &plain_on, &slot_on, search_w) - budget;
                search_w = (search_w - over).max(px(s.least));
            } else if search_w > 0 {
                search_w = 0;
                laid.folded.push(Part::Search);
            } else {
                break;
            }
            more = true;
        }
        // Where nothing else can give, the main action's words are cut.
        let over = need(more, &plain_on, &slot_on, search_w) - budget;
        if let Some(m) = h.main.filter(|_| over > 0) {
            main_w = (main_w - over).max(px(72.) + if m.arrow { ctl } else { 0 });
        }
        if more {
            right -= ctl;
            laid.spots.put(Part::More, at(right, ctl));
            laid.spots.tips.push((Part::More, "More".into()));
            right -= gap;
        }
        if let Some(m) = &h.main {
            right -= main_w;
            let whole = at(right, main_w);
            if m.arrow {
                laid.spots.put(Part::Main, Rect { width: main_w - ctl, ..whole });
                laid.spots.put(Part::MainArrow, Rect { x: whole.x + main_w - ctl, width: ctl, ..whole });
                laid.spots.tips.push((Part::MainArrow, if m.arrow_tip.is_empty() { "Other Ways".into() } else { m.arrow_tip.into() }));
            } else {
                laid.spots.put(Part::Main, whole);
            }
            if !m.key.is_empty() {
                laid.spots.tips.push((Part::Main, with_key(m.words, m.key)));
            }
            right -= gap;
        }
        for (i, b) in h.plain.iter().enumerate().rev() {
            if !plain_on[i] {
                continue;
            }
            right -= plain_w[i];
            laid.spots.put(Part::Plain(i), at(right, plain_w[i]));
            debug_assert!(!b.words.is_empty() || !b.tip.is_empty(), "an icon alone needs a tip");
            if !b.tip.is_empty() || !b.key.is_empty() {
                let tip = if b.tip.is_empty() { b.words } else { b.tip };
                laid.spots.tips.push((Part::Plain(i), with_key(tip, b.key)));
            }
            right -= gap;
        }
        if let Some(s) = h.search.filter(|_| search_w > 0) {
            right -= search_w;
            laid.spots.put(Part::Search, at(right, search_w));
            laid.words.push((Part::Search, s.hint.into()));
            right -= gap;
        }
        for (i, w) in slot_w.iter().enumerate().rev() {
            if slot_on[i] {
                right -= w;
                laid.spots.put(Part::Slot(i), at(right, *w));
                right -= gap;
            }
        }
    }
    // The left: what is cut before any control.
    let limit = (right + gap - px(12.)).max(left);
    let (line1, line2) = if h.second {
        (Rect { x: left, y: top, width: 0, height: px(20.) }, Some(Rect { x: left, y: top + px(between), width: 0, height: px(16.) }))
    } else {
        (Rect { x: left, y: r.y, width: 0, height: r.height }, None)
    };
    let mut x = left;
    if h.tile.is_some() && limit - x >= px(28.) {
        let side = px(28.);
        // Beside both lines.
        laid.spots.put(Part::Tile, Rect { x, y: r.y + (r.height - side) / 2, width: side, height: side });
        x += side + px(10.);
    }
    let line2 = line2.map(|line| Rect { x, ..line });
    if let Some(lead) = h.lead {
        let w = lead_wide(h, lead, scale_).min(limit - x).max(0);
        laid.spots.put(Part::Lead, Rect { x, y: line1.y + line1.height / 2 - ctl / 2, width: w, height: ctl });
        let (style, inner) = if h.lead_icon.is_some() { (Style::Headline, BARE_LEAD) } else { (Style::Quiet, 11. + 8. + 12. + 8.) };
        laid.words.push((Part::Lead, cut(style, lead, w - px(inner), scale_)));
        x += w + px(10.);
    }
    let number_w = h.number.map_or(0, |n| wide(Style::Task, n, scale_) + px(10.));
    let tag_w = h.tag.map_or(0, |(t, _)| wide(Style::Count, t, scale_) + px(16. + 10.));
    let after = if beside { px(10. + 60.) } else { 0 };
    let room = (limit - x - number_w - tag_w - after).max(px(40.)).min((limit - x).max(0));
    if !h.name.is_empty() && room >= px(24.) {
        let w = wide(h.name_style(), h.name, scale_).min(room);
        laid.spots.put(Part::Name, Rect { x, width: w, ..line1 });
        laid.words.push((Part::Name, cut(h.name_style(), h.name, w, scale_)));
        x += w + px(10.);
    }
    if let Some(n) = h.number.filter(|_| x + number_w - px(10.) <= limit) {
        let w = number_w - px(10.);
        laid.spots.put(Part::Number, Rect { x, width: w, ..line1 });
        laid.words.push((Part::Number, n.into()));
        x += number_w;
    }
    if let Some((t, _)) = h.tag.filter(|_| x + tag_w - px(10.) <= limit) {
        let w = tag_w - px(10.);
        let high = px(20.);
        laid.spots.put(Part::Tag, Rect { x, y: line1.y + (line1.height - high) / 2, width: w, height: high });
        laid.words.push((Part::Tag, t.into()));
        x += tag_w;
    }
    let (mut state_line, style) = match line2 {
        Some(line) => (line, Style::Message),
        None => (Rect { x, ..line1 }, Style::Quiet),
    };
    // A question in a head of two lines stands before its answers, in
    // their line, after the name; the state stays under the name, as it
    // still holds until the question is answered.
    let mut limit = limit;
    if let Some(q) = h.question.as_ref().filter(|_| h.second && !h.under) {
        let w = wide(Style::Quiet, q.words, scale_).min((limit - x).max(0));
        laid.spots.put(Part::Words, Rect { x: limit - w, width: w, ..at(0, 0) });
        laid.words.push((Part::Words, cut(Style::Quiet, q.words, w, scale_)));
        // A page's state under the name stops before them.
        limit -= w + gap;
    }
    // An item's controls, and its question, stand in its name's line: its
    // state runs on under them.
    if item_two {
        limit = r.x + r.width - px(RIGHT) - h.clear.1;
    }
    if h.ahead > 0. && limit - state_line.x >= px(h.ahead) {
        let high = px(20.);
        laid.spots.put(Part::Ahead, Rect { x: state_line.x, y: state_line.y + (state_line.height - high) / 2, width: px(h.ahead), height: high });
        state_line.x += px(h.ahead + GAP);
    }
    let room = limit - state_line.x;
    // In one line the question stands in for the state; under the name
    // too, where it has words.
    if let Some(q) = h.question.as_ref().filter(|q| !h.second || h.under && !q.words.is_empty()) {
        let w = wide(style, q.words, scale_).min(room.max(0));
        laid.spots.put(Part::Words, Rect { width: w, ..state_line });
        laid.words.push((Part::Words, cut(style, q.words, w, scale_)));
    } else if room > 0 {
        let bits = lay_bits(h.state, state_line, room, style, scale_);
        let mut end = state_line.x;
        for (i, at, words) in bits {
            end = at.x + at.width;
            laid.spots.put(Part::Bit(i), at);
            laid.words.push((Part::Bit(i), words));
        }
        // The lines added and removed, after the state where they fit.
        if let Some(counts) = h.counts.map(|(plus, minus)| counts_words(plus, minus)).filter(|words| !words.is_empty()) {
            let sep = if end > state_line.x { wide(style, " · ", scale_) } else { 0 };
            let w = wide(style, &counts, scale_) + 1;
            if end + sep + w <= limit {
                laid.spots.put(Part::End, Rect { x: end + sep, width: w, ..state_line });
                laid.words.push((Part::End, counts));
            }
        }
    }
    laid.buttons = laid.spots.parts.iter().filter(|(part, _)| part.presses()).map(|&(part, at)| (at, button_name(part, h))).collect();
    if FOR.get() == For::Telling {
        keep(r, laid.buttons.clone(), Instant::now());
    }
    laid
}

/// The room a bare lead keeps beside its words: its icon and the gap after
/// it, the gap before its chevron, the chevron and a little after it.
const BARE_LEAD: f64 = 15. + 10. + 10. + 11. + 8.;

/// How wide a head's lead is: a chip, or bare in the name's size.
fn lead_wide(h: &Head<'_>, lead: &str, scale_: f64) -> i32 {
    match h.lead_icon {
        Some(_) => wide(Style::Headline, lead, scale_) + (BARE_LEAD * scale_).round() as i32,
        None => look::select_wide(lead, scale_),
    }
}

/// "+32 −10": the lines added and removed, each where it is not nought.
fn counts_words(plus: usize, minus: usize) -> String {
    let mut words = Vec::new();
    if plus > 0 {
        words.push(format!("+{plus}"));
    }
    if minus > 0 {
        words.push(format!("−{minus}"));
    }
    words.join(" ")
}

/// How long after another button came to a place of a head a press there is
/// still one meant for the button before it: a hand does not turn back
/// sooner.
pub const SETTLE: Duration = Duration::from_millis(350);

/// The buttons of a head: where, and which.
type Buttons = Vec<(Rect, String)>;

/// Which of them a press at a pixel meets.
fn button_at(buttons: &Buttons, x: i32, y: i32) -> Option<&str> {
    buttons.iter().rev().find(|(r, _)| inside(*r, x, y)).map(|(_, name)| name.as_str())
}

/// A head on the screen: the frame it was drawn in last, and its buttons,
/// with those that stood there before them a moment ago and when each came.
struct Drawn {
    head: Rect,
    frame: u64,
    buttons: Vec<(Instant, Buttons)>,
}

/// The frames the window drew, and the heads of the last.
static FRAME: Each<Cell<u64>> = Each::new();
static DRAWN: Each<RefCell<Vec<Drawn>>> = Each::new();

/// What the heads are laid out for just now.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum For {
    /// To find what an event is for, or how something fits.
    #[default]
    Finding,
    Screen,
    Telling,
}
static FOR: Each<Cell<For>> = Each::new();

/// Whether a press met a button nobody saw yet.
static MISSED: Each<Cell<bool>> = Each::new();

/// Draws a frame: the heads drawn meanwhile are those on the screen.
pub fn on_screen(draw: impl FnOnce()) {
    FOR.set(For::Screen);
    draw();
    FOR.set(For::Finding);
}

/// The window draws anew: a head it does not draw this time is gone.
pub fn new_frame() {
    let frame = FRAME.with(|f| f.replace(f.get() + 1));
    DRAWN.with(|drawn| drawn.borrow_mut().retain(|head| head.frame >= frame));
}

/// Tells the window's tests what is on the screen: they see it as it is
/// told, and press on that.
pub fn told<T>(tell: impl FnOnce() -> T) -> T {
    DRAWN.with(|drawn| drawn.borrow_mut().clear());
    FOR.set(For::Telling);
    let told = tell();
    FOR.set(For::Finding);
    // A head can be laid out some times until its words fit: the last one is
    // what is told.
    DRAWN.with(|drawn| drawn.borrow_mut().iter_mut().for_each(|head| drop(head.buttons.drain(..head.buttons.len() - 1))));
    told
}

/// Whether the last press did nothing, as it met a button nobody saw yet.
pub fn missed() -> bool {
    MISSED.with(|missed| missed.replace(false))
}

/// Which button a part is, wherever in the head it stands: by its words,
/// but for what they count.
fn button_name(part: Part, h: &Head<'_>) -> String {
    let named = |words: &str| words.chars().filter(|c| !c.is_ascii_digit()).collect();
    match part {
        Part::Plain(at) => h.plain.get(at).map_or_else(String::new, |b| named(if b.words.is_empty() { b.tip } else { b.words })),
        Part::Main => h.main.map_or_else(String::new, |m| named(m.words)),
        // An answer is another button than the one that asked in its words.
        Part::Cancel | Part::Go => h.question.map_or_else(String::new, |q| format!("{} {}", part.name(), if part == Part::Go { q.go } else { q.cancel })),
        part => part.name(),
    }
}

/// Keeps which buttons a head shows, as it is drawn.
fn keep(head: Rect, buttons: Buttons, now: Instant) {
    let frame = FRAME.with(Cell::get);
    DRAWN.with(|drawn| {
        let mut drawn = drawn.borrow_mut();
        let Some(kept) = drawn.iter_mut().find(|kept| kept.head == head) else {
            drawn.push(Drawn { head, frame, buttons: vec![(now, buttons)] });
            return;
        };
        kept.frame = frame;
        if kept.buttons.last().is_none_or(|(_, last)| *last != buttons) {
            kept.buttons.push((now, buttons));
        }
        let old = kept.buttons.iter().skip(1).take_while(|(came, _)| now.saturating_duration_since(*came) >= SETTLE).count();
        kept.buttons.drain(..old);
    });
}

/// Whether another button has only just come to this place of a head, as one
/// beside it came or went: a press there was meant for the one before, and
/// does nothing.
pub fn just_came(x: f64, y: f64) -> bool {
    came_by(x as i32, y as i32, Instant::now())
}

fn came_by(x: i32, y: i32, now: Instant) -> bool {
    DRAWN.with(|drawn| {
        drawn.borrow().iter().any(|head| {
            let Some(here) = head.buttons.last().and_then(|(_, last)| button_at(last, x, y)) else { return false };
            head.buttons.windows(2).any(|pair| now.saturating_duration_since(pair[1].0) < SETTLE && button_at(&pair[0].1, x, y).is_some_and(|before| before != here))
        })
    })
}

/// Draws a head as `head_at` laid it out, and says each part.
pub fn head(p: &mut Paint<'_, '_>, laid: &HeadLaid, h: &Head<'_>, lit: Lit, theme: &Theme, say: &mut Say<'_>) {
    let c = &theme.chrome;
    let r = laid.rect;
    if FOR.get() == For::Screen {
        keep(r, laid.buttons.clone(), Instant::now());
    }
    if h.rule {
        p.fill(Rect { y: r.y + r.height - p.px(1.).max(1), height: p.px(1.).max(1), ..r }, 0., theme.edge());
    }
    let shown = |part: Part| laid.shown(part).unwrap_or("");
    let state_style = if h.second { Style::Message } else { Style::Quiet };
    for &(part, at) in &laid.spots.parts {
        match part {
            Part::Tile => {
                if let Some((icon, ink)) = h.tile {
                    p.fill(at, 8., tint(ink, 0x26));
                    p.sized(at, icon, 15., ink);
                    say(part, at, "");
                }
            }
            Part::Lead => {
                match h.lead_icon {
                    // Bare: its icon, its words in the name's size, a
                    // chevron; a faint ground under the pointer.
                    Some(icon) => {
                        let state = lit.state(part).opened(at);
                        if state.hover || state.pressed {
                            p.fill(Rect { x: at.x - p.px(6.), width: at.width + p.px(6.) - p.px(4.), ..at }, scale::CONTROL, theme.over());
                        }
                        p.sized(Rect { x: at.x, width: p.px(15.), ..at }, icon, 15., c.secondary);
                        let words = shown(part);
                        let words_w = wide(Style::Headline, words, p.scale);
                        let x = at.x + p.px(15. + 10.);
                        p.text(Rect { x, width: words_w + 1, ..at }, words, Style::Headline, Align::Start, c.label);
                        p.sized(Rect { x: x + words_w + p.px(10.), width: p.px(11.), ..at }, Icon::Down, 11., c.secondary);
                    }
                    None => look::select(p, at, shown(part), lit.state(part), theme),
                }
                say(part, at, h.lead.unwrap_or(""));
            }
            Part::Name => {
                p.text(at, shown(part), h.name_style(), Align::Start, c.label);
                say(part, at, h.name);
            }
            Part::Number => {
                p.text(Rect { width: at.width + 1, ..at }, shown(part), Style::Task, Align::Start, c.secondary);
                say(part, at, shown(part));
            }
            Part::Tag => {
                if let Some((words, ink)) = h.tag {
                    p.fill(at, 10., tint(ink, 0x29));
                    p.text(at, words, Style::Count, Align::Center, ink);
                    say(part, at, words);
                }
            }
            Part::Bit(i) => {
                let Some(b) = h.state.get(i) else { continue };
                let mut x = at.x;
                if laid.spots.parts.iter().any(|(other, o)| matches!(other, Part::Bit(j) if *j < i) && o.y == at.y) {
                    let sep = wide(state_style, " · ", p.scale);
                    p.text(Rect { x: at.x - sep, width: sep, ..at }, "·", state_style, Align::Center, c.tertiary);
                }
                if let Some(icon) = b.icon {
                    p.sized(Rect { x, width: p.px(14.), ..at }, icon, 13., b.tone.ink(theme));
                    x += p.px(14. + 5.);
                }
                let style = if b.mono { Style::Mono } else { state_style };
                // Stressed, what the state is about stands out and its
                // tail steps back.
                let ink = match (h.stress, b.tone, b.tail) {
                    (true, Tone::Good | Tone::Warn | Tone::Bad | Tone::Busy, _) => c.label,
                    (true, _, true) => c.tertiary,
                    _ => c.secondary,
                };
                p.text(Rect { x, width: at.x + at.width - x + 1, ..at }, shown(part), style, Align::Start, ink);
                say(part, at, b.words);
            }
            Part::Words => {
                if let Some(q) = &h.question {
                    // Red where it stands in for the state; beside the
                    // name, the red answer says it, and the words are the
                    // state's ink.
                    let ink = if h.second && !h.under { c.secondary } else if q.danger { theme.danger() } else { c.label };
                    let style = if h.under { state_style } else { Style::Quiet };
                    p.text(Rect { width: at.width + 1, ..at }, shown(part), style, Align::Start, ink);
                    say(part, at, q.words);
                }
            }
            Part::End => {
                // The lines added and removed, after a "·".
                let Some((plus, minus)) = h.counts else { continue };
                if laid.spots.parts.iter().any(|(other, _)| matches!(other, Part::Bit(_))) {
                    let sep = wide(state_style, " · ", p.scale);
                    p.text(Rect { x: at.x - sep, width: sep, ..at }, "·", state_style, Align::Center, c.tertiary);
                }
                let mut x = at.x;
                for (n, sign, ink) in [(plus, "+", c.status[3]), (minus, "−", c.status[4])] {
                    if n == 0 {
                        continue;
                    }
                    let words = format!("{sign}{n}");
                    let w = wide(state_style, &words, p.scale);
                    p.text(Rect { x, width: w + 1, ..at }, &words, state_style, Align::Start, ink);
                    x += w + wide(state_style, " ", p.scale);
                }
                say(part, at, shown(part));
            }
            Part::Slot(_) | Part::Ahead => say(part, at, ""),
            Part::Search => {
                if let Some(s) = &h.search {
                    look::search(p, at, s.hint, s.typed, s.key, lit.state(part), theme);
                    say(part, at, s.hint);
                }
            }
            Part::Plain(i) => {
                let Some(b) = h.plain.get(i) else { continue };
                let state = lit.state(part).off(b.off);
                if b.words.is_empty() {
                    look::button(p, at, "", None, Kind::Quiet, state, theme);
                    if let Some(icon) = b.icon {
                        p.sized(at, icon, 15., if state.hover { c.label } else { c.secondary });
                    }
                } else {
                    look::button(p, at, b.words, b.icon, if b.quiet { Kind::Quiet } else { Kind::Plain }, state, theme);
                }
                say(part, at, if b.words.is_empty() { b.tip } else { b.words });
            }
            Part::Main => {
                let Some(m) = &h.main else { continue };
                let kind = if m.danger { Kind::DangerMain } else { Kind::Main };
                let over = lit.hover == Some(Part::Main) || lit.hover == Some(Part::MainArrow);
                let state = State { hover: over, ..lit.state(part) }.off(m.off);
                match laid.spots.rect(Part::MainArrow) {
                    Some(arrow) => look::split(p, Rect { width: arrow.x + arrow.width - at.x, ..at }, arrow.width, m.words, kind, state, theme),
                    // Cut to its room: its keys go first, then its icon,
                    // then the words' end, so they never run past the face.
                    None if look::button_wide(m.words, m.icon.is_some(), p.scale) > at.width => {
                        let words = cut(Style::Heading, m.words, at.width - p.px(22.), p.scale);
                        look::button(p, at, &words, None, kind, state, theme);
                    }
                    None => look::keyed(p, at, m.words, m.icon, m.key, kind, state, theme),
                }
                say(part, at, m.words);
            }
            Part::MainArrow => say(part, at, ""),
            Part::More => {
                let state = lit.state(part).opened(at);
                look::button(p, at, "", None, Kind::Quiet, state, theme);
                p.sized(at, Icon::More, 16., if state.hover { c.label } else { c.secondary });
                say(part, at, "");
            }
            Part::Close => {
                look::cross(p, at, lit.hover == Some(part), theme);
                say(part, at, "");
            }
            Part::Cancel | Part::Go => {
                let Some(q) = &h.question else { continue };
                let (words, kind) = match part {
                    // Bare: the answer beside it is the one filled.
                    Part::Cancel => (q.cancel, Kind::Quiet),
                    _ => (q.go, if q.danger { Kind::DangerMain } else { Kind::Main }),
                };
                look::button(p, at, words, None, kind, lit.state(part), theme);
                say(part, at, words);
            }
            _ => {}
        }
    }
}

/// The tip of a head's part under a pixel.
pub fn head_tip(laid: &HeadLaid, x: i32, y: i32) -> Option<String> {
    laid.spots.tip(x, y)
}

/// A tab of a row: its words and a count after them, red where it counts
/// what failed.
#[derive(Clone, Copy, Debug, Default)]
pub struct Tab<'a> {
    pub words: &'a str,
    pub count: Option<u32>,
    pub bad: bool,
}

/// A select of a row; a set one has a blue edge.
#[derive(Clone, Copy, Debug, Default)]
pub struct Select<'a> {
    pub words: &'a str,
    pub set: bool,
}

/// The row of tools under a head: tabs at the left; selects, a link and
/// quiet words at the right.
#[derive(Clone, Copy, Debug, Default)]
pub struct Row<'a> {
    pub tabs: &'a [Tab<'a>],
    pub chosen: Option<usize>,
    pub selects: &'a [Select<'a>],
    /// "Save This View", shown only while a select is set.
    pub link: Option<&'a str>,
    /// Quiet words at the right end ("Reading atlas…").
    pub end: Option<&'a str>,
    /// Room in points, where the link stands, for a control the page
    /// draws itself while it is in use (the name of a view being kept,
    /// with its Save and Cancel): the link gives it its place, and it
    /// never folds.
    pub slot: f64,
}

/// Where a row's parts lie.
#[derive(Clone, Debug, Default)]
pub struct RowLaid {
    pub rect: Rect,
    pub spots: Spots,
    /// The selects with no room of their own: they are in "Filters".
    pub folded: Vec<usize>,
    /// The tabs with no room: they are behind "…".
    pub tabs_folded: Vec<usize>,
    /// The link had no room; "Filters" offers it.
    pub link_folded: bool,
}

fn tab_wide(tab: &Tab<'_>, scale_: f64) -> i32 {
    let px = |n: f64| (n * scale_).round() as i32;
    wide(Style::Title, tab.words, scale_) + tab.count.map_or(0, |n| px(6.) + count_wide(n, scale_))
}

fn count_wide(n: u32, scale_: f64) -> i32 {
    wide(Style::Count, &n.to_string(), scale_) + (12. * scale_).round() as i32
}

/// Lays a row out in `r` (`ROW` or `TAB_ROW` high). Selects that do not
/// fit fold, from the last, into one "Filters" select; then tabs, from
/// the last, behind "…"; nothing vanishes.
pub fn row_at(r: Rect, row: &Row<'_>, scale_: f64) -> RowLaid {
    let px = |n: f64| (n * scale_).round() as i32;
    let (gap, tab_gap, high) = (px(GAP), px(18.), px(LOW));
    let mid = r.y + r.height / 2;
    let at = |x: i32, width: i32| Rect { x, y: mid - high / 2, width, height: high };
    let left = r.x + px(LEFT);
    let mut right = r.x + r.width - px(RIGHT);
    let mut laid = RowLaid { rect: r, ..RowLaid::default() };
    if let Some(end) = row.end {
        let w = wide(Style::Message, end, scale_) + 1;
        right -= w;
        laid.spots.put(Part::End, Rect { x: right, width: w, ..r });
        right -= px(12.);
    }
    let tab_w: Vec<i32> = row.tabs.iter().map(|t| tab_wide(t, scale_)).collect();
    let tabs_need = |on: &[bool], more: bool| tab_w.iter().zip(on).filter(|(_, on)| **on).map(|(w, _)| w + tab_gap).sum::<i32>() + if more { px(scale::CONTROL_HIGH) + tab_gap } else { 0 };
    let select_w: Vec<i32> = row.selects.iter().map(|s| look::select_wide(s.words, scale_)).collect();
    let filters_w = look::select_wide("Filters", scale_);
    let link_w = row.link.map_or(0, |l| wide(Style::Title, l, scale_) + px(8.));
    // A line stands between the link and the selects, `LINK_GAP` beyond
    // the row's gap.
    let link_room = link_w + px(LINK_GAP);
    let slot_w = if row.slot > 0. { px(row.slot) } else { 0 };
    let mut tab_on = vec![true; row.tabs.len()];
    let mut kept = row.selects.len();
    let mut link = row.link.is_some() && slot_w == 0;
    let selects_need = |kept: usize, link: bool| {
        select_w[..kept].iter().map(|w| w + gap).sum::<i32>()
            + if kept < select_w.len() { filters_w + gap } else { 0 }
            + if link { link_room + gap } else { 0 }
            + if slot_w > 0 { slot_w + gap } else { 0 }
    };
    let room = right - left;
    loop {
        let more = tab_on.iter().any(|on| !on);
        if tabs_need(&tab_on, more) + selects_need(kept, link) <= room + tab_gap {
            break;
        }
        if link {
            link = false;
            laid.link_folded = true;
        } else if kept > 0 {
            kept -= 1;
        } else if let Some(i) = (0..row.tabs.len()).rev().find(|&i| tab_on[i] && Some(i) != row.chosen && tab_on.iter().filter(|on| **on).count() > 1) {
            tab_on[i] = false;
            laid.tabs_folded.insert(0, i);
        } else {
            break;
        }
    }
    laid.folded = (kept..row.selects.len()).collect();
    // The right, from its end.
    if kept < row.selects.len() {
        right -= filters_w;
        laid.spots.put(Part::Filters, at(right, filters_w));
        right -= gap;
    }
    for i in (0..kept).rev() {
        right -= select_w[i];
        laid.spots.put(Part::Select(i), at(right, select_w[i]));
        right -= gap;
    }
    if link {
        right -= link_room;
        laid.spots.put(Part::Link, at(right, link_w));
    }
    if slot_w > 0 {
        right -= slot_w;
        laid.spots.put(Part::Slot(0), at(right, slot_w));
    }
    // The tabs, from the left, as high as the row for their line.
    let mut x = left;
    for (i, w) in tab_w.iter().enumerate() {
        if tab_on[i] {
            laid.spots.put(Part::Tab(i), Rect { x, width: *w, ..r });
            x += w + tab_gap;
        }
    }
    if !laid.tabs_folded.is_empty() {
        let side = px(scale::CONTROL_HIGH);
        laid.spots.put(Part::MoreTabs, Rect { x, y: mid - side / 2, width: side, height: side });
        laid.spots.tips.push((Part::MoreTabs, "More Tabs".into()));
    }
    laid
}

/// Draws a row as `row_at` laid it out, a line under it, and says each
/// part.
pub fn row(p: &mut Paint<'_, '_>, laid: &RowLaid, row: &Row<'_>, lit: Lit, theme: &Theme, say: &mut Say<'_>) {
    let c = &theme.chrome;
    let r = laid.rect;
    let line = p.px(1.).max(1);
    p.fill(Rect { y: r.y + r.height - line, height: line, ..r }, 0., theme.edge());
    for &(part, at) in &laid.spots.parts {
        match part {
            Part::Tab(i) => {
                let Some(tab) = row.tabs.get(i) else { continue };
                let on = row.chosen == Some(i);
                let ink = if look::lit(at, lit.hover == Some(part)) || on { c.label } else { c.secondary };
                let words_w = wide(Style::Title, tab.words, p.scale) + 1;
                p.text(Rect { width: words_w, ..at }, tab.words, Style::Title, Align::Start, ink);
                if let Some(n) = tab.count {
                    let w = count_wide(n, p.scale);
                    let pill = Rect { x: at.x + at.width - w, y: at.y + (at.height - p.px(16.)) / 2, width: w, height: p.px(16.) };
                    let (ground, ink) = if tab.bad { (tint(theme.danger(), 0x2e), theme.danger()) } else { (tint(c.label, if theme.is_dark() { 0x1c } else { 0x14 }), c.secondary) };
                    p.fill(pill, 8., ground);
                    p.text(pill, &n.to_string(), Style::Count, Align::Center, ink);
                }
                if on {
                    p.fill(Rect { y: at.y + at.height - p.px(2.), height: p.px(2.), ..at }, 0., tint(theme.accent(), 0xff));
                }
                let words = tab.count.map_or_else(|| tab.words.to_owned(), |n| format!("{} {n}", tab.words));
                say(part, at, &if on { format!("{words} chosen") } else { words });
            }
            Part::MoreTabs => {
                let state = lit.state(part).opened(at);
                look::button(p, at, "", None, Kind::Quiet, state, theme);
                p.sized(at, Icon::More, 16., if state.hover { c.label } else { c.secondary });
                let folded: Vec<&str> = laid.tabs_folded.iter().filter_map(|&i| row.tabs.get(i).map(|t| t.words)).collect();
                say(part, at, &folded.join(", "));
            }
            Part::Select(i) => {
                let Some(s) = row.selects.get(i) else { continue };
                select(p, at, s.words, s.set, lit.state(part), theme);
                say(part, at, &if s.set { format!("{} set", s.words) } else { s.words.to_owned() });
            }
            Part::Filters => {
                let set = laid.folded.iter().any(|&i| row.selects.get(i).is_some_and(|s| s.set));
                select(p, at, "Filters", set, lit.state(part), theme);
                let folded: Vec<&str> = laid.folded.iter().filter_map(|&i| row.selects.get(i).map(|s| s.words)).collect();
                say(part, at, &folded.join(", "));
            }
            Part::Link => {
                let Some(link) = row.link else { continue };
                // In the second ink, as the tabs are: the page's one blue is
                // its main action. A line parts it from the selects.
                let ink = if lit.hover == Some(part) { c.label } else { c.secondary };
                p.text(at, link, Style::Title, Align::Center, ink);
                if laid.spots.parts.iter().any(|(other, _)| matches!(other, Part::Select(_) | Part::Filters)) {
                    let high = p.px(16.);
                    p.fill(Rect { x: at.x + at.width + p.px(8.), y: at.y + (at.height - high) / 2, width: p.px(1.).max(1), height: high }, 0., theme.edge());
                }
                say(part, at, link);
            }
            Part::End => {
                let Some(end) = row.end else { continue };
                p.text(at, end, Style::Message, Align::End, c.tertiary);
                say(part, at, end);
            }
            Part::Slot(_) => say(part, at, ""),
            _ => {}
        }
    }
}

/// A select of a row: set, its edge in the accent.
fn select(p: &mut Paint<'_, '_>, r: Rect, words: &str, set: bool, state: State, theme: &Theme) {
    look::select(p, r, words, state, theme);
    if set && !state.focus {
        look::edge(p, r, scale::CONTROL, tint(theme.accent(), 0x8c));
    }
}

/// A notice: one line, its tone in its icon, up to two named buttons.
/// In a box, as the chat has it, or as a band across a page.
#[derive(Clone, Copy, Debug, Default)]
pub struct Notice<'a> {
    pub tone: Tone,
    /// Its icon, where the tone's is not the one.
    pub icon: Option<Icon>,
    pub words: &'a str,
    /// Named and plain, at most two.
    pub buttons: &'a [&'a str],
    /// A box of its own, faintly in its tone (the chat's); a band with a
    /// line over it otherwise.
    pub boxed: bool,
}

/// Where a notice's parts lie.
#[derive(Clone, Debug, Default)]
pub struct NoticeLaid {
    pub rect: Rect,
    pub spots: Spots,
    /// Its words as shown: one line, cut at the end.
    pub shown: String,
    icon: Rect,
}

/// Lays a notice out in `r`, `NOTICE` high: one line, cut with "…" before
/// its buttons, never wrapped.
pub fn notice_at(r: Rect, n: &Notice<'_>, scale_: f64) -> NoticeLaid {
    let px = |n: f64| (n * scale_).round() as i32;
    debug_assert!(n.buttons.len() <= 2, "a notice has at most two buttons");
    let (start, end) = if n.boxed { (12., 4.) } else { (LEFT, RIGHT) };
    let high = px(LOW);
    let mid = r.y + r.height / 2;
    let mut right = r.x + r.width - px(end);
    let mut laid = NoticeLaid { rect: r, ..NoticeLaid::default() };
    for (i, words) in n.buttons.iter().enumerate().take(2).rev() {
        let w = look::button_wide(words, false, scale_);
        right -= w;
        laid.spots.put(Part::NoticeButton(i), Rect { x: right, y: mid - high / 2, width: w, height: high });
        right -= px(6.);
    }
    let x = r.x + px(start);
    laid.icon = Rect { x, y: r.y, width: px(15.), height: r.height };
    let words_x = x + px(15. + 9.);
    let room = (right - px(6.) - words_x).max(0);
    laid.shown = cut(Style::Entry, n.words, room, scale_);
    laid.spots.parts.insert(0, (Part::Words, Rect { x: words_x, width: room, ..r }));
    laid
}

impl NoticeLaid {
    /// With its buttons under its words, at the end of the box, where beside
    /// them no words had room: its icon stands on the first of the lines.
    pub fn with_buttons_under(mut self, scale_: f64) -> NoticeLaid {
        let px = |n: f64| (n * scale_).round() as i32;
        let r = self.rect;
        for (part, at) in &mut self.spots.parts {
            match part {
                Part::Words => at.width = (r.x + r.width - px(12.) - at.x).max(0),
                _ => at.y = r.y + r.height - px(6.) - at.height,
            }
        }
        self.icon.height = px(NOTICE);
        self
    }
}

/// Draws a notice as `notice_at` laid it out, and says each part.
pub fn notice(p: &mut Paint<'_, '_>, laid: &NoticeLaid, n: &Notice<'_>, lit: Lit, theme: &Theme, say: &mut Say<'_>) {
    let c = &theme.chrome;
    let r = laid.rect;
    if n.boxed {
        p.fill(r, 10., n.tone.ground(theme));
    } else {
        p.fill(Rect { height: p.px(1.).max(1), ..r }, 0., theme.edge());
    }
    p.sized(laid.icon, n.icon.unwrap_or(n.tone.icon()), 14., n.tone.ink(theme));
    for &(part, at) in &laid.spots.parts {
        match part {
            Part::Words => {
                p.text(at, &laid.shown, Style::Entry, Align::Start, c.label);
                say(part, at, n.words);
            }
            Part::NoticeButton(i) => {
                let words = n.buttons.get(i).copied().unwrap_or("");
                look::button(p, at, words, None, Kind::Plain, lit.state(part), theme);
                say(part, at, words);
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::renderer::Mark;
    use crate::app::theme::{DARK, LIGHT, OLED};
    use crate::app::windows::{Own, enter};

    const SCALE: f64 = 2.;

    fn px(n: f64) -> i32 {
        (n * SCALE).round() as i32
    }

    fn within(inner: Rect, outer: Rect) -> bool {
        inner.x >= outer.x && inner.y >= outer.y && inner.x + inner.width <= outer.x + outer.width && inner.y + inner.height <= outer.y + outer.height
    }

    const STATE: [Bit<'static>; 4] = [
        Bit { words: "ms/skip-idle-frames into main", icon: Some(Icon::Branch), tone: Tone::Plain, mono: true, tail: false, short: true },
        Bit { words: "1 of 3 checks failed", icon: Some(Icon::Problem), tone: Tone::Bad, mono: false, tail: false, short: false },
        Bit { words: "Changes asked for by sam", icon: None, tone: Tone::Plain, mono: false, tail: true, short: false },
        Bit { words: "by dev · updated 6h ago", icon: None, tone: Tone::Plain, mono: false, tail: true, short: false },
    ];
    const PLAIN: [Button<'static>; 2] = [
        Button { words: "Refresh", icon: None, tip: "", key: "", off: false, quiet: false },
        Button { words: "", icon: Some(Icon::Browser), tip: "Open on GitHub", key: "", off: false, quiet: false },
    ];

    const TASK_STATE: [Bit<'static>; 1] = [Bit { words: "On · next Tomorrow 09:00, in 14 hours", icon: None, tone: Tone::Plain, mono: false, tail: false, short: false }];
    const TASK_PLAIN: [Button<'static>; 2] = [Button { words: "Run Now", icon: Some(Icon::Play), tip: "", key: "", off: false, quiet: false }, Button { words: "Edit", icon: None, tip: "", key: "", off: false, quiet: false }];
    const DELETE: Question<'static> = Question { words: "Delete “Nightly review”? Its history goes; the workspaces its runs made stay.", cancel: "Cancel", go: "Delete", danger: true };
    const CANCEL: [Button<'static>; 1] = [Button { words: "Cancel", icon: None, tip: "", key: "", off: false, quiet: true }];

    /// A press meant for one button of a head never takes another that came
    /// to its place just before it, as one beside it came: a moment later it
    /// does, and where nothing stood it does at once.
    #[test]
    fn a_button_that_has_only_just_come_to_its_place_takes_no_press() {
        let at = |x: i32, name: &str| (Rect { x, y: 7, width: 90, height: 26 }, name.to_owned());
        let head = Rect { x: 0, y: 0, width: 600, height: 40 };
        let start = Instant::now();
        let after = |ms: u64| start + Duration::from_millis(ms);
        told(|| ());
        new_frame();
        keep(head, vec![at(200, "Check Again"), at(300, "New Profile")], start);
        assert!(!came_by(340, 20, start) && !came_by(240, 20, start), "a head that has only just come is as it was opened");
        new_frame();
        keep(head, vec![at(100, "Check Again"), at(200, "New Profile"), at(300, "Update Codex")], after(1000));
        assert!(came_by(340, 20, after(1100)) && came_by(240, 20, after(1100)));
        assert!(!came_by(140, 20, after(1100)) && !came_by(340, 50, after(1100)) && !came_by(340, 20, after(1350)));
        // Two changes in a row: what stood there a moment ago counts.
        new_frame();
        keep(head, vec![at(200, "Check Again"), at(300, "New Profile")], after(1200));
        assert!(came_by(340, 20, after(1300)), "Update Codex stood there");
        assert!(came_by(340, 20, after(1500)) && !came_by(340, 20, after(1550)));
        // A head drawn as it was keeps no more than it needs, and one no
        // longer drawn is forgotten.
        new_frame();
        keep(head, vec![at(200, "Check Again"), at(300, "New Profile")], after(5000));
        assert!(DRAWN.with(|drawn| drawn.borrow().len() == 1 && drawn.borrow()[0].buttons.len() == 1));
        new_frame();
        new_frame();
        assert!(DRAWN.with(|drawn| drawn.borrow().is_empty()));
    }

    /// What is heard between a frame and a press moves the buttons of a head
    /// before anybody sees it: the press was meant for what is on the
    /// screen, and meets no other button that came there.
    #[test]
    fn a_button_that_is_not_on_the_screen_yet_takes_no_press() {
        let plain = [Button::words("Check Again"), Button::words("New Profile")];
        let head = |main: &'static str| Head { plain: &plain, main: (!main.is_empty()).then(|| Main::new(main)), ..Head::default() };
        let lay = |main: &'static str| head_at(Rect { x: 0, y: 0, width: px(600.), height: px(HEAD) }, &head(main), SCALE);
        let draw = |main: &'static str| {
            new_frame();
            on_screen(|| super::head(&mut Paint { marks: &mut Vec::new(), scale: SCALE }, &lay(main), &head(main), Lit::default(), &DARK, &mut quiet));
        };
        let on = |laid: &HeadLaid, part: Part| {
            let at = laid.spots.rect(part).unwrap();
            (f64::from(at.x + at.width / 2), f64::from(at.y + at.height / 2))
        };
        let (before, after) = (lay(""), lay("Update Codex"));
        let (check, add) = (on(&before, Part::Plain(0)), on(&before, Part::Plain(1)));
        assert!(!after.unseen(add.0, add.1), "a page that has only just opened covers no other button of a head");
        draw("");
        assert!(!before.unseen(add.0, add.1) && !before.unseen(check.0, check.1) && !missed());
        assert_eq!(after.spots.at(add.0 as i32, add.1 as i32), Some(Part::Main));
        assert!(after.unseen(add.0, add.1) && missed() && !missed());
        // Nor where nothing is seen; beside the buttons there is nothing to
        // miss.
        let left = on(&after, Part::Plain(0));
        assert_eq!(before.spots.at(left.0 as i32, left.1 as i32), None);
        assert!(after.unseen(left.0, left.1) && !after.unseen(10., left.1));
        // Drawn, it is one like any other, whatever it counts.
        draw("Update 2 Agents");
        assert!(!lay("Update 3 Agents").unseen(add.0, add.1));
        assert!(before.unseen(add.0, add.1), "it has gone, and what stood there before is not back yet");
        // What a head is laid out for to find where something is, or how much
        // of it fits, is on no screen; what the window's tests are told is.
        let (_, _) = (lay(""), lay("Update Codex"));
        assert!(before.unseen(add.0, add.1));
        told(|| (lay("Update Codex on This Mac"), lay("")));
        assert!(!before.unseen(add.0, add.1) && after.unseen(add.0, add.1) && !just_came(add.0, add.1));
    }

    /// A second window that draws meanwhile has nothing to do with which
    /// button has only just come in the first.
    #[test]
    fn a_head_is_that_of_the_window_that_drew_it() {
        let at = |name: &str| vec![(Rect { x: 200, y: 7, width: 90, height: 26 }, name.to_owned())];
        let head = Rect { x: 0, y: 0, width: 600, height: 40 };
        let now = Instant::now();
        let (one, other) = (Own::default(), Own::default());
        let _here = enter(&one);
        for (name, came) in [("Edit", now), ("Delete", now + SETTLE)] {
            new_frame();
            keep(head, at(name), came);
        }
        {
            let _here = enter(&other);
            assert!(!came_by(240, 20, now + SETTLE));
            new_frame();
            new_frame();
        }
        assert!(came_by(240, 20, now + SETTLE));
    }

    /// A button is known by its words but for what they count, and the
    /// answer to a question is not the button that asked in the same words.
    #[test]
    fn a_button_is_the_same_wherever_it_stands() {
        let updates = |words: &'static str| Head { main: Some(Main::new(words)), plain: &PLAIN, ..Head::default() };
        assert_eq!(button_name(Part::Main, &updates("Update 2 Agents")), button_name(Part::Main, &updates("Update 13 Agents")));
        assert_ne!(button_name(Part::Main, &updates("Update Codex")), button_name(Part::Main, &updates("Save")));
        assert_eq!((button_name(Part::Plain(0), &updates("Save")), button_name(Part::Plain(1), &updates("Save"))), ("Refresh".into(), "Open on GitHub".into()));
        let asks = Head { question: Some(Question { words: "", cancel: "Cancel", go: "Squash and Merge", danger: false }), ..Head::default() };
        assert_ne!(button_name(Part::Go, &asks), button_name(Part::Main, &updates("Squash and Merge")));
    }

    /// Every head the pages will have, as full as they come.
    fn heads() -> Vec<Head<'static>> {
        let main = Main { words: "Ask an Agent to Fix the Checks", arrow: true, arrow_tip: "Other Ways to Fix", ..Main::default() };
        let save = Main { key: look::COMMAND_RETURN_KEY, ..Main::new("Save") };
        vec![
            Head { tile: Some((Icon::PullRequest, [0x30, 0xd1, 0x58])), name: "Skip the frames nothing changed in", number: Some("#128"), tag: Some(("Open", [0x30, 0xd1, 0x58])), state: &STATE, second: true, plain: &PLAIN, main: Some(main), more: true, ..Head::default() },
            Head { name: "Pull Requests", state: &STATE[2..], search: Some(Search { hint: "Filter, or label:bug author:sam", wide: 290., least: 120., ..Search::default() }), plain: &PLAIN[..1], close: true, ..Head::default() },
            Head { lead: Some("This Branch"), state: &STATE[..2], slots: &[120., 236.], main: Some(Main::new("Commit and Push")), more: true, ..Head::default() },
            Head { name: "Scheduled Tasks", state: &STATE[3..], main: Some(Main::new("New Task")), close: true, ..Head::default() },
            Head { name: "Close #128?", question: Some(Question { words: "It closes without merging; its branch stays.", cancel: "Cancel", go: "Close Pull Request", danger: true }), close: true, ..Head::default() },
            Head { name: "Nightly review", state: &TASK_STATE, second: true, ahead: 30., plain: &TASK_PLAIN, more: true, ..Head::default() },
            Head { name: "Nightly review", state: &TASK_STATE, second: true, ahead: 30., question: Some(DELETE), ..Head::default() },
            // An item's heads: its name larger; a form's blue with its keys.
            Head { name: "New Task", plain: &CANCEL, main: Some(save), item: true, ..Head::default() },
            Head { name: "Edit Task", state: &TASK_STATE, main: Some(Main::new("Done")), item: true, ..Head::default() },
            // A pull request's head as it asks, and a diff's.
            Head { tile: Some((Icon::PullRequest, [0x30, 0xd1, 0x58])), name: "Skip the frames nothing changed in", number: Some("#128"), tag: Some(("Open", [0x30, 0xd1, 0x58])), state: &STATE, second: true, more: true, stress: true, under: true, question: Some(ANYWAY), ..Head::default() },
            Head { lead: Some("This Branch"), lead_icon: Some(Icon::Branch), state: &SUMMARY, counts: Some((32, 10)), slots: &[86.], main: Some(Main { words: "Send 1 Note to Claude Code", arrow: true, arrow_tip: "Send Elsewhere", ..Main::default() }), more: true, ..Head::default() },
        ]
    }

    const ANYWAY: Question<'static> = Question { words: "1 check failed and sam asked for changes. Merge anyway?", cancel: "Cancel", go: "Squash and Merge Anyway", danger: true };
    const SUMMARY: [Bit<'static>; 1] = [Bit { words: "6 files against main", icon: None, tone: Tone::Plain, mono: false, tail: false, short: false }];

    /// The ink a label was drawn in, by its words.
    fn ink_of(marks: &[Mark<'_>], words: &str) -> Option<[u8; 3]> {
        marks.iter().find_map(|m| match m {
            Mark::Label { text, color, .. } if text == words => Some(*color),
            _ => None,
        })
    }

    /// A stressed state lifts the bit it is about into the label's ink and
    /// steps its tail back; a head that does not ask for it is as it was.
    #[test]
    fn names_stand_in_a_sentence_and_many_are_counted() {
        let all: Vec<String> = ["orbit", "atlas", "lumen", "harbor", "delta"].map(String::from).to_vec();
        let said = |n: usize| names_that(&all[..n], "is not on GitHub", "are not on GitHub");
        assert_eq!(said(0), None);
        assert_eq!(said(1).as_deref(), Some("orbit is not on GitHub"));
        assert_eq!(said(2).as_deref(), Some("orbit and atlas are not on GitHub"));
        assert_eq!(said(3).as_deref(), Some("orbit, atlas and lumen are not on GitHub"));
        assert_eq!(said(4).as_deref(), Some("orbit, atlas and 2 more are not on GitHub"));
        assert_eq!(names(&all), "orbit, atlas and 3 more");
    }

    #[test]
    fn a_stressed_state_lifts_what_it_is_about_and_steps_its_tail_back() {
        let plain = heads().remove(0);
        let stressed = Head { stress: true, ..plain };
        for (h, about, tail) in [(&plain, DARK.chrome.secondary, DARK.chrome.secondary), (&stressed, DARK.chrome.label, DARK.chrome.tertiary)] {
            let laid = head_at(Rect { x: 0, y: 0, width: px(1736.), height: px(HEAD_TWO) }, h, SCALE);
            let mut marks = Vec::new();
            head(&mut Paint { marks: &mut marks, scale: SCALE }, &laid, h, Lit::default(), &DARK, &mut quiet);
            assert_eq!(ink_of(&marks, STATE[1].words), Some(about));
            // Both of the tail.
            assert_eq!(ink_of(&marks, STATE[2].words), Some(tail));
            assert_eq!(ink_of(&marks, STATE[3].words), Some(tail));
            // The branch stays in the second.
            assert_eq!(ink_of(&marks, STATE[0].words), Some(DARK.chrome.secondary));
        }
        // Busy is blue, with a spinner of its own.
        assert_eq!(Tone::Busy.ink(&DARK), DARK.status_label("working"));
        assert!(matches!(Tone::Busy.icon(), Icon::Spinner(_)));
    }

    /// A question under the name stands where the state was, in its size,
    /// red as a danger; its answers end before "…", which stays. With no
    /// words of its own, the state stays under the name.
    #[test]
    fn a_question_under_the_name_stands_in_for_the_state_and_keeps_more() {
        let h = heads().into_iter().find(|h| h.under).unwrap();
        let r = Rect { x: 0, y: 0, width: px(1100.), height: px(HEAD_TWO) };
        let laid = head_at(r, &h, SCALE);
        let (name, words, go, cancel, more) = (laid.spots.rect(Part::Name).unwrap(), laid.spots.rect(Part::Words).unwrap(), laid.spots.rect(Part::Go).unwrap(), laid.spots.rect(Part::Cancel).unwrap(), laid.spots.rect(Part::More).unwrap());
        assert!(words.x == name.x && words.y > name.y + name.height / 2, "{name} {words}");
        assert!(cancel.x + cancel.width <= go.x && go.x + go.width <= more.x, "{cancel} {go} {more}");
        assert!(laid.spots.rect(Part::Bit(1)).is_none(), "the question stands in for the state");
        let mut marks = Vec::new();
        head(&mut Paint { marks: &mut marks, scale: SCALE }, &laid, &h, Lit::default(), &DARK, &mut quiet);
        assert_eq!(ink_of(&marks, ANYWAY.words), Some(DARK.danger()));
        assert!(marks.iter().any(|m| matches!(m, Mark::Label { text, style, .. } if text == ANYWAY.words && *style == Style::Message)));
        // No words: the state stays, the answers and "…" as they were.
        let bare = Head { question: Some(Question { words: "", danger: false, ..ANYWAY }), ..h };
        let laid = head_at(r, &bare, SCALE);
        assert!(laid.spots.rect(Part::Words).is_none() && laid.shown(Part::Bit(1)) == Some(STATE[1].words), "{:?}", laid.words);
        assert!(laid.spots.rect(Part::More).is_some() && laid.spots.rect(Part::Go).is_some());
        // Narrow, "…" gives its room to the answers.
        let narrow = head_at(Rect { width: px(420.), ..r }, &h, SCALE);
        assert!(narrow.spots.rect(Part::More).is_none() && narrow.spots.rect(Part::Go).is_some(), "{:?}", narrow.spots.parts);
    }

    /// A diff's head: its source bare in the name's size with its icon and
    /// chevron, pressed as one; how many files; then the lines added and
    /// removed in their inks.
    #[test]
    fn a_bare_lead_is_pressed_whole_and_the_counts_follow_the_state() {
        let h = heads().into_iter().find(|h| h.lead_icon.is_some()).unwrap();
        let laid = head_at(Rect { x: 0, y: 0, width: px(1400.), height: px(HEAD) }, &h, SCALE);
        let (lead, summary, counts) = (laid.spots.rect(Part::Lead).unwrap(), laid.spots.rect(Part::Bit(0)).unwrap(), laid.spots.rect(Part::End).unwrap());
        assert_eq!(lead.width, wide(Style::Headline, "This Branch", SCALE) + px(BARE_LEAD));
        assert!(lead.x + lead.width <= summary.x && summary.x + summary.width <= counts.x, "{lead} {summary} {counts}");
        assert_eq!(laid.shown(Part::End), Some("+32 −10"));
        assert_eq!(laid.spots.at(lead.x + lead.width - 2, lead.y + lead.height / 2), Some(Part::Lead), "the chevron is the lead's");
        let mut marks = Vec::new();
        let mut said = Vec::new();
        head(&mut Paint { marks: &mut marks, scale: SCALE }, &laid, &h, Lit::default(), &DARK, &mut |part, r, words| said.push((part, r, words.to_owned())));
        assert!(marks.iter().any(|m| matches!(m, Mark::Label { text, style, color, .. } if text == "This Branch" && *style == Style::Headline && *color == DARK.chrome.label)));
        assert_eq!(ink_of(&marks, "+32"), Some(DARK.chrome.status[3]));
        assert_eq!(ink_of(&marks, "−10"), Some(DARK.chrome.status[4]));
        assert!(said.iter().any(|(part, r, words)| *part == Part::End && *r == counts && words == "+32 −10"));
        // A boxed lead is as it was.
        let boxed = Head { lead_icon: None, ..h };
        let laid = head_at(Rect { x: 0, y: 0, width: px(1400.), height: px(HEAD) }, &boxed, SCALE);
        assert_eq!(laid.spots.rect(Part::Lead).unwrap().width, look::select_wide("This Branch", SCALE));
        // Only what is not nought is counted; where there is no room, they go.
        assert_eq!(counts_words(0, 4), "−4");
        assert_eq!(counts_words(0, 0), "");
        let narrow = head_at(Rect { x: 0, y: 0, width: px(520.), height: px(HEAD) }, &h, SCALE);
        assert!(narrow.spots.rect(Part::End).is_none_or(|end| end.x + end.width <= narrow.spots.rect(Part::Slot(0)).map_or(i32::MAX, |slot| slot.x)), "{:?}", narrow.spots.parts);
    }

    #[test]
    fn a_head_never_overlaps_itself_from_300_to_1736_points() {
        for h in heads() {
            for width in (300..=1736).step_by(4) {
                let r = Rect { x: 40, y: 20, width: px(f64::from(width)), height: px(h.high()) };
                let laid = head_at(r, &h, SCALE);
                let parts = &laid.spots.parts;
                for (i, (a, ra)) in parts.iter().enumerate() {
                    assert!(within(*ra, r), "{width}: {a:?} {ra} out of {r}");
                    for (b, rb) in &parts[i + 1..] {
                        assert!(!overlaps(*ra, *rb), "{width}: {a:?} {ra} over {b:?} {rb} in {}", h.name);
                    }
                }
                // The main action stays; the name too, wherever a page
                // can be that narrow.
                assert!(h.main.is_none() || laid.spots.rect(Part::Main).is_some(), "{width}");
                assert!(width < 480 || h.name.is_empty() || laid.spots.rect(Part::Name).is_some(), "{width} {}", h.name);
            }
        }
    }

    #[test]
    fn the_main_action_is_the_last_control_before_more() {
        for h in heads().into_iter().filter(|h| h.main.is_some()) {
            for width in [300., 640., 1100., 1736.] {
                let laid = head_at(Rect { x: 0, y: 0, width: px(width), height: px(h.high()) }, &h, SCALE);
                let main = laid.spots.rect(Part::Main).unwrap();
                let main_end = laid.spots.rect(Part::MainArrow).unwrap_or(main);
                let after: Vec<Part> = laid.spots.parts.iter().filter(|(part, r)| part.presses() && r.x > main_end.x).map(|(part, _)| *part).collect();
                assert!(after.iter().all(|part| matches!(part, Part::More | Part::Close)), "{width}: {after:?}");
                for (part, r) in &laid.spots.parts {
                    if matches!(part, Part::Plain(_) | Part::Search | Part::Slot(_)) {
                        assert!(r.x < main.x, "{width}: {part:?} after the main action");
                    }
                }
            }
        }
    }

    #[test]
    fn words_are_cut_to_the_longest_start_that_fits_with_its_ellipsis() {
        // One letter at a time, as words were cut before: the answer the
        // search by halves must give.
        let one_by_one = |text: &str, room: i32| {
            if wide(Style::Message, text, SCALE) <= room {
                return text.to_owned();
            }
            let mut kept = text.to_owned();
            loop {
                kept.pop();
                let shown = format!("{}…", kept.trim_end_matches(BEFORE_A_CUT));
                if kept.is_empty() {
                    return if wide(Style::Message, "…", SCALE) <= room { "…".into() } else { String::new() };
                }
                if wide(Style::Message, &shown, SCALE) <= room {
                    return shown;
                }
            }
        };
        for text in ["Rename the socket", "İş ağacı çok uzun bir ad", "a  b   c ", "🙂🙂🙂 moons", "x", ""] {
            for room in [0, 6, 12, 24, 48, 96, 160, 320, 640] {
                assert_eq!(cut(Style::Message, text, room, SCALE), one_by_one(text, room), "{text:?} in {room}");
            }
        }
        // A sentence cut after its point does not end in four.
        let room = wide(Style::Message, "The key was refused.…", SCALE);
        assert_eq!(cut(Style::Message, "The key was refused. Check ~/.ssh/config.", room, SCALE), "The key was refused…");
        // What the Core gives back whole, as a refused field of 4,096 bytes.
        let long = "every day at nine ".repeat(240);
        let shown = cut(Style::Message, &long, px(300.), SCALE);
        assert!(shown.ends_with('…') && wide(Style::Message, &shown, SCALE) <= px(300.), "{shown}");
    }

    #[test]
    fn the_state_is_cut_before_any_button_and_its_tail_goes_first() {
        let h = &heads()[0];
        for width in (300..=1736).step_by(8) {
            let laid = head_at(Rect { x: 0, y: 0, width: px(f64::from(width)), height: px(h.high()) }, h, SCALE);
            let first_control = laid.spots.parts.iter().filter(|(part, _)| part.presses()).map(|(_, r)| r.x).min().unwrap();
            for (part, r) in &laid.spots.parts {
                if matches!(part, Part::Bit(_) | Part::Name | Part::Number | Part::Tag) {
                    assert!(r.x + r.width <= first_control, "{width}: {part:?} {r} runs under a control at {first_control}");
                }
            }
            // A tail never shows while something before it is cut.
            let shown: Vec<usize> = laid.spots.parts.iter().filter_map(|(part, _)| if let Part::Bit(i) = part { Some(*i) } else { None }).collect();
            if shown.contains(&3) {
                assert!(shown.contains(&2) && laid.shown(Part::Bit(1)) == Some(STATE[1].words), "{width}: {shown:?}");
            }
            // Nor is the branch cut to nothing for the last of what follows it.
            if shown.contains(&2) {
                assert!(laid.spots.rect(Part::Bit(0)).unwrap().width >= px(120.) && laid.shown(Part::Bit(2)) == Some(STATE[2].words), "{width}: {:?}", laid.words);
            }
        }
        // Wide, it all shows; narrow, the tail is gone and the branch is short.
        let wide_laid = head_at(Rect { x: 0, y: 0, width: px(1736.), height: px(HEAD_TWO) }, h, SCALE);
        assert!((0..4).all(|i| wide_laid.shown(Part::Bit(i)) == Some(STATE[i].words)));
        let narrow = head_at(Rect { x: 0, y: 0, width: px(700.), height: px(HEAD_TWO) }, h, SCALE);
        assert!(narrow.shown(Part::Bit(3)).is_none() && narrow.shown(Part::Bit(0)).is_some(), "{:?}", narrow.words);
    }

    #[test]
    fn a_question_in_a_head_of_two_lines_stands_beside_the_name_and_the_state_stays_under_it() {
        let h = Head { name: "Nightly review", state: &TASK_STATE, second: true, ahead: 30., question: Some(DELETE), ..Head::default() };
        let laid = head_at(Rect { x: 0, y: 0, width: px(1100.), height: px(HEAD_TWO) }, &h, SCALE);
        let (name, words, ahead, state, cancel) = (laid.spots.rect(Part::Name).unwrap(), laid.spots.rect(Part::Words).unwrap(), laid.spots.rect(Part::Ahead).unwrap(), laid.spots.rect(Part::Bit(0)).unwrap(), laid.spots.rect(Part::Cancel).unwrap());
        assert_eq!(laid.shown(Part::Words), Some(DELETE.words), "it is all said where there is room");
        assert!(words.y == cancel.y && words.height == cancel.height && words.x > name.x + name.width && words.x + words.width <= cancel.x, "{name} {words} {cancel}");
        // The switch first on the line under the name, then the state.
        assert!(ahead.y > name.y + name.height / 2 && ahead.x == name.x && state.x >= ahead.x + ahead.width && laid.shown(Part::Bit(0)) == Some(TASK_STATE[0].words), "{ahead} {state}");
        assert!(laid.spots.at(ahead.x + 1, ahead.y + 1) == Some(Part::Ahead), "the page's control there is pressed");
        // Narrow, the question is cut, never the name to nothing.
        let narrow = head_at(Rect { x: 0, y: 0, width: px(620.), height: px(HEAD_TWO) }, &h, SCALE);
        assert!(narrow.shown(Part::Words).is_some_and(|w| w.ends_with('…')) && narrow.shown(Part::Name).is_some(), "{:?}", narrow.words);
        // The words are the state's ink beside the name; the answer is red.
        let mut marks = Vec::new();
        head(&mut Paint { marks: &mut marks, scale: SCALE }, &laid, &h, Lit::default(), &DARK, &mut quiet);
        assert!(marks.iter().any(|m| matches!(m, Mark::Label { text, color, .. } if text == DELETE.words && *color == DARK.chrome.secondary)));
        assert!(marks.iter().any(|m| matches!(m, Mark::Rect { x, color, .. } if *x == laid.spots.rect(Part::Go).unwrap().x && color[..3] != DARK.blue())));
    }

    #[test]
    fn plain_buttons_fold_into_more_before_the_main_action_moves() {
        let h = &heads()[0];
        let wide_laid = head_at(Rect { x: 0, y: 0, width: px(1736.), height: px(HEAD_TWO) }, h, SCALE);
        assert!(wide_laid.folded.is_empty());
        let narrow = head_at(Rect { x: 0, y: 0, width: px(560.), height: px(HEAD_TWO) }, h, SCALE);
        assert!(narrow.folded.contains(&Part::Plain(0)) && narrow.spots.rect(Part::Plain(0)).is_none(), "{:?}", narrow.folded);
        assert!(narrow.spots.rect(Part::More).is_some());
        // A head with no "…" of its own gets one for what it folds.
        let list = &heads()[1];
        let narrow = head_at(Rect { x: 0, y: 0, width: px(420.), height: px(HEAD) }, list, SCALE);
        assert!(!narrow.folded.is_empty() && narrow.spots.rect(Part::More).is_some(), "{:?}", narrow.folded);
    }

    #[test]
    fn every_icon_only_part_has_a_tip() {
        let rows = [Tab { words: "Needs You", count: Some(3), bad: false }, Tab { words: "Open", count: Some(8), bad: false }, Tab { words: "Review Requested", count: Some(2), bad: false }, Tab { words: "Closed", count: None, bad: false }];
        let row_ = Row { tabs: &rows, chosen: Some(1), ..Row::default() };
        // Each with its head's buttons, to know which are icons alone.
        let mut all: Vec<(Spots, &[Button<'_>])> = Vec::new();
        for h in heads() {
            for width in [300., 900., 1736.] {
                all.push((head_at(Rect { x: 0, y: 0, width: px(width), height: px(h.high()) }, &h, SCALE).spots, h.plain));
            }
        }
        all.push((row_at(Rect { x: 0, y: 0, width: px(260.), height: px(TAB_ROW) }, &row_, SCALE).spots, &[]));
        for (spots, plain) in &all {
            for (part, r) in &spots.parts {
                let icon_only = matches!(part, Part::More | Part::Close | Part::MainArrow | Part::MoreTabs) || matches!(part, Part::Plain(i) if plain.get(*i).is_some_and(|b| b.words.is_empty()));
                if icon_only {
                    let tip = spots.tip(r.x + 1, r.y + 1);
                    assert!(tip.as_deref().is_some_and(|tip| !tip.is_empty()), "{part:?} has no tip");
                }
            }
        }
        let laid = head_at(Rect { x: 0, y: 0, width: px(900.), height: px(HEAD) }, &heads()[1], SCALE);
        let close = laid.spots.rect(Part::Close).unwrap();
        assert_eq!(head_tip(&laid, close.x + 2, close.y + 2).as_deref(), Some("Close (Esc)"));
    }

    const TABS: [Tab<'static>; 7] = [
        Tab { words: "Needs You", count: Some(3), bad: false },
        Tab { words: "Open", count: Some(8), bad: false },
        Tab { words: "Mine", count: Some(4), bad: false },
        Tab { words: "Review Requested", count: Some(2), bad: false },
        Tab { words: "Drafts", count: Some(1), bad: false },
        Tab { words: "Closed", count: None, bad: false },
        Tab { words: "Merged", count: None, bad: false },
    ];
    const SELECTS: [Select<'static>; 4] = [Select { words: "All Projects", set: false }, Select { words: "Labels", set: true }, Select { words: "Author", set: false }, Select { words: "Merge Readiness", set: false }];

    #[test]
    fn a_row_folds_its_selects_into_filters_and_never_drops_one() {
        let row_ = Row { tabs: &TABS, chosen: Some(1), selects: &SELECTS, link: Some("Save This View"), end: None, slot: 0. };
        let mut folded_some = false;
        for width in (300..=1736).step_by(4) {
            let r = Rect { x: 0, y: 0, width: px(f64::from(width)), height: px(TAB_ROW) };
            let laid = row_at(r, &row_, SCALE);
            for i in 0..SELECTS.len() {
                let shown = laid.spots.rect(Part::Select(i)).is_some();
                let behind = laid.folded.contains(&i);
                assert!(shown != behind, "{width}: select {i} shown {shown} folded {behind}");
            }
            assert_eq!(laid.spots.rect(Part::Filters).is_some(), !laid.folded.is_empty(), "{width}");
            for i in 0..TABS.len() {
                assert!(laid.spots.rect(Part::Tab(i)).is_some() != laid.tabs_folded.contains(&i), "{width}: tab {i}");
            }
            assert!(laid.spots.rect(Part::Tab(1)).is_some(), "{width}: the chosen tab stays");
            // Tabs only fold once every select is in Filters.
            assert!(laid.tabs_folded.is_empty() || laid.folded.len() == SELECTS.len(), "{width}");
            let parts = &laid.spots.parts;
            for (i, (a, ra)) in parts.iter().enumerate() {
                for (b, rb) in &parts[i + 1..] {
                    if laid.tabs_folded.len() < TABS.len() - 1 {
                        assert!(!overlaps(*ra, *rb), "{width}: {a:?} {ra} over {b:?} {rb}");
                    }
                }
            }
            folded_some |= !laid.folded.is_empty() && laid.folded.len() < SELECTS.len();
        }
        assert!(folded_some, "somewhere only the last selects fold");
        let wide_laid = row_at(Rect { x: 0, y: 0, width: px(1736.), height: px(TAB_ROW) }, &row_, SCALE);
        assert!(wide_laid.folded.is_empty() && wide_laid.spots.rect(Part::Link).is_some());
        // A view's name being written takes the link's place, before the
        // selects, and keeps it while the rest folds.
        let naming = Row { slot: 340., ..row_ };
        for width in (600..=1736).step_by(4) {
            let r = Rect { x: 0, y: 0, width: px(f64::from(width)), height: px(TAB_ROW) };
            let laid = row_at(r, &naming, SCALE);
            let slot = laid.spots.rect(Part::Slot(0)).unwrap_or_else(|| panic!("{width}: no slot"));
            assert!(slot.width == px(340.) && laid.spots.rect(Part::Link).is_none() && !laid.link_folded, "{width}");
            let first = laid.spots.parts.iter().filter(|(part, _)| matches!(part, Part::Select(_) | Part::Filters)).map(|(_, r)| r.x).min();
            assert!(first.is_none_or(|x| slot.x + slot.width <= x), "{width}: the slot runs under a select");
            for (part, r) in &laid.spots.parts {
                if matches!(part, Part::Tab(_) | Part::MoreTabs) && laid.tabs_folded.len() < TABS.len() - 1 {
                    assert!(!overlaps(*r, slot), "{width}: {part:?} {r} under the slot {slot}");
                }
            }
        }
    }

    #[test]
    fn a_notice_is_one_line_cut_before_its_buttons() {
        let words = "The agent in Terminal 3 is not a chat, so Moonship can't tell it of the last change, and it says so at length";
        for boxed in [false, true] {
            let n = Notice { tone: Tone::Warn, icon: None, words, buttons: &["Continue with Work", "Go On at 12:58"], boxed };
            for width in [420., 520., 900., 1736.] {
                let r = Rect { x: 0, y: 0, width: px(width), height: px(NOTICE) };
                let laid = notice_at(r, &n, SCALE);
                let text = laid.spots.rect(Part::Words).unwrap();
                assert_eq!((text.y, text.height), (r.y, r.height), "one line, as high as the notice");
                assert!(!laid.shown.contains('\n') && (Style::Entry.wide(&laid.shown) * SCALE).ceil() as i32 <= text.width, "{width}: {}", laid.shown);
                assert!(laid.shown == words || laid.shown.ends_with('…') || laid.shown.is_empty(), "{}", laid.shown);
                let first = laid.spots.rect(Part::NoticeButton(0)).unwrap();
                assert!(text.x + text.width <= first.x && laid.spots.rect(Part::NoticeButton(1)).is_some());
                let mut marks = Vec::new();
                let mut said = String::new();
                notice(&mut Paint { marks: &mut marks, scale: SCALE }, &laid, &n, Lit::default(), &DARK, &mut |part, r, words| said.push_str(&format!("{} {r} {words}\n", part.name())));
                assert_eq!(marks.iter().filter(|m| matches!(m, Mark::Label { .. })).count(), 3, "one line of words and two buttons");
                assert!(said.contains(&format!("words {text} {words}\n")), "{said}");
            }
        }
    }

    #[test]
    fn the_head_says_what_it_draws_where_it_draws_it() {
        let h = &heads()[0];
        let laid = head_at(Rect { x: 0, y: 0, width: px(1400.), height: px(HEAD_TWO) }, h, SCALE);
        let mut marks = Vec::new();
        let mut said = Vec::new();
        head(&mut Paint { marks: &mut marks, scale: SCALE }, &laid, h, Lit::default(), &OLED, &mut |part, r, words| said.push((part, r, words.to_owned())));
        for (part, r) in &laid.spots.parts {
            assert!(said.iter().any(|(p, at, _)| p == part && at == r), "{part:?} drawn but not said");
        }
        assert!(said.iter().any(|(p, _, w)| *p == Part::Main && w == "Ask an Agent to Fix the Checks"));
        // The main action is the blue, with white words, in every look.
        for theme in [DARK, LIGHT, OLED] {
            let mut marks = Vec::new();
            head(&mut Paint { marks: &mut marks, scale: SCALE }, &laid, h, Lit::default(), &theme, &mut quiet);
            let main = laid.spots.rect(Part::Main).unwrap();
            assert!(marks.iter().any(|m| matches!(m, Mark::Rect { x, color, .. } if *x == main.x && color[..3] == theme.blue())), "{}", theme.name);
        }
    }

    /// The name in the head of a task or its form is larger than a page's,
    /// in one line or two, and still never runs under a control.
    #[test]
    fn an_items_name_is_larger_than_a_pages() {
        let page = Head { name: "Scheduled Tasks", main: Some(Main::new("New Task")), close: true, ..Head::default() };
        let item = |second: bool| Head { name: "Nightly review", state: &TASK_STATE, second, plain: &TASK_PLAIN, more: true, item: true, ..Head::default() };
        let style_of = |h: &Head<'_>| {
            let laid = head_at(Rect { x: 0, y: 0, width: px(1100.), height: px(h.high()) }, h, SCALE);
            let mut marks = Vec::new();
            head(&mut Paint { marks: &mut marks, scale: SCALE }, &laid, h, Lit::default(), &DARK, &mut quiet);
            let name = laid.spots.rect(Part::Name).unwrap();
            let style = marks.iter().find_map(|m| match m {
                Mark::Label { text, style, x, .. } if text == h.name && *x == name.x => Some(*style),
                _ => None,
            });
            (style.unwrap(), name)
        };
        let (page_style, _) = style_of(&page);
        assert_eq!(page_style, Style::Headline);
        for second in [false, true] {
            let (style, name) = style_of(&item(second));
            assert_eq!(style, Style::Dialog, "second line {second}");
            assert!(style.font().0 > page_style.font().0);
            assert_eq!(name.width, wide(Style::Dialog, "Nightly review", SCALE), "laid out in the size it is drawn in");
        }
    }

    #[test]
    fn an_items_controls_stand_in_its_names_line_and_its_state_further_under_it() {
        let middle = |r: Rect| r.y + r.height / 2;
        let head = |item: bool| Head { name: "Nightly review", state: &TASK_STATE, second: true, ahead: 30., plain: &TASK_PLAIN, main: Some(Main::new("Save")), more: true, item, ..Head::default() };
        let r = Rect { x: 0, y: 0, width: px(1100.), height: px(HEAD_TWO) };
        // A page's head of two lines: its controls between them.
        let page = head_at(r, &head(false), SCALE);
        assert_eq!(middle(page.spots.rect(Part::Main).unwrap()), middle(r));
        // An item's: in its name's line; its state lower than a page's.
        let item = head_at(r, &head(true), SCALE);
        let (name, state, ahead) = (item.spots.rect(Part::Name).unwrap(), item.spots.rect(Part::Bit(0)).unwrap(), item.spots.rect(Part::Ahead).unwrap());
        for part in [Part::Plain(0), Part::Plain(1), Part::Main, Part::More] {
            let at = item.spots.rect(part).unwrap();
            assert_eq!(middle(at), middle(name), "{part:?}");
            assert!(at.y >= r.y && at.y + at.height <= state.y, "{part:?} {at}");
        }
        // Narrow, the state runs on under them, where the name's line has
        // them.
        let narrow = Rect { width: px(560.), ..r };
        let long = [Bit::new("On · next Tomorrow 09:00, in 14 hours · runs in orbit, a new workspace each time")];
        let laid = head_at(narrow, &Head { state: &long, ..head(true) }, SCALE);
        let (state, main) = (laid.spots.rect(Part::Bit(0)).unwrap(), laid.spots.rect(Part::Main).unwrap());
        assert!(state.x + state.width > main.x && state.x + state.width <= narrow.x + narrow.width - px(RIGHT) && main.y + main.height <= state.y, "{state} {main}");
        assert!(state.y > page.spots.rect(Part::Bit(0)).unwrap().y && state.y + state.height <= r.y + r.height && middle(ahead) == middle(state), "{state}");
        assert!(name.y >= r.y && state.y - (name.y + name.height) >= px(8.), "{name} {state}");
    }

    /// A main action with keys draws them after its words, inside its
    /// face, in white faded into the blue; it is wider by them, and they go
    /// first where it has no room.
    #[test]
    fn a_main_action_draws_its_keys_inside_its_face() {
        let h = heads().into_iter().find(|h| h.name == "New Task").unwrap();
        let key = look::COMMAND_RETURN_KEY;
        let laid = head_at(Rect { x: 0, y: 0, width: px(900.), height: px(HEAD) }, &h, SCALE);
        let main = laid.spots.rect(Part::Main).unwrap();
        assert_eq!(main.width, look::keyed_wide("Save", false, key, SCALE));
        assert!(main.width > look::button_wide("Save", false, SCALE));
        let mut marks = Vec::new();
        let mut said = Vec::new();
        head(&mut Paint { marks: &mut marks, scale: SCALE }, &laid, &h, Lit::default(), &DARK, &mut |part, _, words| said.push((part, words.to_owned())));
        let label = |text: &str| marks.iter().find_map(|m| match m {
            Mark::Label { text: t, x, width, color, .. } if t == text => Some((*x, i32::from(*width), *color)),
            _ => None,
        });
        let (words_x, words_w, white) = label("Save").unwrap();
        let (key_x, key_w, faded) = label(key).unwrap();
        assert!(key_x >= words_x + words_w - 1 && key_x + key_w <= main.x + main.width + 1 && words_x >= main.x, "{main} {words_x} {key_x}");
        assert_eq!(white, [0xff; 3]);
        assert!(faded != white && faded.iter().zip(DARK.accent()).all(|(k, blue)| *k >= blue), "{faded:?}");
        // The seams read its words alone, as the tests press them.
        assert!(said.iter().any(|(part, words)| *part == Part::Main && words == "Save"));
        assert_eq!(laid.spots.tip(main.x + 1, main.y + 1).as_deref(), Some(format!("Save ({key})").as_str()));
        // Too narrow for its keys, it draws its words alone.
        let mut marks = Vec::new();
        let tight = Rect { width: look::button_wide("Save", false, SCALE), ..main };
        look::keyed(&mut Paint { marks: &mut marks, scale: SCALE }, tight, "Save", None, key, Kind::Main, State::default(), &DARK);
        assert!(marks.iter().all(|m| !matches!(m, Mark::Label { text, .. } if text == key)));
    }
}
