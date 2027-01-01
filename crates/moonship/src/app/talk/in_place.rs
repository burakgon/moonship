//! A page an agent drew as it stands in its answer: under its title, as wide
//! as the words around it and as high as it is. What is drawn there is a
//! picture of it, and over that the window has the page itself as long as
//! nothing moves (`webs.rs`).
//!
//! Which pages are here is the chat's to know. It asks for those whose places
//! come near the view, and once more after each turn: the agent may have
//! written one anew under its name. What comes, or tells how high it is,
//! moves nothing that is read.
//!
//! One with a script stands there by itself only while its agent does
//! everything unasked anyway. Else it is a card until somebody has it shown,
//! and with it all of that conversation.
//!
//! A whole page written as code in an answer stands in its block where
//! somebody has it shown: made of that code here, sealed, so that it runs
//! nothing and reaches nothing.

use super::access;
use super::drawing::button;
use super::feed::Body;
use super::model::Conversation;
use super::text::{self, Deco, Ink, Laid, Look};
use super::view::{Frame, Talk, text_top};
use super::visual::{AGAIN, OPEN, SIGN_ALONE, Shown, Whole, button_room, button_width, title};
use crate::app::card::{Paint, tint};
use crate::app::renderer::{Align, Mark};
use crate::app::webs::{self, Looks, Sheet, Spot, Want};
use crate::app::{glyphs::Style, icons::Icon, sidebar::Rect, theme::Theme};
use crate::chat::{js::J, visuals};
use std::collections::HashMap;
use std::fmt::Write as _;
use std::rc::Rc;

/// How high a line of a page's title is, and the room under it.
const LINE: f64 = 24.;
const UNDER: f64 = 4.;
/// What is said where one stood that ended twice, and how high that is.
const STOPPED: &str = "This page stopped.";
const SAYS: f64 = 22.;
/// How many bytes of pages are kept, but for those near the view.
const MOST: usize = 64 << 20;

/// Lays a page out in its place, `high` points high.
pub fn lay(shown: &Shown, high: f64, (room, x): (f64, f64), y: &mut f64, laid: &mut Laid) {
    let (top, button) = (*y, button_room(room));
    let look = Look { style: Style::Note, line: LINE, ink: Ink::Secondary };
    let page = top + text::paragraph(&[title(shown)], look, room - button - 12., x, top, &mut laid.lines) + UNDER;
    *y = page + high;
    laid.decos.push(Deco::Drawn { x, y: top, width: room, button, page, high, shown: shown.clone(), written: None });
}

/// Whether pages are drawn in their places here.
pub fn here() -> bool {
    webs::here()
}

/// Lays the page that is written as code from `at` on out in its block, as
/// high as it was the last time.
pub fn lay_written(text: &str, at: usize, (room, x): (f64, f64), y: &mut f64, laid: &mut Laid) {
    let high = laid.drawings.parts().and_then(|parts| parts.pages.get(&at)).copied().unwrap_or(webs::UNKNOWN);
    // No file of a conversation's pages has such a name.
    let file: String = crate::sys::sha256(text.as_bytes())[..8].iter().fold("code/".into(), |name, b| format!("{name}{b:02x}"));
    let shown = Shown { file, title: String::new(), at };
    laid.decos.push(Deco::Drawn { x, y: *y, width: room, button: 0., page: *y, high, shown, written: Some(text.into()) });
    *y += high;
}

/// Where the page that `deco` lays out stands, of a text with its top left at
/// (`x`, `y`): its picture, the page itself and what is told of it alike.
fn place_of(deco: &Deco, (x, y): (i32, i32), scale: f64) -> Option<Rect> {
    let Deco::Drawn { x: left, width, page, high, .. } = deco else { return None };
    let px = |v: f64| (v * scale).round() as i32;
    Some(Rect { x: x + px(*left), y: y + px(*page), width: px(*width), height: px(*high) })
}

