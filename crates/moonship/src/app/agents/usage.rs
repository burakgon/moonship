//! What each account of a computer has left, in a card over the bar at the
//! window's bottom: a block for each with a reading, the one of the session
//! in front lit, and a line for each that has nothing to show. Its head
//! chooses the computer and whether limits say what is left or used (0.31).
use super::super::{
    card::{Paint, tint},
    connection::Connection,
    glyphs::Style,
    icons::Icon,
    look,
    new_tab::{self, Profile, Tone, Told},
    renderer::{Align, Mark},
    sidebar::Rect,
    text_field::visible,
    theme::Theme,
};
use super::limits;
use crate::app::{foot, marks};
use crate::usage::{Kind, Problem, Usage, Window};
use desktop::window::{self, Event, KeyKind, MouseKind, Pointer, View};
use std::time::{Duration, Instant};

/// Sizes, in points.
const WIDE: f64 = 480.;
const HEAD: f64 = 42.;
const FOOT: f64 = 42.;
const WHO: f64 = 24.;
const LIMIT: f64 = 26.;
/// A row of an account with nothing to show.
const OUT: f64 = 44.;
/// A row of the computers' menu.
const PLACE: f64 = 30.;
/// What a credit of Codex's is worth, in US dollars, as AI Usage counts it.
const CREDIT: f64 = 0.04;
/// How long after its pieces moved by themselves a press still counts for
/// what stood at its place before: it was aimed at that.
const AIMED: Duration = Duration::from_millis(400);
/// A banked reset this near its end is said in red.
const LAST_DAY: u64 = 86_400;

/// A computer the card can show: its name in the list, its title, the way
/// to it, its profiles (none from a Core of before 0.25), and whether it
/// answers now.
#[derive(Clone)]
pub struct Place {
    pub computer: String,
    pub title: String,
    pub connection: Connection,
    pub profiles: Option<Vec<Profile>>,
    pub online: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Spot {
    Refresh,
    Picker,
    Place(usize),
    Shows(bool),
    Block(String),
    Agents,
    /// Sign In… of an account that is signed out, by its profile.
    SignIn(String),
}

pub enum Outcome {
    Stay,
    Close,
    Refresh,
    /// Another computer chosen: its accounts are asked.
    Chose,
    /// Left or Used chosen: whether used.
    Shows(bool),
    /// The page, on an account.
    Account(String),
    /// Its sign-in, in a Terminal, for the account that is signed out.
    SignIn(String),
    Agents,
    /// A press it leaves to what is under it: the bar.
    Through,
}

/// A row under an account's head.
#[derive(Clone, Debug, PartialEq)]
enum Line {
    Limit(usize),
    /// The window before it will run out at this pace, in seconds from now.
    RunsOut(usize, u64),
    Extra,
    Credits,
    Resets,
}

/// What an account with nothing to show says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Nothing {
    SignedOut,
    NoLimits,
    OwnKey,
    Unread,
}

impl Nothing {
    fn words(self) -> &'static str {
        match self {
            Nothing::SignedOut => "Not signed in",
            Nothing::NoLimits => "tells no limits",
            Nothing::OwnKey => "runs on its own key",
            Nothing::Unread => "Couldn't check",
        }
    }
}

pub struct Popover {
    pub places: Vec<Place>,
    pub chosen: usize,
    /// The computer's menu is open.
    menu: bool,
    /// The account of the session in front, lit, and its computer.
    pub pressed: Option<String>,
    front: String,
    /// Limits say what is used rather than what is left.
    pub used: bool,
    /// The bar's account it opened from, in pixels, and the bar's top.
    anchor: Rect,
    bar_top: i32,
    top: f64,
    /// The person scrolled it: what they scrolled to stays.
    scrolled: bool,
    hover: Option<Spot>,
    /// The bar's pieces, which a press passes through to.
    pub chips: Vec<Rect>,
    /// How its pieces were drawn last and in a window of what size, and how
    /// they stood before readings moved them, each with when: the oldest
    /// first.
    drawn: Option<((usize, usize), Layout)>,
    before: Vec<(Instant, Layout)>,
}

struct Layout {
    card: Rect,
    head: Rect,
    picker: Rect,
    shows: Option<(Rect, Vec<Rect>)>,
    refresh: Rect,
    checked: Option<String>,
    view: Rect,
    blocks: Vec<(String, Rect)>,
    /// A row for each account with nothing to show, and its Sign In….
    out: Vec<(String, Rect, Option<Rect>)>,
    /// What stands for the accounts of a Core of before.
    older: Option<Rect>,
    full: i32,
    foot: Rect,
    agents: Rect,
    menu: Option<(Rect, Vec<Rect>)>,
}

impl Layout {
    /// Whether what a press can be on stands elsewhere now.
    fn moved(&self, now: &Layout) -> bool {
        self.card != now.card || self.blocks != now.blocks || self.out != now.out
    }
}

/// An amount in a currency, as people write it: `$31.60`, `31.60 CHF`.
fn money(amount: f64, currency: &str) -> String {
    match currency {
        "USD" => format!("${amount:.2}"),
        "EUR" => format!("€{amount:.2}"),
        "GBP" => format!("£{amount:.2}"),
        _ => format!("{amount:.2} {currency}"),
    }
}

/// When a window of less than a day will run out at the pace it has been
/// used since it began, where that is before it starts anew, in seconds
/// from `now`: as AI Usage has it, never once less than a tenth of it went
/// by, and nothing kept between readings.
pub fn runs_out(window: &Window, now: u64) -> Option<u64> {
    let resets = window.resets?;
    let length = limits::length(window.kind, resets).filter(|&length| length < 86_400)?;
    let elapsed = length.checked_sub(resets.checked_sub(now)?)?;
    if (elapsed as f64) < length as f64 * 0.1 || window.used <= 0.0 || window.used >= 100.0 {
        return None;
    }
    let ahead = (100.0 - f64::from(window.used)) * elapsed as f64 / f64::from(window.used);
    let at = now + ahead.round() as u64;
    (at < resets).then(|| at - now)
}

/// The rows of an account's reading, in order.
fn lines(usage: &Usage, now: u64) -> Vec<Line> {
    let mut lines = Vec::new();
    for (at, window) in usage.windows.iter().enumerate() {
        lines.push(Line::Limit(at));
        if window.kind == Kind::FiveHours
            && let Some(ahead) = runs_out(window, now)
        {
            lines.push(Line::RunsOut(at, ahead));
        }
    }
    if usage.extra.is_some() {
        lines.push(Line::Extra);
    }
    if usage.credits.is_some() {
        lines.push(Line::Credits);
    }
    if usage.banked.as_ref().is_some_and(|banked| banked.at(now).0 > 0) {
        lines.push(Line::Resets);
    }
    lines
}

/// A row's words: its name, what it says, what it says at its end, and
/// whether it is said in red (a banked reset in its last day) or amber.
fn words(usage: &Usage, line: &Line, now: u64, used: bool) -> (String, String, String, Option<Tone>) {
    match line {
        Line::Limit(_) => Default::default(),
        Line::RunsOut(_, ahead) => (String::new(), format!("runs out in {}", foot::until(now + ahead, now)), "at this pace".into(), Some(Tone::Warning)),
        Line::Extra => {
            let Some(extra) = &usage.extra else { return Default::default() };
            match extra.limit {
                Some(limit) if used => ("Extra usage".into(), format!("{} used", money(extra.used, &extra.currency)), format!("of {}", money(limit, &extra.currency)), None),
                Some(limit) => ("Extra usage".into(), format!("{} left", money((limit - extra.used).max(0.0), &extra.currency)), format!("of {}", money(limit, &extra.currency)), None),
                None => ("Extra usage".into(), format!("{} spent", money(extra.used, &extra.currency)), "no monthly limit".into(), None),
            }
        }
        Line::Credits => {
            let credits = usage.credits.unwrap_or_default();
            let count = if credits.fract() == 0.0 { format!("{credits:.0}") } else { format!("{credits:.1}") };
            ("Credits".into(), money(credits * CREDIT, "USD"), format!("{count} credits"), None)
        }
        Line::Resets => {
            let (count, next) = usage.banked.as_ref().map(|banked| banked.at(now)).unwrap_or_default();
            let end = next.map(|at| format!("next ends in {}", foot::until(at, now))).unwrap_or_default();
            let red = next.is_some_and(|at| at.saturating_sub(now) < LAST_DAY);
            ("Resets".into(), format!("{count} banked"), end, red.then_some(Tone::Error))
        }
    }
}

/// Whether the account's next banked reset ends within a day of `now`:
/// the bar marks it, and the card's row is red (0.31).
pub fn last_day(usage: &Usage, now: u64) -> Option<u64> {
    let (count, next) = usage.banked.as_ref()?.at(now);
    next.filter(|&at| count > 0 && at.saturating_sub(now) < LAST_DAY)
}

impl Popover {
    pub fn new(places: Vec<Place>, chosen: usize, pressed: Option<String>, used: bool, anchor: Rect, bar_top: i32) -> Self {
        let front = places.get(chosen).map(|place| place.computer.clone()).unwrap_or_default();
        Popover { places, chosen, menu: false, pressed, front, used, anchor, bar_top, top: 0., scrolled: false, hover: None, chips: Vec::new(), drawn: None, before: Vec::new() }
    }

    /// The computer shown.
    pub fn place(&self) -> &Place {
        &self.places[self.chosen.min(self.places.len().saturating_sub(1))]
    }

    pub fn computer(&self) -> &str {
        &self.place().computer
    }

    pub fn connection(&self) -> &Connection {
        &self.place().connection
    }

    fn profiles(&self) -> &[Profile] {
        self.place().profiles.as_deref().unwrap_or_default()
    }

    /// The account lit: the session in front's, on its computer alone.
    fn lit_account(&self) -> Option<&str> {
        (self.computer() == self.front).then_some(self.pressed.as_deref()).flatten()
    }

    /// Points at another account.
    pub fn point(&mut self, pressed: Option<String>, anchor: Rect, size: (usize, usize), scale: f64) {
        self.pressed = pressed;
        self.anchor = anchor;
        self.scrolled = false;
        self.forget();
        self.reveal(size, scale);
    }

    /// Stands over `anchor`, on a bar whose top is `bar_top`.
    pub fn stand(&mut self, anchor: Rect, bar_top: i32) {
        (self.anchor, self.bar_top) = (anchor, bar_top);
    }

    /// Keeps the lit account's block in sight as the readings above it
    /// come in, until the person scrolls.
    pub fn keep(&mut self, size: (usize, usize), scale: f64) {
        if !self.scrolled {
            self.reveal(size, scale);
        }
        self.stands(size, scale);
    }

    /// Takes in how its pieces stand from now on.
    fn stands(&mut self, size: (usize, usize), scale: f64) {
        let layout = self.lay_out(size, scale);
        self.before.retain(|(until, _)| until.elapsed() < AIMED);
        if let Some((of, old)) = self.drawn.take()
            && of == size
            && old.moved(&layout)
        {
            self.before.push((Instant::now(), old));
        }
        self.drawn = Some((size, layout));
    }

    /// The person changed how it stands: nothing before that counts.
    fn forget(&mut self) {
        self.before.clear();
        self.drawn = None;
    }

    /// Whether a press may still count for what stood at its place before.
    fn settling(&self, layout: &Layout) -> bool {
        self.before.iter().any(|(until, _)| until.elapsed() < AIMED) || self.drawn.as_ref().is_some_and(|(_, old)| old.moved(layout))
    }

    /// What a press is on, and whether it is on the card at all. The card
    /// stands on the bar and grows upward as readings come: a press just then
    /// is on what stood at its place a moment ago, and one before the next
    /// frame on what was drawn there last.
    fn pressed_on(&self, layout: &Layout, x: f64, y: f64) -> (Option<Spot>, bool) {
        let on = |layout: &Layout| layout.card.contains(x, y) || layout.menu.as_ref().is_some_and(|(menu, _)| menu.contains(x, y));
        let recent = || self.before.iter().filter(|(until, _)| until.elapsed() < AIMED).map(|(_, layout)| layout).chain(self.drawn.iter().map(|(_, layout)| layout));
        let spot = recent().find_map(|layout| self.at(layout, x, y)).or_else(|| self.at(layout, x, y));
        (spot, on(layout) || recent().any(on))
    }