/// Draws the page that `deco` lays out, of which `spot` knows: the button at
/// the end of its title, lit where the pointer is `over` that, and its
/// picture; or what is said where it stopped, with a button of its own.
pub fn paint(deco: &Deco, spot: Option<&Spot>, (over, stopped): (bool, bool), p: &mut Paint<'_, '_>, t: &Theme, (x, y): (i32, i32), clip: Rect) {
    let (Deco::Drawn { x: left, y: top, width, button: room, written, .. }, Some(at)) = (deco, place_of(deco, (x, y), p.scale)) else { return };
    let c = &t.chrome;
    let ink = |lit: bool| if lit { c.label } else { c.secondary };
    if written.is_none() {
        let alone = *room <= SIGN_ALONE;
        let wide = if alone { SIGN_ALONE } else { button_width(OPEN) };
        let opens = Rect { x: x + p.px(left + width - wide), y: y + p.px(*top), width: p.px(wide), height: p.px(LINE) };
        if alone { p.sized(opens, Icon::OpenOut, 14., ink(over)) } else { button(p, opens, Icon::OpenOut, OPEN, ink(over)) }
    }
    let seen = at.within(clip);
    if seen.width == 0 || seen.height == 0 {
        return;
    }
    let whole = |n: i32| crate::between(n, 0, i32::from(u16::MAX)) as u16;
    match spot.map_or(Looks::Waits, Spot::looks) {
        // One that was taken at another width is as wide as the place is.
        Looks::Is { key, width, height } => {
            let high = height as f64 * f64::from(at.width) / width.max(1) as f64;
            p.marks.push(Mark::Clip(Some(seen)));
            p.marks.push(Mark::Picture { key, x: at.x, y: at.y, width: whole(at.width), height: whole(high.round() as i32) });
            p.marks.push(Mark::Clip(Some(clip)));
        }
        Looks::Waits => p.fill(at, 12., tint(c.label, 0x0d)),
        Looks::Stopped => {
            p.fill(at, 12., tint(c.label, 0x0d));
            let says = Rect { y: at.y + at.height / 2 - p.px(SAYS), height: p.px(SAYS), ..at };
            p.text(says, STOPPED, Style::Note, Align::Center, c.secondary);
            let wide = p.px(button_width(AGAIN));
            return button(p, Rect { x: at.x + (at.width - wide) / 2, y: says.y + says.height, width: wide, ..says }, Icon::Refresh, AGAIN, ink(stopped));
        }
    }
    if let Some(spot) = spot {
        p.marks.push(Mark::Page { spot: spot.number(), x: at.x, y: at.y, width: whole(at.width), height: whole(at.height) });
    }
}

/// The page that `deco` lays out in item `id`'s words, for the control
/// channel: where its title is and where the page is, how that looks, and how
/// high it is in points.
pub fn describe(deco: &Deco, spot: Option<&Spot>, id: &str, (x, y): (i32, i32), scale: f64, out: &mut String) {
    let (Deco::Drawn { x: left, y: top, width, page, high, shown, written, .. }, Some(at)) = (deco, place_of(deco, (x, y), scale)) else { return };
    let px = |v: f64| (v * scale).round() as i32;
    let line = Rect { x: x + px(*left), y: y + px(*top), width: px(*width), height: px(page - top) };
    let how = match spot.map_or(Looks::Waits, Spot::looks) {
        Looks::Waits => "waits",
        Looks::Is { .. } => "drawn",
        Looks::Stopped => "stopped",
    };
    if written.is_none() {
        let _ = writeln!(out, "talk-page-line {id}/{} {line} {} | {OPEN}", shown.file, shown.title);
    }
    let _ = writeln!(out, "talk-drawn {id}/{} {at} {how} {high}", shown.file);
}

/// The pages of a chat that are here, and the places they stand in.
#[derive(Debug, Default)]
pub struct Places {
    /// By their files' names.
    here: HashMap<String, Here>,
    /// By the item that shows one and where in it that is written.
    spots: HashMap<(String, usize), Spot>,
    /// How often they may have become others.
    round: u32,
    /// How often it was looked which stand near the view.
    looked: u64,
}

#[derive(Debug)]
struct Here {
    sheet: Rc<Sheet>,
    /// In which round its file held this, and when it stood near the view.
    round: u32,
    near: u64,
}

impl Places {
    /// Takes in a page that came.
    pub fn takes(&mut self, page: &Whole) {
        if !webs::here() {
            return;
        }
        let file = &page.shown.file;
        if let Some(here) = self.here.get_mut(file).filter(|here| here.sheet.stamp == page.stamp) {
            here.round = self.round;
            return;
        }
        let sheet = Sheet { stamp: page.stamp.clone(), html: page.html.clone(), runs: page.runs };
        self.here.insert(file.clone(), Here { sheet: Rc::new(sheet), round: self.round, near: self.looked });
        self.lets_go(MOST);
    }

    /// Takes in the page that is written as code, by the name it is laid out
    /// under, if it is not here.
    fn takes_written(&mut self, file: &str, text: &str) {
        if self.here.contains_key(file) {
            return;
        }
        let sheet = Sheet { stamp: file.to_owned(), html: visuals::sealed(text), runs: false };
        self.here.insert(file.to_owned(), Here { sheet: Rc::new(sheet), round: self.round, near: self.looked });
        self.lets_go(MOST);
    }

    /// The page in `file` is the one that is here.
    pub fn same(&mut self, file: &str) {
        if let Some(here) = self.here.get_mut(file) {
            here.round = self.round;
        }
    }

    /// Each may be another from now on.
    pub fn again(&mut self) {
        self.round += 1;
    }

    pub fn lacks(&self, file: &str) -> bool {
        self.here.get(file).is_none_or(|here| here.round != self.round)
    }

    /// The stamp of the page in `file` that is here.
    fn stamp(&self, file: &str) -> Option<String> {
        self.here.get(file).map(|here| here.sheet.stamp.clone())
    }

    /// Whether a script runs in the page in `file`, if that is here.
    pub fn runs(&self, file: &str) -> bool {
        self.here.get(file).is_some_and(|here| here.sheet.runs)
    }

    /// The page that stands where `shown` is, whole.
    pub fn whole(&self, shown: &Shown) -> Option<Whole> {
        let Sheet { stamp, html, runs } = &*self.here.get(&shown.file)?.sheet;
        Some(Whole { shown: shown.clone(), stamp: stamp.clone(), html: html.clone(), runs: *runs, late: false })
    }

    /// The place of the page that item `item` shows where it says so at `at`.
    pub fn spot(&self, item: &str, at: usize) -> Option<&Spot> {
        self.spots.get(&(item.to_owned(), at))
    }

    /// How high a page is where it stands `across`, if it is here. It has a
    /// place from then on.
    fn high(&mut self, item: &str, shown: &Shown, across: i64) -> Option<f64> {
        let here = self.here.get_mut(&shown.file)?;
        here.near = self.looked;
        Some(self.spots.entry((item.to_owned(), shown.at)).or_insert_with(Spot::new).high(&here.sheet, across))
    }

    /// Lets go of the pages that were near the view longest ago, where those
    /// here are more than `most` bytes: they come again with their places.
    fn lets_go(&mut self, most: usize) {
        let mut held: usize = self.here.values().map(|here| here.sheet.html.len()).sum();
        let mut far: Vec<(u64, String)> = self.here.iter().filter(|(_, here)| here.near < self.looked).map(|(file, here)| (here.near, file.clone())).collect();
        far.sort_unstable();
        for (_, file) in far {
            if held <= most {
                break;
            }
            held -= self.here.remove(&file).map_or(0, |here| here.sheet.html.len());
        }
    }

    /// The chat let go of some of what was said: so do the places in it.
    pub fn keep(&mut self, conv: &Conversation) {
        self.spots.retain(|(item, _), _| conv.get(item).is_some());
    }

    /// The chat is out of sight for a while: all of it comes again.
    pub fn rests(&mut self) {
        self.here.clear();
        self.spots.clear();
    }
}