    /// The readings it has a block for, each named by the profile it is
    /// first of: each with something to show.
    fn shown(&self) -> Vec<(&Profile, Usage)> {
        let connection = self.connection();
        foot::readings(self.profiles())
            .filter_map(|profile| match connection.reading(&profile.id) {
                Some(Told::Left(usage, _)) if !usage.windows.is_empty() || usage.extra.is_some() || usage.credits.is_some() => Some((profile, usage)),
                _ => None,
            })
            .collect()
    }

    /// The accounts that have nothing to show, and why: signed out, one
    /// that tells no limits, one that runs on a key, one that could not
    /// be read. One not read yet, or not installed, is not said.
    fn nothing(&self) -> Vec<(&Profile, Nothing)> {
        let connection = self.connection();
        foot::readings(self.profiles())
            .filter_map(|profile| {
                let why = match connection.reading(&profile.id)? {
                    Told::Problem(Problem::SignedOut) => Nothing::SignedOut,
                    Told::Problem(Problem::Unsupported) => Nothing::NoLimits,
                    Told::Problem(Problem::Failed(_)) => Nothing::Unread,
                    Told::Left(usage, _) if usage.windows.is_empty() && usage.extra.is_none() && usage.credits.is_none() => Nothing::OwnKey,
                    _ => return None,
                };
                Some((profile, why))
            })
            .collect()
    }

    fn block_high(lines: usize) -> f64 {
        9. + WHO + 2. + LIMIT * lines as f64 + 7.
    }

    /// What the menu says of a computer: how many accounts, or that it is
    /// away since a reading, or that it is of before.
    fn place_words(&self, place: &Place) -> String {
        let Some(profiles) = &place.profiles else { return "Update Moonship".into() };
        let count = foot::readings(profiles).count();
        if !place.online {
            let read = profiles.iter().filter_map(|profile| place.connection.read_at(&profile.id)).max();
            return match read {
                Some(read) => format!("Not connected · {}", super::checked_words(read, limits::now()).to_lowercase().replace("checked ", "read ")),
                None => "Not connected".into(),
            };
        }
        match count {
            1 => "1 account".into(),
            n => format!("{n} accounts"),
        }
    }

    fn lay_out(&self, size: (usize, usize), scale: f64) -> Layout {
        let px = |n: f64| (n * scale).round() as i32;
        let wide = |style: Style, words: &str| (style.wide(words) * scale).ceil() as i32;
        let w = size.0 as i32;
        let width = px(WIDE).min(w - px(24.)).max(0);
        let now = limits::now();
        let shown = self.shown();
        let nothing = self.nothing();
        let older = self.place().profiles.is_none();
        let gaps = (shown.len() as i32 - 1).max(0);
        let blocks_full: i32 = if older {
            px(OUT)
        } else {
            shown.iter().map(|(_, usage)| px(Self::block_high(lines(usage, now).len()))).sum::<i32>() + px(OUT + 1.) * nothing.len() as i32 + px(1.) * gaps
        };
        let bottom = self.bar_top - px(14.);
        let room = (bottom - px(12.)).max(0);
        let height = (px(HEAD + FOOT) + px(2.) + blocks_full).min(room);
        let x = crate::between(self.anchor.x - px(8.), px(12.), (w - px(12.) - width).max(px(12.)));
        let card = Rect { x, y: bottom - height, width, height };
        let head = Rect { height: px(HEAD), ..card };
        let mid = head.y + head.height / 2;
        let connection = self.connection();
        let checked = self.profiles().iter().filter(|profile| connection.reading(&profile.id).is_some()).filter_map(|profile| connection.read_at(&profile.id)).min().map(|read| super::checked_words(read, now));
        // The head, from its left: Usage, the computer; from its right,
        // when it was checked, then Left and Used; what does not fit goes,
        // the checked words first.
        let usage_w = wide(Style::Title, "Usage");
        let picker_w = look::select_wide(&visible(&self.place().title), scale);
        let picker = Rect { x: head.x + px(16.) + usage_w + px(10.), y: mid - px(13.), width: picker_w, height: px(26.) };
        let icon_only = px(14. + 22.);
        let mut quiet = icon_only + checked.as_ref().map_or(0, |words| px(7.) + wide(Style::Entry, words));
        let (seg_whole, _) = look::segments(&["Left", "Used"], 0, 0, scale);
        let free = |quiet: i32| head.x + head.width - px(8.) - quiet - px(8.) - seg_whole.width - px(10.) - (picker.x + picker.width);
        // Where the words do not fit, "Checked" goes first, then all.
        let mut checked = checked;
        if free(quiet) < 0 {
            checked = checked.map(|words| words.strip_prefix("Checked ").map_or(words.clone(), str::to_owned));
            quiet = icon_only + checked.as_ref().map_or(0, |words| px(7.) + wide(Style::Entry, words));
        }
        if free(quiet) < 0 {
            quiet = icon_only;
            checked = None;
        }
        let refresh = Rect { x: card.x + card.width - px(8.) - quiet, y: mid - px(14.), width: quiet, height: px(28.) };
        let shows = (free(quiet) >= 0).then(|| look::segments(&["Left", "Used"], refresh.x - px(8.), mid, scale));
        let foot = Rect { y: card.y + card.height - px(FOOT), height: px(FOOT), ..card };
        let agents_w = wide(Style::Entry, "Agents…") + px(22.);
        let agents = Rect { x: card.x + card.width - px(8.) - agents_w, y: foot.y + (foot.height - px(28.)) / 2, width: agents_w, height: px(28.) };
        let view = Rect { x: card.x, y: head.y + head.height + px(1.), width: card.width, height: (foot.y - px(1.) - head.y - head.height - px(1.)).max(0) };
        // Fewer accounts, or shorter ones: it ends where they do.
        let mut y = view.y - ((self.top * scale).round() as i32).min((blocks_full - view.height).max(0));
        let mut blocks = Vec::new();
        let mut rows = Vec::new();
        let sign_w = wide(Style::Entry, "Sign In…") + px(22.);
        if !older {
            for (profile, usage) in &shown {
                let high = px(Self::block_high(lines(usage, now).len()));
                blocks.push((profile.id.clone(), Rect { x: card.x, y, width: card.width, height: high }));
                y += high + px(1.);
            }
            for (profile, why) in &nothing {
                let row = Rect { x: card.x, y, width: card.width, height: px(OUT) };
                let button = (*why == Nothing::SignedOut).then(|| Rect { x: card.x + card.width - px(16.) - sign_w, y: y + (row.height - px(28.)) / 2, width: sign_w, height: px(28.) });
                rows.push((profile.id.clone(), row, button));
                y += px(OUT + 1.);
            }
        }
        let older = older.then_some(Rect { x: card.x, y, width: card.width, height: px(OUT) });
        let menu = self.menu.then(|| {
            // As wide as its longest row: a computer's name beside "Not
            // connected · read 59 min ago".
            let menu_w = px(340.).min(card.width - px(16.));
            let x = picker.x.min(card.x + card.width - px(8.) - menu_w);
            // Under the picker, or as far over it as the window asks.
            let high = px(PLACE) * self.places.len() as i32 + px(10.);
            let top = (picker.y + picker.height + px(4.)).min(size.1 as i32 - px(8.) - high).max(px(8.));
            let each: Vec<Rect> = (0..self.places.len()).map(|n| Rect { x: x + px(5.), y: top + px(5.) + px(PLACE) * n as i32, width: menu_w - px(10.), height: px(PLACE) }).collect();
            (Rect { x, y: top, width: menu_w, height: high }, each)
        });
        Layout { card, head, picker, shows, refresh, checked, view, blocks, out: rows, older, full: blocks_full, foot, agents, menu }
    }