impl Talk {
    /// Has the pages near the view stand in their places, each as high as it
    /// is, as far as they are here, and asks for the others. Whether an answer
    /// is laid out otherwise by that.
    pub(super) fn pages_stand(&mut self, frame: &Frame) -> bool {
        self.pages.turns(self.conv.running().map(|turn| turn.id.as_str()));
        self.pages.places.looked += 1;
        let draws = self.pages.draws();
        self.pages.runs = draws && (self.pages.shown || access::is_full(&self.conv.state));
        let (top, room, scale) = (self.top, frame.height(), frame.scale);
        let Some((_, built)) = &self.built else { return false };
        let (mut lacks, mut others, mut holds) = (Vec::new(), Vec::new(), None);
        for row in &built.rows[built.between(top - room, top + 2. * room)] {
            let Body::Text { laid } = &row.body else { continue };
            for deco in &laid.decos {
                let written = if let Deco::Drawn { shown, written: Some(text), .. } = deco { Some((shown, text)) } else { None };
                let draws = draws || written.is_some() && webs::here();
                if let Some((shown, text)) = written.filter(|_| draws) {
                    self.pages.places.takes_written(&shown.file, text);
                }
                let (shown, wide, stands, begins, ends) = match deco {
                    Deco::Page { shown, width, y, height, .. } => (shown, *width, None, *y, y + height),
                    Deco::Drawn { shown, width, y, page, high, .. } => (shown, *width, Some(*high), *y, page + high),
                    _ => continue,
                };
                let across = webs::across((wide * scale).round() as i32, scale);
                let here = if draws { self.pages.places.high(&row.id, shown, across) } else { None };
                // One that is still to come again has its place kept for it,
                // unless it is only shown when somebody says so.
                let kept = stands.filter(|_| draws && !self.pages.failed(&shown.file));
                let high = here.or(kept).filter(|_| !self.pages.waits(&shown.file));
                if draws && written.is_none() && self.pages.lacks(&shown.file) {
                    lacks.push((row.id.clone(), shown.clone()));
                }
                if high == stands {
                    continue;
                }
                // Where somebody is at a page as it grows, or has it before
                // them with its title out of sight, it stays where it is.
                let from = row.y + text_top(row);
                let reads = !self.follow && from + begins < top && from + ends > top + room / 2.;
                if written.is_none() && (reads || self.pages.places.spot(&row.id, shown.at).is_some_and(Spot::used_lately)) {
                    holds.get_or_insert_with(|| (row.id.clone(), shown.at));
                }
                others.push((row.id.clone(), shown.at, high));
            }
        }
        if self.conv.ready && self.lost.is_none() {
            self.ask_for_places(lacks);
        }
        if others.is_empty() {
            return false;
        }
        match holds {
            Some((item, at)) => self.hold_line(&item, at),
            None => self.hold_sight(),
        }
        let mut stands = false;
        for (item, at, high) in others {
            let Some(item) = self.conv.get(&item) else { continue };
            let pages = &mut self.opened.parts_mut(item).pages;
            match high {
                Some(high) => pages.insert(at, high),
                None => pages.remove(&at),
            };
            stands = true;
        }
        self.opened.rev += u64::from(stands);
        stands
    }

    /// Asks for pages for their places, each by the item that shows it.
    fn ask_for_places(&mut self, lacks: Vec<(String, Shown)>) {
        for (item, shown) in lacks {
            // Two may show the same one.
            if !self.pages.lacks(&shown.file) {
                continue;
            }
            webs::prepare();
            let have = self.pages.places.stamp(&shown.file);
            let asks = self.pages.comes(&item, &shown, false, have);
            self.ask(asks);
        }
    }

    /// Tells the window where the pages near the view stand in the frame that
    /// is being drawn, whose first row begins at `origin`: it has them there,
    /// and gets those ready that are close to it.
    pub(super) fn pages_wanted(&self, frame: &Frame, origin: f64) {
        let Some((_, built)) = self.built.as_ref().filter(|_| webs::here()) else { return };
        let (room, feed) = (frame.height(), frame.feed);
        let px = |v: f64| (v * frame.scale).round() as i32;
        let middle = feed.y + feed.height / 2;
        for row in &built.rows[built.between(self.top - room, self.top + 2. * room)] {
            let Body::Text { laid } = &row.body else { continue };
            let (x, y) = (frame.column.x + px(row.x), px(origin + row.y));
            for deco in &laid.decos {
                let Deco::Drawn { page, shown, .. } = deco else { continue };
                // What a long answer folded away is not there.
                if *page >= row.height {
                    continue;
                }
                let (Some(at), Some(here), Some(spot)) = (place_of(deco, (x, y), frame.scale), self.pages.places.here.get(&shown.file), self.pages.places.spot(&row.id, shown.at)) else { continue };
                let far = (at.y - middle).max(middle - at.y - at.height).max(0);
                let seen = at.within(Rect { y, height: px(row.height), ..feed }).within(feed).height > 0;
                webs::want(Want { spot: spot.number(), sheet: here.sheet.clone(), terminal: self.terminal, at, scale: frame.scale, far, seen, calls: self.conv.get(&row.id).is_some_and(|item| item.j.get("app").is_some()) });
            }
        }
    }

    /// Whether the page that `item` shows ended, and is not opened again by
    /// itself.
    pub(super) fn page_ended(&self, item: &str, shown: &Shown) -> bool {
        self.pages.places.spot(item, shown.at).is_some_and(|spot| spot.looks() == Looks::Stopped)
    }

    /// Has it opened once more.
    pub(super) fn page_again(&self, item: &str, shown: &Shown) {
        if let Some(spot) = self.pages.places.spot(item, shown.at) {
            spot.again();
        }
    }

    /// Somebody pressed a link in the page at `spot` that leads to a part of
    /// it, `at` down that: the chat shows that part at its top.
    pub(in crate::app) fn page_leads(&mut self, spot: u32, at: f64) {
        let Some((item, n)) = self.pages.places.spots.iter().find(|(_, of)| of.number() == spot).map(|(place, _)| place.clone()) else { return };
        let stands = |row: &super::feed::Row| {
            let Body::Text { laid } = &row.body else { return None };
            laid.decos.iter().find_map(|deco| match deco {
                Deco::Drawn { shown, page, high, .. } if shown.at == n => Some(row.y + text_top(row) + page + crate::between(at, 0., *high)),
                _ => None,
            })
        };
        let y = self.built.as_ref().and_then(|(_, built)| built.rows.iter().filter(|row| row.id == item).find_map(stands));
        if let Some(y) = y {
            self.show_at(y);
        }
    }

    /// The page at `spot` calls a tool of the server that brought it: the
    /// chat's program has that done where it is allowed.
    pub(in crate::app) fn page_calls(&mut self, spot: u32, page: u32, call: f64, asks: &J) {
        let item = self.pages.places.spots.iter().find(|(_, of)| of.number() == spot).map(|((item, _), _)| item.clone());
        let item = item.filter(|item| self.conv.ready && self.lost.is_none() && self.conv.get(item).is_some_and(|item| item.j.get("app").is_some()));
        let Some(item) = item else { return self.page_calls_told(page, call, Err("This chat cannot be reached now.")) };
        let request = J::obj().with("do", "page-tool").with("id", item).with("tool", asks.str("tool").unwrap_or_default()).with("given", asks.get("given").cloned().unwrap_or_default());
        let key = self.ask(request);
        self.pages.calls.insert(key, (page, call));
    }

    /// What the program answered the request `key` of a page.
    pub(super) fn page_call_told(&mut self, key: &str, answer: &J) {
        let Some((page, call)) = self.pages.calls.remove(key) else { return };
        self.page_calls_told(page, call, answer.get("result").ok_or_else(|| answer.str("error").unwrap_or("The tool gave nothing.")));
    }

    /// The program begins anew, and answers none of what it was asked before.
    pub(super) fn page_calls_over(&mut self) {
        for (_, (page, call)) in std::mem::take(&mut self.pages.calls) {
            self.page_calls_told(page, call, Err("The chat began anew before this was answered."));
        }
    }

    fn page_calls_told(&mut self, page: u32, call: f64, told: Result<&J, &str>) {
        let told = match told {
            Ok(result) => J::obj().with("result", result.clone()),
            Err(why) => J::obj().with("error", why),
        };
        self.wants.push(super::view::Want::PageTold(page, call, told));
    }

    /// The place of a page, for the press that the window hands on to it.
    pub(super) fn page_pressed(&self, item: &str, shown: &Shown) -> Option<u32> {
        self.pages.places.spot(item, shown.at).filter(|spot| spot.looks() != Looks::Stopped).map(Spot::number)
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests;