    /// Scrolls the lit account's block into view.
    pub fn reveal(&mut self, size: (usize, usize), scale: f64) {
        self.top = 0.;
        let layout = self.lay_out(size, scale);
        let Some(pressed) = self.lit_account() else { return };
        let Some((_, r)) = layout.blocks.iter().find(|(id, _)| id == pressed) else { return };
        let below = (r.y + r.height) - (layout.view.y + layout.view.height);
        if below > 0 {
            self.top = f64::from(below.min(r.y - layout.view.y)) / scale;
        }
    }

    fn at(&self, layout: &Layout, x: f64, y: f64) -> Option<Spot> {
        if let Some((menu, each)) = &layout.menu {
            if let Some(n) = each.iter().position(|r| r.contains(x, y)) {
                return Some(Spot::Place(n));
            }
            if menu.contains(x, y) {
                return None;
            }
        }
        if layout.refresh.contains(x, y) {
            return Some(Spot::Refresh);
        }
        if layout.picker.contains(x, y) {
            return Some(Spot::Picker);
        }
        if let Some((_, each)) = &layout.shows
            && let Some(n) = each.iter().position(|r| r.contains(x, y))
        {
            return Some(Spot::Shows(n == 1));
        }
        if layout.agents.contains(x, y) {
            return Some(Spot::Agents);
        }
        if !layout.view.contains(x, y) {
            return None;
        }
        if let Some((id, ..)) = layout.out.iter().find(|(_, _, button)| button.is_some_and(|button| button.contains(x, y))) {
            return Some(Spot::SignIn(id.clone()));
        }
        layout.blocks.iter().find(|(_, r)| r.contains(x, y)).map(|(id, _)| Spot::Block(id.clone()))
    }

    pub fn input(&mut self, event: &Event, size: (usize, usize), scale: f64, view: View) -> Outcome {
        let how = |popover: &Popover| (popover.menu, popover.chosen, popover.top.to_bits(), popover.used);
        let was = how(self);
        let outcome = self.take(event, size, scale, view);
        if how(self) != was {
            self.forget();
        }
        outcome
    }

    fn take(&mut self, event: &Event, size: (usize, usize), scale: f64, view: View) -> Outcome {
        let layout = self.lay_out(size, scale);
        match event {
            Event::Key(key) if key.kind == Some(KeyKind::Down) && !key.composing && key.code == 0x35 => {
                if self.menu {
                    self.menu = false;
                    view.request_frame();
                    return Outcome::Stay;
                }
                return Outcome::Close;
            }
            Event::Scroll(scroll) if layout.card.contains(scroll.x, scroll.y) && !self.menu => {
                let by = if scroll.precise { scroll.dy / scale } else { scroll.dy * LIMIT };
                let room = f64::from((layout.full - layout.view.height).max(0)) / scale;
                self.top = crate::between(self.top.min(room) - by, 0., room);
                self.scrolled = true;
                view.request_frame();
            }
            Event::Left => self.hover = None,
            Event::Mouse(mouse) => {
                let (spot, inside) = self.pressed_on(&layout, mouse.x, mouse.y);
                match mouse.kind {
                    MouseKind::Moved => {
                        window::set_pointer(if spot.is_some() { Pointer::Link } else { Pointer::Arrow });
                        if self.hover != spot {
                            if spot == Some(Spot::Refresh) || self.hover == Some(Spot::Refresh) {
                                view.tool_tip((spot == Some(Spot::Refresh)).then_some("Check Again"));
                            }
                            self.hover = spot;
                            view.request_frame();
                        }
                        // The bar under it still lights.
                        if !inside {
                            return Outcome::Through;
                        }
                    }
                    MouseKind::Down | MouseKind::Up if !inside => {
                        if self.chips.iter().any(|chip| chip.contains(mouse.x, mouse.y)) {
                            return Outcome::Through;
                        }
                        if mouse.kind == MouseKind::Down {
                            return Outcome::Close;
                        }
                    }
                    // No other button of the pointer presses anything here.
                    MouseKind::Down if mouse.button != 0 || mouse.second() => {}
                    MouseKind::Down => {
                        // A press beside the open menu closes it alone.
                        if self.menu && !matches!(spot, Some(Spot::Place(_) | Spot::Picker)) {
                            self.menu = false;
                            view.request_frame();
                            return Outcome::Stay;
                        }
                        match spot {
                            Some(Spot::Refresh) => return Outcome::Refresh,
                            Some(Spot::Picker) => {
                                self.menu = !self.menu;
                                view.request_frame();
                            }
                            Some(Spot::Place(n)) => {
                                self.menu = false;
                                view.request_frame();
                                if n != self.chosen && n < self.places.len() {
                                    self.chosen = n;
                                    self.top = 0.;
                                    self.scrolled = false;
                                    return Outcome::Chose;
                                }
                            }
                            Some(Spot::Shows(used)) => {
                                if used != self.used {
                                    self.used = used;
                                    view.request_frame();
                                    return Outcome::Shows(used);
                                }
                            }
                            Some(Spot::Agents) => return Outcome::Agents,
                            Some(Spot::Block(id)) => return Outcome::Account(id),
                            Some(Spot::SignIn(id)) => return Outcome::SignIn(id),
                            None => {}
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
        Outcome::Stay
    }

    /// The columns of its rows: the names' as wide as the longest of the
    /// computer shown needs.
    fn columns(&self, card_width: i32, scale: f64, now: u64) -> limits::Columns {
        let mut names = Vec::new();
        for (_, usage) in self.shown() {
            for line in lines(&usage, now) {
                match line {
                    Line::Limit(at) => names.push(limits::name(&usage.windows[at])),
                    other => names.push(words(&usage, &other, now, self.used).0),
                }
            }
        }
        limits::fitted(limits::POPOVER, &names, f64::from(card_width) / scale - 32.)
    }

    /// The words of a block's head at its right: the plan, or that what
    /// stands is the last reading, and when it is tried again.
    fn head_words(&self, id: &str, usage: &Usage, now: u64) -> (String, bool) {
        match self.connection().failed_at(id) {
            Some(at) => {
                let again = (at + foot::EVERY.as_secs()).saturating_sub(now).max(60);
                (format!("Last reading · retrying in {}", foot::until(now + again, now)), true)
            }
            None if let Some(same) = self.same_plan(id) => (if usage.plan.is_empty() { same } else { format!("{} · {same}", usage.plan) }, false),
            None => (usage.plan.clone(), false),
        }
    }

    /// Whose account a block is, after its agent: its name, and who is signed
    /// in there (0.55).
    fn whose(&self, profile: &Profile) -> String {
        [profile.name.as_str(), &self.connection().who(profile)].into_iter().filter(|said| !said.is_empty()).map(visible).collect::<Vec<_>>().join(" · ")
    }

    /// What is said of an account of another computer that is signed in on
    /// this one too: what it has left is one plan's, told on both.
    fn same_plan(&self, id: &str) -> Option<String> {
        if self.computer() == "local" {
            return None;
        }
        let who = self.connection().account(id).filter(|who| !who.is_empty())?.to_lowercase();
        let agent = self.profiles().iter().find(|profile| profile.id == id)?.agent;
        let local = self.places.iter().find(|place| place.computer == "local")?;
        let same = |profile: &&Profile| profile.agent == agent && local.connection.account(&profile.id).is_some_and(|other| other.to_lowercase() == who);
        local.profiles.iter().flatten().find(same)?;
        Some(format!("Same plan as on {}", super::this_place()))
    }

    pub fn draw(&self, size: (usize, usize), scale: f64, theme: &Theme, marks: &mut Vec<Mark<'_>>) {
        let layout = self.lay_out(size, scale);
        let c = &theme.chrome;
        let mut p = Paint { marks, scale };
        look::float(&mut p, layout.card, look::Float::Popover, theme);
        let hair = p.px(1.).max(1);
        let lit = |spot: &Spot| self.hover.as_ref() == Some(spot);
        let now = limits::now();
        // The head: Usage, its computer, Left or Used, and when it was
        // checked.
        let head = layout.head;
        p.text(Rect { x: head.x + p.px(16.), width: layout.picker.x - head.x - p.px(16.), ..head }, "Usage", Style::Title, Align::Start, c.label);
        look::select(&mut p, layout.picker, &visible(&self.place().title), look::State::hover(lit(&Spot::Picker) || self.menu), theme);
        if let Some((whole, each)) = &layout.shows {
            let hover = match &self.hover {
                Some(Spot::Shows(used)) => Some(usize::from(*used)),
                _ => None,
            };
            look::segmented(&mut p, *whole, each, &["Left", "Used"], Some(usize::from(self.used)), hover, look::State::REST, theme);
        }
        let r = layout.refresh;
        if lit(&Spot::Refresh) {
            p.fill(r, crate::app::theme::scale::CONTROL, theme.over());
        }
        let ink = if lit(&Spot::Refresh) { c.label } else { c.secondary };
        p.sized(Rect { x: r.x + p.px(11.), width: p.px(14.), ..r }, Icon::Refresh, 14., ink);
        if let Some(checked) = &layout.checked {
            p.text(Rect { x: r.x + p.px(32.), width: r.width - p.px(43.), ..r }, checked, Style::Entry, Align::Start, ink);
        }
        p.fill(Rect { x: head.x, y: head.y + head.height, width: head.width, height: hair }, 0., theme.edge());
        // A block for each account with a reading.
        let clock = (now, new_tab::offset());
        p.marks.push(Mark::Clip(Some(layout.view)));
        let shown = self.shown();
        let columns = self.columns(layout.card.width, scale, now);
        for (n, ((profile, usage), (id, r))) in shown.iter().zip(&layout.blocks).enumerate() {
            if n > 0 {
                p.fill(Rect { x: r.x, y: r.y - hair, width: r.width, height: hair }, 0., theme.edge());
            }
            if self.lit_account() == Some(id.as_str()) || lit(&Spot::Block(id.clone())) {
                p.fill(*r, 0., theme.over());
            }
            let inner = Rect { x: r.x + p.px(16.), y: r.y + p.px(9.), width: r.width - p.px(32.), height: r.height - p.px(16.) };
            let who = Rect { height: p.px(WHO), ..inner };
            let side = p.px(20.);
            marks::tile(&mut p, Rect { x: who.x, y: who.y + (who.height - side) / 2, width: side, height: side }, Some(profile.agent), theme);
            let (said, stale) = self.head_words(id, usage, now);
            let plan_w = (Style::Message.wide(&said) * scale).ceil() as i32;
            p.text(Rect { x: who.x + who.width - plan_w, width: plan_w, ..who }, &said, Style::Message, Align::End, c.tertiary);
            let x = who.x + p.px(29.);
            let name = profile.agent.title();
            let name_w = (Style::Title.wide(name) * scale).ceil() as i32;
            let room = who.x + who.width - plan_w - p.px(10.) - x;
            p.text(Rect { x, width: room.max(0), ..who }, name, Style::Title, Align::Start, c.label);
            // Whose account it is, whatever it is called.
            let whose = self.whose(profile);
            if !whose.is_empty() && name_w + p.px(9.) < room {
                p.text(Rect { x: x + name_w + p.px(9.), width: room - name_w - p.px(9.), ..who }, &whose, Style::Quiet, Align::Start, c.secondary);
            }
            let mut y = who.y + who.height + p.px(2.);
            for line in lines(usage, now) {
                let row = Rect { x: inner.x, y, width: inner.width, height: p.px(LIMIT) };
                match line {
                    Line::Limit(at) => limits::draw(&mut p, row, &usage.windows[at], columns, clock, self.used, theme),
                    _ => {
                        let (name, said, end, tone) = words(usage, &line, now, self.used);
                        let [name_at, left_at, _, end_at] = limits::lay_out(row, columns, scale);
                        let ink = tone.map_or(c.label, |tone| new_tab::ink(tone, theme));
                        if let Some(at) = name_at {
                            p.text(at, &name, Style::Entry, Align::Start, if tone == Some(Tone::Error) { ink } else { c.secondary });
                        }
                        // No bar: what it says, then what it says at its end,
                        // each as wide as its words.
                        let mut after = row.x;
                        if let Some(at) = left_at {
                            let said_w = (Style::Tab.wide(&said) * scale).ceil() as i32;
                            p.text(Rect { width: said_w + 1, ..at }, &said, Style::Tab, Align::Start, ink);
                            after = at.x + said_w + p.px(12.);
                        }
                        if end_at.is_some() {
                            let end_r = Rect { x: after, width: row.x + row.width - after, ..row };
                            p.text(end_r, &end, Style::Message, Align::End, if tone == Some(Tone::Error) { ink } else { c.tertiary });
                        }
                    }
                }
                y += p.px(LIMIT);
            }
            // The last reading stands dimmed while a new one is tried.
            if stale {
                let rows = Rect { y: who.y + who.height, height: r.y + r.height - who.y - who.height, ..*r };
                p.fill(rows, 0., tint(theme.plane(2), 0x99));
            }
        }
        // Each account with nothing to show, by its name, with why, and
        // the way to sign in where that is why.
        for ((id, row, button), (profile, why)) in layout.out.iter().zip(self.nothing()) {
            p.fill(Rect { x: row.x, y: row.y - hair, width: row.width, height: hair }, 0., theme.edge());
            let side = p.px(20.);
            let x = row.x + p.px(16.);
            marks::tile(&mut p, Rect { x, y: row.y + (row.height - side) / 2, width: side, height: side }, Some(profile.agent), theme);
            let end = button.map_or(row.x + row.width - p.px(16.), |button| button.x - p.px(10.));
            let words = Rect { x: x + p.px(29.), width: end - x - p.px(29.), ..*row };
            let name_w = (Style::Title.wide(&profile.title) * scale).ceil() as i32;
            p.text(Rect { width: name_w.min(words.width), ..words }, &visible(&profile.title), Style::Title, Align::Start, c.label);
            if name_w + p.px(9.) < words.width {
                p.text(Rect { x: words.x + name_w + p.px(9.), width: words.width - name_w - p.px(9.), ..words }, why.words(), Style::Message, Align::End, c.tertiary);
            }
            if let Some(button) = button {
                look::button(&mut p, *button, "Sign In…", None, look::Kind::Quiet, look::State::hover(lit(&Spot::SignIn(id.clone()))), theme);
            }
        }
        if let Some(older) = layout.older {
            let words = format!("Update Moonship on {} to see its accounts here.", self.place().title);
            p.text(Rect { x: older.x + p.px(16.), width: older.width - p.px(32.), ..older }, &visible(&words), Style::Message, Align::Start, c.secondary);
        }
        p.marks.push(Mark::Clip(None));
        // Its foot: the page.
        let foot = layout.foot;
        p.fill(Rect { x: foot.x, y: foot.y, width: foot.width, height: hair }, 0., theme.edge());
        look::button(&mut p, layout.agents, "Agents…", None, look::Kind::Quiet, look::State::hover(lit(&Spot::Agents)), theme);
        // The computers' menu, over all.
        if let Some((menu, each)) = &layout.menu {
            look::float(&mut p, *menu, look::Float::Menu, theme);
            for (n, (r, place)) in each.iter().zip(&self.places).enumerate() {
                if lit(&Spot::Place(n)) || (self.hover.is_none() && n == self.chosen) {
                    p.fill(*r, crate::app::theme::scale::HIGHLIGHT, theme.over());
                }
                let dot = p.px(6.);
                let green = if place.online && place.profiles.is_some() { theme.status_label("done") } else { c.tertiary };
                p.fill(Rect { x: r.x + p.px(10.), y: r.y + (r.height - dot) / 2, width: dot, height: dot }, 3., tint(green, 0xff));
                let words = self.place_words(place);
                let check_w = p.px(22.);
                let words_w = (Style::Message.wide(&words) * scale).ceil() as i32;
                let end = r.x + r.width - check_w;
                p.text(Rect { x: end - words_w, width: words_w, ..*r }, &words, Style::Message, Align::End, c.tertiary);
                let title = Rect { x: r.x + p.px(24.), width: end - words_w - p.px(10.) - r.x - p.px(24.), ..*r };
                p.text(title, &visible(&place.title), Style::Entry, Align::Start, c.label);
                if n == self.chosen {
                    p.sized(Rect { x: end + p.px(4.), width: p.px(14.), ..*r }, Icon::Check, 12., c.secondary);
                }
            }
        }
    }

    pub fn describe(&self, size: (usize, usize), scale: f64) -> String {
        use std::fmt::Write as _;
        let layout = self.lay_out(size, scale);
        let mut out = String::new();
        let computer = self.computer();
        let now = limits::now();
        let _ = writeln!(out, "usage popover {} | {}", layout.card, self.place().title);
        if self.settling(&layout) {
            out.push_str("usage-settling\n");
        }
        let _ = writeln!(out, "button usage-picker {}{} | {}", layout.picker, if self.menu { " open" } else { "" }, self.place().title);
        if let Some((_, each)) = &layout.shows {
            for (n, word) in ["left", "used"].iter().enumerate() {
                let on = if usize::from(self.used) == n { " on" } else { "" };
                let _ = writeln!(out, "button usage-shows-{word} {}{on}", each[n]);
            }
        }
        let _ = writeln!(out, "button usage-refresh {}{}", layout.refresh, layout.checked.as_ref().map(|words| format!(" | {words}")).unwrap_or_default());
        let clock = (now, new_tab::offset());
        for ((profile, usage), (id, r)) in self.shown().iter().zip(&layout.blocks) {
            let pressed = if self.lit_account() == Some(id.as_str()) { " pressed" } else { "" };
            let seen = if r.y >= layout.view.y && r.y + r.height <= layout.view.y + layout.view.height { "" } else { " hidden" };
            let (said, _) = self.head_words(id, usage, now);
            let _ = writeln!(out, "usage-block {computer}.{id} {r}{pressed}{seen} | {} | {said}", profile.title);
            for line in lines(usage, now) {
                match line {
                    Line::Limit(at) => {
                        let _ = writeln!(out, "usage-window {computer}.{id} {}", limits::describe(&usage.windows[at], clock, self.used));
                    }
                    _ => {
                        let (name, said, end, tone) = words(usage, &line, now, self.used);
                        let kind = match line {
                            Line::RunsOut(..) => "runs-out",
                            Line::Extra => "extra",
                            Line::Credits => "credits",
                            _ => "resets",
                        };
                        let red = if tone == Some(Tone::Error) { " red" } else { "" };
                        let _ = writeln!(out, "usage-line {computer}.{id} {kind}{red} | {name} | {said} | {end}");
                    }
                }
            }
        }
        for ((id, row, button), (_, why)) in layout.out.iter().zip(self.nothing()) {
            let _ = writeln!(out, "usage-out {computer}.{id} {row} | {}", why.words());
            if let Some(button) = button {
                let _ = writeln!(out, "button usage-sign-in {computer}.{id} {button} | Sign In…");
            }
        }
        if let Some(older) = layout.older {
            let _ = writeln!(out, "usage-older {older} | Update Moonship on {} to see its accounts here.", self.place().title);
        }
        if let Some((_, each)) = &layout.menu {
            for (n, (r, place)) in each.iter().zip(&self.places).enumerate() {
                let chosen = if n == self.chosen { " chosen" } else { "" };
                let _ = writeln!(out, "usage-place place{n} {r}{chosen} | {} | {}", place.title, self.place_words(place));
            }
        }
        let _ = writeln!(out, "button usage-agents {}", layout.agents);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::profile;
    use super::*;
    use crate::agents::Agent;
    use crate::usage::{Kind, Usage, Window};

    #[test]
    fn the_pressed_chips_block_stays_in_sight_as_readings_above_it_come_until_the_person_scrolls() {
        let window = |used| Window { kind: Kind::Week, scope: String::new(), used, resets: None, binds: false };
        let left = |used| Some(Told::Left(Usage { plan: "Max".into(), windows: vec![window(used), window(used), window(used)], ..Default::default() }, Some(1)));
        let ids = ["claude", "claude@a", "claude@b", "claude@c", "claude@d", "claude@e"];
        let connection = Connection::default();
        let profiles: Vec<Profile> = ids.iter().map(|id| profile(id, Agent::Claude, &format!("~/{id}"))).collect();
        // Only the pressed one read as it opens.
        connection.keep("claude@e", left(70.), None);
        let (size, scale) = ((1360, 620), 1.);
        let place = Place { computer: "local".into(), title: "This Mac".into(), connection: connection.clone(), profiles: Some(profiles), online: true };
        let mut popover = Popover::new(vec![place], 0, Some("claude@e".into()), false, Rect { x: 600, y: 590, width: 80, height: 26 }, 590);
        popover.reveal(size, scale);
        let seen = |popover: &Popover| {
            let layout = popover.lay_out(size, scale);
            let (_, r) = layout.blocks.iter().find(|(id, _)| id == "claude@e").cloned().unwrap();
            r.y >= layout.view.y && r.y + r.height <= layout.view.y + layout.view.height
        };
        assert!(seen(&popover));
        // Those above it are read: it is kept in sight.
        for id in &ids[..5] {
            connection.keep(id, left(30.), None);
        }
        assert!(!seen(&popover));
        popover.keep(size, scale);
        assert!(seen(&popover) && popover.top > 0.);
        // Scrolled to the top by the person, it stays there.
        popover.top = 0.;
        popover.scrolled = true;
        popover.keep(size, scale);
        assert!(popover.top == 0. && !seen(&popover));
        // Scrolled to its end as an account there tells nothing any more:
        // what is left ends where the list does.
        let layout = popover.lay_out(size, scale);
        popover.top = f64::from(layout.full - layout.view.height);
        connection.keep("claude@d", Some(Told::Problem(Problem::SignedOut)), None);
        let layout = popover.lay_out(size, scale);
        let (_, row, _) = layout.out.last().unwrap();
        assert_eq!(row.y + row.height, layout.view.y + layout.view.height);
    }

    #[test]
    fn a_press_as_readings_come_is_on_what_stood_there_a_moment_ago() {
        let window = |used| Window { kind: Kind::Week, scope: String::new(), used, resets: None, binds: false };
        let left = || Some(Told::Left(Usage { plan: "Max".into(), windows: vec![window(30.), window(30.)], ..Default::default() }, Some(1)));
        let ids = ["claude", "claude@a", "claude@b"];
        let connection = Connection::default();
        let profiles: Vec<Profile> = ids.iter().map(|id| profile(id, Agent::Claude, &format!("~/{id}"))).collect();
        connection.keep("claude", left(), None);
        let (size, scale) = ((1360, 900), 1.);
        let place = Place { computer: "local".into(), title: "This Mac".into(), connection: connection.clone(), profiles: Some(profiles), online: true };
        let mut popover = Popover::new(vec![place], 0, None, false, Rect { x: 600, y: 870, width: 80, height: 26 }, 870);
        popover.keep(size, scale);
        let middle = |r: Rect| (f64::from(r.x + r.width / 2), f64::from(r.y + r.height / 2));
        let on = |popover: &Popover, (x, y): (f64, f64)| popover.pressed_on(&popover.lay_out(size, scale), x, y);
        let aimed = middle(popover.lay_out(size, scale).refresh);
        assert!(on(&popover, aimed) == (Some(Spot::Refresh), true));
        // Two more are read: the card grows, and an account stands where
        // Refresh did. That is still what a press there is on, as is Refresh
        // where it is now.
        for id in &ids[1..] {
            connection.keep(id, left(), None);
        }
        // Before that is drawn, too: nobody has seen it yet.
        assert!(on(&popover, aimed) == (Some(Spot::Refresh), true));
        assert!(popover.describe(size, scale).contains("\nusage-settling\n"));
        popover.keep(size, scale);
        let layout = popover.lay_out(size, scale);
        assert!(matches!(popover.at(&layout, aimed.0, aimed.1), Some(Spot::Block(_))));
        assert!(on(&popover, aimed) == (Some(Spot::Refresh), true));
        assert!(on(&popover, middle(layout.refresh)) == (Some(Spot::Refresh), true));
        // A moment later it is on what the person sees there.
        for (until, _) in &mut popover.before {
            *until = Instant::now().checked_sub(AIMED).unwrap();
        }
        assert!(matches!(on(&popover, aimed), (Some(Spot::Block(_)), true)));
        assert!(!popover.describe(size, scale).contains("\nusage-settling\n"));
        // What the person moved is as it stands, at once.
        connection.keep("claude@b", Some(Told::Problem(Problem::SignedOut)), None);
        popover.keep(size, scale);
        assert_eq!(popover.before.len(), 1);
        popover.point(None, popover.anchor, size, scale);
        assert!(popover.before.is_empty());
    }

    #[test]
    fn the_menu_of_the_cards_computers_stays_in_the_window_however_many_there_are() {
        let connection = Connection::default();
        let place = |n: usize| Place { computer: format!("studio-{n}"), title: format!("Studio {n}"), connection: connection.clone(), profiles: Some(Vec::new()), online: true };
        for (count, scale) in [(1, 1.), (2, 1.), (9, 1.), (9, 2.)] {
            let size = ((1360. * scale) as usize, (620. * scale) as usize);
            let bar = (590. * scale) as i32;
            let mut popover = Popover::new((0..count).map(place).collect(), 0, None, false, Rect { x: 600, y: bar, width: 80, height: 26 }, bar);
            popover.menu = true;
            let layout = popover.lay_out(size, scale);
            let (menu, each) = layout.menu.unwrap();
            assert!(each.len() == count && menu.y >= 0 && menu.y + menu.height <= size.1 as i32, "{count} {menu:?}");
            // It stands under its button wherever it has the room.
            assert_eq!(menu.y > layout.picker.y + layout.picker.height, count < 9, "{count} {menu:?}");
        }
    }

    #[test]
    fn a_computer_that_is_not_connected_keeps_its_name_beside_that_and_its_reading_in_the_menu() {
        let connection = Connection::default();
        connection.keep_read("claude", limits::now() - 59 * 60);
        let profiles = vec![profile("claude", Agent::Claude, "~/claude")];
        let place = Place { computer: "studio-attic".into(), title: "studio-attic".into(), connection, profiles: Some(profiles), online: false };
        let mut popover = Popover::new(vec![place], 0, None, false, Rect { x: 600, y: 590, width: 80, height: 26 }, 590);
        popover.menu = true;
        let words = popover.place_words(&popover.places[0]);
        assert_eq!(words, "Not connected · read 59 min ago");
        // The dot before the name, the room before the words, and the tick.
        let row = popover.lay_out((1360, 620), 1.).menu.unwrap().1[0];
        let room = f64::from(row.width) - 24. - 10. - 22. - Style::Message.wide(&words);
        assert!(room >= Style::Entry.wide("studio-attic"), "{room}");
    }

    #[test]
    fn a_reading_without_what_0_31_tells_has_the_rows_of_before_and_one_with_it_its_rows_in_order() {
        let now = 1_797_508_800;
        let five = Window { kind: Kind::FiveHours, scope: String::new(), used: 62., resets: Some(now + 2 * 3600 + 9 * 60), binds: false };
        let week = Window { kind: Kind::Week, scope: String::new(), used: 30., resets: Some(now + 6 * 86_400), binds: true };
        // As an older Core tells it: the limits alone, and no five hours
        // that run out where they will not.
        let before = Usage { plan: "Max".into(), windows: vec![week.clone()], ..Default::default() };
        assert_eq!(lines(&before, now), [Line::Limit(0)]);
        // Two hours and 51 minutes of five gone with 62 used: at this pace
        // it runs out in an hour and 45, before it starts anew.
        assert_eq!(runs_out(&five, now), Some(6288));
        assert_eq!(runs_out(&Window { used: 10., ..five.clone() }, now), None);
        assert_eq!(runs_out(&Window { resets: Some(now + 5 * 3600 - 60), ..five.clone() }, now), None, "under a tenth of it gone");
        assert_eq!(runs_out(&week, now), None, "a week is not paced so");
        let all = Usage {
            plan: "Pro".into(),
            windows: vec![five, week],
            extra: Some(crate::usage::Extra { used: 18.4, limit: Some(50.), currency: "USD".into() }),
            credits: Some(820.),
            banked: Some(crate::usage::Banked { count: 3, ends: vec![now + 18 * 3600, now + 5 * 86_400] }),
        };
        assert_eq!(lines(&all, now), [Line::Limit(0), Line::RunsOut(0, 6288), Line::Limit(1), Line::Extra, Line::Credits, Line::Resets]);
        assert_eq!(words(&all, &Line::Resets, now, false), ("Resets".into(), "3 banked".into(), "next ends in 18h".into(), Some(Tone::Error)));
        assert_eq!(words(&all, &Line::Credits, now, false).1, "$32.80");
        assert_eq!(words(&all, &Line::Extra, now, true).1, "$18.40 used");
        assert_eq!(last_day(&all, now), Some(now + 18 * 3600));
        // Past its end, it is no longer counted, nor red.
        let later = now + 19 * 3600;
        assert_eq!(words(&all, &Line::Resets, later, false), ("Resets".into(), "2 banked".into(), "next ends in 4d 5h".into(), None));
        assert_eq!(last_day(&all, later), None);
    }

    #[test]
    fn the_head_has_room_for_when_it_was_checked() {
        let scale = 1.;
        let wide = |style: Style, words: &str| (style.wide(words) * scale).ceil();
        let (seg, _) = look::segments(&["Left", "Used"], 0, 0, scale);
        let need = 16. + wide(Style::Title, "Usage") + 10. + f64::from(look::select_wide("This Mac", scale)) + 10. + f64::from(seg.width) + 8. + 36. + 7. + wide(Style::Entry, "Checked 12 min ago") + 8.;
        assert!(need <= WIDE, "{need}");
    }
}
