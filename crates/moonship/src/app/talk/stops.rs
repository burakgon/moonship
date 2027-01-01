//! Through a chat by keyboard: the conversation has the keys while its field
//! has not, and of all in it that can be pressed one stands chosen, with a
//! ring around it. Where each is comes from how its row is laid out; what it
//! does is what the pointer would find there.

use super::around::{Beside, Side};
use super::feed::{self, Act, Body, Row};
use super::parts::Does;
use super::text::{self, Deco};
use super::view::{Frame, Hit, Talk, Want, action_places, copy_place, inside, laid_of, note_button_width, run_leads, text_left, text_top};
use crate::app::card::Paint;
use crate::app::look;
use crate::app::icons::Icon;
use crate::app::sidebar::Rect;
use crate::app::theme::Theme;
use desktop::window::{Key, KeyKind, modifiers};
use std::fmt::Write as _;
use std::time::Instant;

const RETURN: u16 = 0x24;
const ENTER: u16 = 0x4c;
const TAB: u16 = 0x30;
const SPACE: u16 = 0x31;
const ESCAPE: u16 = 0x35;
const HOME: u16 = 0x73;
const PAGE_UP: u16 = 0x74;
const END: u16 = 0x77;
const PAGE_DOWN: u16 = 0x79;
const LEFT: u16 = 0x7b;
const RIGHT: u16 = 0x7c;
const DOWN: u16 = 0x7d;
const UP: u16 = 0x7e;

/// How far an arrow moves the conversation where nothing to press is near
/// enough, and how much of it stays free around what was gone to, in points.
const ON: f64 = 90.;
const FREE: f64 = 26.;

/// The keyboard in the conversation.
#[derive(Debug, Default)]
pub struct Walk {
    /// Whether it has it, and not the field.
    pub(super) on: bool,
    /// What stands chosen; as the keyboard leaves it is remembered.
    pub(super) at: Option<Stop>,
    /// What is chosen around the conversation, and then nothing in it; and
    /// when such a thing went away under the keyboard.
    pub(super) beside: Option<Beside>,
    pub(super) went: Option<Instant>,
}

/// One of the things that can be pressed: by its row, by what it does and by
/// which one of the row it is; and where in the conversation it was last, for
/// when its row is gone.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Stop {
    id: String,
    part: u8,
    hit: Hit,
    nth: usize,
    y: f64,
}

/// One of them in its row: where, in points from the row's corner, what a
/// press does, and what it is called.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Spot {
    pub at: [f64; 4],
    pub hit: Hit,
    pub name: String,
}

impl Spot {
    /// All of a row, where nothing in it is pressed.
    pub(super) fn whole(row: &Row) -> Spot {
        Spot { at: [0., 0., row.width, row.height], hit: Hit::Jump, name: String::new() }
    }
}

/// Which way the keyboard goes: to the next as one reads or to the one
/// before, to the line under or over, or along the line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Way {
    Next,
    Before,
    Under,
    Over,
    Along,
    Back,
}

impl Way {
    fn on(self) -> bool {
        matches!(self, Way::Next | Way::Under | Way::Along)
    }
}

/// All in a row that can be pressed, in the order one reads it: each thing
/// once, wherever in the row it is offered again.
pub(super) fn spots(row: &Row, pans: &[f64]) -> Vec<Spot> {
    let mut found: Vec<Spot> = vec![];
    // Where it may be, the point that is pressed there and how it is called.
    let mut tried = |at: [f64; 4], (x, y): (f64, f64), name: &str| {
        if let Some(hit) = inside(row, 0, x, y, pans).filter(|hit| !matches!(hit, Hit::Text(_)))
            && found.iter().all(|spot| spot.hit != hit)
        {
            found.push(Spot { at, hit, name: name.to_owned() });
        }
    };
    let mut button = |at: [f64; 4], name: &str| tried(at, (at[0] + at[2] / 2., at[1] + at[3] / 2.), name);
    let copy = copy_place(row).map(|(left, top)| [left, top, feed::FOOT, feed::FOOT]);
    match &row.body {
        Body::Step { stop, .. } => {
            let end = row.width - if *stop { feed::STOP } else { 0. };
            if row.act.is_some() {
                tried([0., 0., end, row.height], (1., row.height / 2.), &feed::words(row));
            } else if let Some(copy) = copy {
                button(copy, "Copy");
            }
            if let Some(left) = super::view::open_place(row) {
                let name = if matches!(row.body, Body::Step { icon: Icon::Prompt, .. }) { "Show Its Page" } else { "Open Conversation" };
                tried([left, 0., feed::STOP, row.height], (left + feed::STOP / 2., row.height / 2.), name);
            }
            if *stop {
                let mut button = |at: [f64; 4], name: &str| tried(at, (at[0] + at[2] / 2., at[1] + at[3] / 2.), name);
                button([end, (row.height - feed::STOP_HIGH) / 2., feed::STOP, feed::STOP_HIGH], "Stop");
            }
        }
        Body::Below(below) => below.places(row.width).into_iter().for_each(|(_, name, left, top, wide)| button([left, top, wide, super::below::BUTTON], name)),
        Body::Ways { ways, .. } => super::failure::buttons(ways).into_iter().for_each(|(at, name)| button(at, if name.is_empty() { "More" } else { name })),
        Body::Unloaded => {
            let at = super::earlier::button_in(&feed::words(row), row.width);
            button(at, "Try Again");
        }
        Body::Files { chips } => chips.iter().for_each(|chip| button([chip.x, chip.y, chip.width, chip.height], &named(chip))),
        Body::Film(film) => super::films::stops(film, (row.width, row.height)).iter().for_each(|(at, name)| button(*at, name)),
        Body::WhatRan { lines } => {
            for line in lines {
                line.tiles.iter().for_each(|tile| button([tile.x, line.y + tile.y, tile.width, tile.height], &named(tile)));
                if line.act.is_some() {
                    button([0., line.y, row.width, line.height], &line.told(crate::chat::js::now_ms()));
                }
            }
        }
        Body::Pulls { lines, left } => {
            for (at, point, name) in super::pulls::places(lines, *left, (row.width, row.height)) {
                tried(at, point, &name);
            }
        }
        Body::Box { lines, more, out, .. } => {
            let tops = feed::Tops::of(lines, more.is_some(), *out);
            let line = |top: f64| [13., top, row.width - 26., 18.];
            let mut all: Vec<([f64; 4], &str)> = lines.iter().enumerate().filter(|(_, line)| line.sign != 0).map(|(k, own)| (line(tops.line(k)), own.text.as_str())).collect();
            all.extend(more.as_deref().map(|more| (line(tops.more), more)));
            all.sort_by(|(a, _), (b, _)| a[1].total_cmp(&b[1]));
            copy.map(|copy| (copy, "Copy Output")).into_iter().chain(all).for_each(|(at, name)| button(at, name));
        }
        Body::Foot { .. } => {}
        body => {
            let Some(laid) = laid_of(row) else {
                // The whole of a row that is a button.
                if row.act.is_some() {
                    tried([0., 0., row.width, row.height], (1., row.height / 2.), &feed::words(row));
                }
                return found;
            };
            let (left, top) = (text_left(row), text_top(row));
            let mut all: Vec<([f64; 4], String)> = laid.decos.iter().filter_map(deco).map(|([x, y, wide, high], name)| ([left + x, top + y, wide, high], name)).collect();
            // One on the web that is not here: what loads it.
            all.extend(laid.shown.iter().filter_map(|one| one.web.as_ref()?.does).map(|(does, [x, y, wide, high])| ([left + x, top + y, wide, high], does.title().to_owned())));
            for (film, chip) in laid.shown.iter().filter_map(|one| Some((one.film.as_ref()?, &one.chip))) {
                all.extend(super::films::stops(film, (chip.width, chip.height)).into_iter().map(|([x, y, wide, high], name)| ([left + chip.x + x, top + chip.y + y, wide, high], name)));
            }
            all.extend(laid.shown.iter().filter(|one| one.not.is_none() && one.film.is_none()).map(|one| {
                let name = if one.words.is_empty() { named(&one.chip) } else { one.words.to_string() };
                ([left + one.chip.x, top + one.chip.y, one.chip.width, one.chip.height], name)
            }));
            // A page that stands in its place: its title, and what is under it.
            all.extend(laid.decos.iter().filter_map(|deco| match deco {
                Deco::Drawn { x, width, page, high, shown, .. } => Some(([left + x, top + page, *width, *high], page_name(shown))),
                _ => None,
            }));
            all.extend(laid.drawings.copies().map(|[x, y, wide, high]| ([left + x, top + y, wide, high], "Copy".to_owned())));
            if let Body::Note { actions, .. } = body {
                let mut at = 0.;
                for (_, name) in actions {
                    let wide = note_button_width(name);
                    all.push(([at, row.height - 32., wide, 32.], name.clone()));
                    at += wide + super::view::NOTE_GAP;
                }
            }
            if let Body::Told(told) = body
                && let Some((x, y, wide, high, name, _)) = told.button()
            {
                all.push(([x, y, wide, high], name.to_owned()));
            }
            if let Body::Change { more: Some(more), laid } = body {
                all.push(([0., laid.height, row.width, row.height - laid.height], more.clone()));
            }
            all.extend(copy.map(|copy| (copy, if matches!(body, Body::Change { .. }) { "Copy Change" } else { "Copy Report" }.to_owned())));
            all.iter().for_each(|(at, name)| button(*at, name));
            led(row, laid, pans, &mut found);
        }
    }
    // What can be done with a message, beside it or under it.
    let actions = match &row.body {
        Body::Bubble { actions, .. } | Body::Foot { actions } => &actions[..],
        _ => &[],
    };
    for ((act, left, top, wide), action) in action_places(row).into_iter().zip(actions) {
        let name = action.words.as_deref().unwrap_or_else(|| action.tip.split(" (").next().unwrap_or_default());
        found.push(Spot { at: [left, top, wide, feed::FOOT], hit: Hit::Act(act), name: name.to_owned() });
    }
    // Of a long text that is folded, what is in sight of it.
    found.retain(|spot| spot.at[1] + spot.at[3] / 2. <= row.height);
    in_order(found, |spot| spot.at)
}

/// In the order one reads them: from the top, and on a line from its left.
pub(super) fn in_order<T>(mut all: Vec<T>, at: impl Fn(&T) -> [f64; 4]) -> Vec<T> {
    all.sort_by(|a, b| at(a)[1].total_cmp(&at(b)[1]));
    let mut from = 0;
    while from < all.len() {
        let first = at(&all[from]);
        let on = all[from + 1..].iter().take_while(|other| one_line(first, at(other))).count();
        all[from..=from + on].sort_by(|a, b| at(a)[0].total_cmp(&at(b)[0]));
        from += on + 1;
    }
    all
}

/// Whether a key is Tab alone, which goes on to the next thing to press.
pub(super) fn goes_on(key: &Key) -> bool {
    key.code == TAB && !key.composing && key.modifiers & (modifiers::SHIFT | modifiers::COMMAND | modifiers::CONTROL | modifiers::OPTION) == 0
}

/// What a file or a picture is called; and where a number stands for the
/// pictures left out, how many those are.
fn named(chip: &feed::Chip) -> String {
    match (chip.more, chip.name.as_str()) {
        (0, "") => "Picture".to_owned(),
        (0, name) => name.to_owned(),
        (more, _) => format!("{more} more"),
    }
}

/// What a page that an agent drew is called.
fn page_name(shown: &super::visual::Shown) -> String {
    if shown.title.is_empty() { shown.file.clone() } else { shown.title.clone() }
}

/// Where what else is on a text can be pressed, and what that is called.
fn deco(deco: &Deco) -> Option<([f64; 4], String)> {
    Some(match deco {
        Deco::Copy { x, y, width, height, .. } => ([*x, *y, *width, *height], "Copy".to_owned()),
        Deco::Table { x, y, width, height, .. } => ([*x, *y, *width, *height], "Copy Table".to_owned()),
        Deco::Does { x, y, width, height, press } => ([*x, *y, *width, *height], press.does.word().to_owned()),
        Deco::Part { x, y, width, height, press } => ([*x, *y, *width, *height], press.does.word().to_owned()),
        Deco::Named { x, y, width, height, path } => ([*x, *y, *width, *height], path.clone()),
        Deco::Page { x, y, width, height, shown, .. } => ([*x, *y, *width, *height], page_name(shown)),
        Deco::Drawn { x, y, width, page, shown, written: None, .. } => ([*x, *y, *width, page - y], page_name(shown)),
        _ => return None,
    })
}

/// The words of a text that lead somewhere. Those of one link that stand
/// beside each other are one, however each is written; where the link goes on
/// in the next line it is where it begins.
fn led(row: &Row, laid: &text::Laid, pans: &[f64], found: &mut Vec<Spot>) {
    let (left, top) = (text_left(row), text_top(row));
    for line in &laid.lines {
        let mut last: Option<usize> = None;
        for run in &line.runs {
            let Some(hit) = run_leads(row, laid, run) else {
                last = None;
                continue;
            };
            let x = left + line.x + run.x - text::moved_by(line.pan, pans);
            if let Some(spot) = last.and_then(|n| found.get_mut(n)).filter(|spot| spot.hit == hit) {
                spot.at[2] = x + run.width - spot.at[0];
                spot.name.push_str(&run.text);
                continue;
            }
            last = found.iter().all(|spot| spot.hit != hit).then_some(found.len());
            if last.is_some() {
                found.push(Spot { at: [x, top + line.y, run.width, line.height], hit, name: run.text.clone() });
            }
        }
    }
}

/// Whether two stand on one line: the middle of the lower one is still beside
/// the other.
fn one_line(a: [f64; 4], b: [f64; 4]) -> bool {
    let (over, under) = if a[3] <= b[3] { (a, b) } else { (b, a) };
    let middle = over[1] + over[3] / 2.;
    (under[1]..=under[1] + under[3]).contains(&middle)
}

/// Whether what is pressed opens something under it, and whether that stands
/// open.
pub(super) fn stands_open(row: &Row, hit: &Hit) -> Option<bool> {
    if let Hit::Part(_, press) = hit {
        return match press.does {
            Does::Open => Some(false),
            Does::Shut => Some(true),
            _ => None,
        };
    }
    if row.act.clone().map(Hit::Act).as_ref() != Some(hit) {
        return None;
    }
    match &row.body {
        Body::Step { opens: true, open, .. } => Some(*open),
        Body::Fold { open, .. } | Body::Quoted { open, .. } | Body::Ran { open, .. } => row.act.is_some().then_some(*open),
        Body::Now { opens, .. } => *opens,
        _ => None,
    }
}

/// What a ring goes around, where only the ring's own line would be cut by
/// the edge of what is in sight: a little lower than it is. What goes on
/// beyond that edge itself keeps its ring open there.
fn drawn_in(r: Rect, sight: Rect, line: i32) -> Rect {
    let (end, last) = (r.y + r.height, sight.y + sight.height - line);
    let end = if end > last && end <= last + 2 * line { last } else { end };
    let y = if r.y < sight.y + line && r.y >= sight.y - line { sight.y + line } else { r.y };
    Rect { y, height: (end - y).max(1), ..r }
}

/// How far from the edge its corners are round for what a ring goes around.
fn corners(row: &Row, hit: &Hit) -> f64 {
    match (&row.body, hit) {
        (_, Hit::Link(_) | Hit::File(..)) => 3.,
        (Body::Files { .. } | Body::Pulls { .. } | Body::Summary { .. } | Body::Becomes { .. } | Body::Ran { .. }, _) => 9.,
        _ => 6.,
    }
}

impl Talk {
    /// All in a row that can be pressed now: a film that is open has more.
    pub(super) fn spots_of(&self, row: &Row) -> Vec<Spot> {
        self.films.spots(row, spots(row, self.pans_of(row)))
    }

    /// Whether the conversation has the keyboard, and not the field.
    pub fn walks(&self) -> bool {
        self.walk.on
    }

    /// The keyboard goes to the conversation: to what had it there last,
    /// where that is in sight, and else to what stands nearest to the field.
    /// Not while a picture or a file lies over it, or another field of the chat's is
    /// written in.
    pub fn walk(&mut self, frame: &Frame) -> bool {
        let writes = self.writes_note() || self.reading.renaming.is_some() || self.messages.sought();
        if writes || self.covered() {
            return false;
        }
        (self.walk.on, self.walk.beside) = (true, None);
        let stands = self.chosen().is_some_and(|(k, spot)| self.sees(frame, k, &spot));
        if !stands {
            self.walk.at = None;
            self.step(frame, Way::Over);
        }
        true
    }

    /// The field has the keyboard again; whether the conversation had it.
    pub fn walk_off(&mut self) -> bool {
        self.walk.beside = None;
        std::mem::take(&mut self.walk.on)
    }

    /// The keyboard goes to a step of the conversation, which comes into
    /// sight.
    pub(super) fn walk_to(&mut self, step: &str) {
        let at = Stop { id: step.to_owned(), part: 0, hit: Hit::Act(Act::Step(step.to_owned())), nth: 0, y: self.top };
        (self.walk.on, self.walk.beside, self.walk.at) = (true, None, Some(at));
    }

    /// What was pressed at a row by another way than the pointer has the
    /// keyboard.
    pub(super) fn walk_at(&mut self, id: &str, part: u8, hit: &Hit) {
        let at = Stop { id: id.to_owned(), part, hit: hit.clone(), nth: 0, y: self.top };
        (self.walk.on, self.walk.beside, self.walk.at) = (true, None, Some(at));
    }

    /// The item what is chosen belongs to: it shows what it offers, as the
    /// one under the pointer does.
    pub(super) fn walked(&self) -> Option<&str> {
        self.walk.at.as_ref().filter(|_| self.walk.on && self.walk.beside.is_none() && self.focused).map(|stop| stop.id.as_str())
    }

    /// A key while the conversation has the keyboard; whether it was its own.
    /// One that writes goes to the field, with the keyboard.
    pub fn walk_key(&mut self, frame: &Frame, key: &Key, still: bool) -> bool {
        let presses = matches!(key.code, RETURN | ENTER | SPACE);
        if key.kind != Some(KeyKind::Down) || !self.walk.on {
            return key.kind == Some(KeyKind::Down) && presses && self.just_went();
        }
        let shift = key.modifiers & modifiers::SHIFT != 0;
        if key.modifiers & (modifiers::COMMAND | modifiers::CONTROL | modifiers::OPTION) != 0 {
            return false;
        }
        // Around the conversation an arrow goes on as Tab does.
        if self.walk.beside.is_some() {
            match key.code {
                TAB => {
                    self.along(frame, shift);
                    return true;
                }
                UP | DOWN | LEFT | RIGHT if !shift => {
                    self.along(frame, matches!(key.code, UP | LEFT));
                    return true;
                }
                _ if presses && !shift => {
                    if !key.repeat {
                        self.press_beside(frame);
                    }
                    return true;
                }
                _ => {}
            }
        }
        let opens = self.chosen().and_then(|(k, spot)| stands_open(&self.built.as_ref()?.1.rows[k], &spot.hit));
        match key.code {
            TAB => {
                if !self.step(frame, if shift { Way::Before } else { Way::Next }) {
                    // The messages that wait stand at its end: into sight first.
                    if !shift && !self.follow && !self.queued().is_empty() {
                        self.follow_end();
                    } else {
                        self.past(frame, Side::Conversation, shift);
                    }
                }
            }
            DOWN | UP if !shift => {
                let way = if key.code == DOWN { Way::Under } else { Way::Over };
                if !self.step(frame, way) {
                    self.moves(frame, if way.on() { ON } else { -ON });
                }
                self.older(frame);
            }
            RIGHT | LEFT if !shift => {
                if opens == Some(key.code == LEFT) {
                    self.press_chosen(frame);
                } else if !self.film_moves(key.code == RIGHT) {
                    self.step(frame, if key.code == RIGHT { Way::Along } else { Way::Back });
                }
            }
            RETURN | ENTER | SPACE if !shift && self.walk.at.is_some() => {
                if !key.repeat {
                    self.press_chosen(frame);
                }
            }
            HOME => self.scroll_top(frame),
            END => self.follow_end(),
            PAGE_UP | PAGE_DOWN | SPACE => self.page_by(frame, key.code == PAGE_UP || key.code == SPACE && shift, Some(key), still),
            // What is open over the conversation goes first.
            ESCAPE if self.reading.card_open() => {
                self.out_of_card();
                return false;
            }
            ESCAPE => {
                self.walk_off();
            }
            _ if crate::app::text_keys::types(key) => {
                self.walk_off();
                return false;
            }
            _ => {}
        }
        true
    }

    /// What Copy takes while something is chosen: where it leads, or what its
    /// row says; of a step its command, which says so at its button.
    pub(super) fn copied_there(&mut self) -> Option<String> {
        let (k, spot) = self.chosen().filter(|_| self.walk.on && self.walk.beside.is_none())?;
        let row = &self.built.as_ref()?.1.rows[k];
        match &spot.hit {
            Hit::Link(link) => Some(link.clone()),
            Hit::File(path, _) => Some(path.clone()),
            Hit::Copy(text) => Some(text.clone()),
            _ if copy_place(row).is_some() => {
                let id = row.id.clone();
                if matches!(row.body, Body::Step { .. }) { self.copy_item(&id) } else { self.copy_out(&id) }
                None
            }
            _ => Some(feed::words(row)).filter(|words| !words.is_empty()),
        }
    }

    /// Presses what is chosen.
    pub(super) fn press_chosen(&mut self, frame: &Frame) {
        let Some((k, spot)) = self.chosen() else { return };
        if self.off(&spot.hit) {
            return;
        }
        let place = self.place_in_window(frame, k, &spot);
        self.at_dots(frame, Some(&spot.hit));
        let had = self.wants.len();
        self.press(&spot.hit);
        self.menus_at(had, place);
    }

    /// A menu that a press asked for, of what it wants since there were `had`,
    /// stands at what was pressed, and not where the pointer rests.
    pub(super) fn menus_at(&mut self, had: usize, place: Rect) {
        for want in self.wants.iter_mut().skip(had) {
            if let Want::Pick(_, _, under @ None) = want {
                *under = Some(place);
            }
        }
    }

    /// The row and the place of what is chosen, as it is laid out now. What
    /// was pressed may be another thing there since, and its row gone: it is
    /// what stands in its place then.
    pub(super) fn chosen(&self) -> Option<(usize, Spot)> {
        let stop = self.walk.at.as_ref()?;
        let rows = &self.built.as_ref()?.1.rows;
        if let Some(k) = rows.iter().position(|row| row.id == stop.id && row.part == stop.part) {
            let mut all = self.spots_of(&rows[k]);
            let nth = all.iter().position(|spot| spot.hit == stop.hit).or_else(|| Some(stop.nth.min(all.len().checked_sub(1)?)));
            if let Some(nth) = nth {
                return Some((k, all.swap_remove(nth)));
            }
        }
        let k = rows.partition_point(|row| row.y + row.height < stop.y);
        let mut near = (k..rows.len().min(k + 12)).chain((k.saturating_sub(12)..k.min(rows.len())).rev());
        near.find_map(|k| Some((k, self.spots_of(&rows[k]).into_iter().next()?)))
    }

    /// From which height of the conversation to which is in sight, under the
    /// card of a find.
    pub(super) fn in_sight(&mut self, frame: &Frame) -> (f64, f64) {
        let (height, _) = self.settle(frame);
        let top = f64::from(frame.feed.y) / frame.scale - self.origin(frame, height);
        (top + self.under_card(frame), top + frame.height())
    }

    fn sees(&mut self, frame: &Frame, k: usize, spot: &Spot) -> bool {
        let (top, bottom) = self.in_sight(frame);
        let Some(row) = self.built.as_ref().and_then(|(_, built)| built.rows.get(k)) else { return false };
        let y = row.y + spot.at[1];
        y + spot.at[3] > top && y < bottom
    }

    /// Goes one on; whether there was one to go to. An arrow goes to what is
    /// in sight or close to it: past that the conversation moves, so that
    /// what stands between is read.
    pub(super) fn step(&mut self, frame: &Frame, way: Way) -> bool {
        let (top, bottom) = self.in_sight(frame);
        let from = self.chosen().filter(|(k, spot)| self.sees(frame, *k, spot));
        let Some((_, built)) = &self.built else { return false };
        let rows = built.rows.len();
        let start = match &from {
            Some((k, _)) => *k,
            None if way.on() => built.rows.partition_point(|row| row.y + row.height < top),
            None => built.rows.partition_point(|row| row.y < bottom).saturating_sub(1),
        };
        let line = from.as_ref().map(|(k, spot)| [spot.at[0] + built.rows[*k].x, spot.at[1] + built.rows[*k].y, spot.at[2], spot.at[3]]);
        let far = match way {
            Way::Next | Way::Before => f64::INFINITY,
            _ => ON,
        };
        let mut k = start;
        let mut came = None;
        while k < rows {
            // Far from the view its words are let go of, and laid out anew.
            self.materialize(k);
            let Some((_, built)) = &self.built else { break };
            let row = &built.rows[k];
            if way.on() && row.y > bottom + far || !way.on() && row.y + row.height < top - far {
                break;
            }
            let all = self.spots_of(row);
            let own = from.as_ref().filter(|(at, _)| *at == k).and_then(|(_, spot)| all.iter().position(|other| other.hit == spot.hit));
            let there = |spot: &Spot| [spot.at[0] + row.x, spot.at[1] + row.y, spot.at[2], spot.at[3]];
            let fits = |n: &usize| {
                let at = there(&all[*n]);
                let beside = line.is_some_and(|line| one_line(line, at));
                let past = own.is_none_or(|own| if way.on() { *n > own } else { *n < own });
                // Without one in sight it begins with one that is.
                let seen = line.is_some() || matches!(way, Way::Next | Way::Before) || at[1] + at[3] > top && at[1] < bottom;
                past && seen
                    && match way {
                        Way::Next | Way::Before => true,
                        Way::Under | Way::Over => !beside,
                        Way::Along | Way::Back => beside,
                    }
            };
            let mut order: Vec<usize> = (0..all.len()).collect();
            if !way.on() {
                order.reverse();
            }
            if let Some(n) = order.into_iter().find(fits) {
                // Up it is the first of that line, as down.
                let first = if way == Way::Over { (0..=n).find(|first| one_line(all[*first].at, all[n].at)).unwrap_or(n) } else { n };
                came = Some((k, first, all[first].clone()));
                break;
            }
            match if way.on() { k.checked_add(1) } else { k.checked_sub(1) } {
                Some(next) => k = next,
                None => break,
            }
        }
        let Some((k, nth, spot)) = came else { return false };
        let Some(row) = self.built.as_ref().and_then(|(_, built)| built.rows.get(k)) else { return false };
        let y = row.y + spot.at[1];
        self.walk.at = Some(Stop { id: row.id.clone(), part: row.part, hit: spot.hit.clone(), nth, y });
        self.sideways(k, &spot);
        // As far as it must, with a little of what is around it.
        let (from, to) = (y - FREE, y + spot.at[3] + FREE);
        let by = if from < top { from - top } else { (to - bottom).max(0.).min(from - top) };
        if by != 0. {
            self.moves(frame, by);
        }
        true
    }

    /// Moves a table under what is chosen in it, as far as that is out of
    /// its room.
    fn sideways(&mut self, k: usize, spot: &Spot) {
        let Some(row) = self.built.as_ref().and_then(|(_, built)| built.rows.get(k)) else { return };
        let Some(laid) = laid_of(row) else { return };
        let (x, y) = (spot.at[0] - text_left(row), spot.at[1] - text_top(row) + spot.at[3] / 2.);
        let Some((n, pan)) = laid.pans.iter().enumerate().find(|(_, pan)| (pan.y..pan.y + pan.height).contains(&y) && pan.most() > 0.) else { return };
        let by = if x < pan.x { x - pan.x } else { (x + spot.at[2] - pan.x - pan.room).max(0.).min(x - pan.x) };
        if by != 0. && matches!(spot.hit, Hit::Link(_) | Hit::File(..) | Hit::Part(..)) {
            let (most, count, key) = (pan.most(), laid.pans.len(), (row.id.clone(), row.part));
            let offsets = self.pans.entry(key).or_default();
            offsets.resize(count, 0.);
            offsets[n] = crate::between(offsets[n] + by, 0., most);
        }
    }

    fn place_in_window(&mut self, frame: &Frame, k: usize, spot: &Spot) -> Rect {
        let (height, _) = self.settle(frame);
        let origin = self.origin(frame, height);
        self.built.as_ref().and_then(|(_, built)| built.rows.get(k)).map_or(Rect::default(), |row| place(frame, origin, row, spot))
    }

    /// The ring around what is chosen; around the conversation where nothing
    /// in sight can be.
    pub(super) fn paint_walk(&self, frame: &Frame, p: &mut Paint<'_, '_>, t: &Theme, origin: f64) {
        if !self.walk.on || self.walk.beside.is_some() || !self.focused {
            return;
        }
        let rows = self.built.as_ref().map_or(&[][..], |(_, built)| &built.rows);
        match self.chosen().map(|(k, spot)| (place(frame, origin, &rows[k], &spot), corners(&rows[k], &spot.hit))) {
            Some((r, round)) if r.y + r.height > frame.feed.y && r.y < frame.feed.y + frame.feed.height => look::ring(p, drawn_in(r, frame.feed, p.px(4.)), round, t),
            _ => {
                let by = p.px(4.);
                look::ring(p, Rect { x: frame.feed.x + by, y: frame.feed.y + by, width: frame.feed.width - 2 * by, height: frame.feed.height - 2 * by }, 6., t);
            }
        }
    }

    /// What has the keyboard in the conversation, for the control channel.
    pub(super) fn describe_walk(&self, frame: &Frame, origin: f64, out: &mut String) {
        if !self.walk.on || self.walk.beside.is_some() {
            return;
        }
        let rows = self.built.as_ref().map_or(&[][..], |(_, built)| &built.rows);
        let _ = match self.chosen().map(|(k, spot)| (place(frame, origin, &rows[k], &spot), &rows[k].id, spot.name)) {
            Some((r, id, name)) => writeln!(out, "talk-keys {id} {} {} {} {} {}", r.x, r.y, r.width, r.height, name.replace('\n', "⏎")),
            None => writeln!(out, "talk-keys none 0 0 0 0"),
        };
    }
}

/// Where in the window it is.
pub(super) fn place(frame: &Frame, origin: f64, row: &Row, spot: &Spot) -> Rect {
    let px = |v: f64| (v * frame.scale).round() as i32;
    let [x, y, wide, high] = spot.at;
    Rect { x: frame.column.x + px(row.x + x), y: px(origin + row.y + y), width: px(wide), height: px(high) }
}

#[cfg(test)]
pub(super) mod tests {
    use super::super::feed::{Built, Opened};
    use super::super::found::tests::{all_runs, conversation, every_kind};
    use super::super::model::Conversation;
    use super::*;
    use crate::chat::js::J;
    use std::collections::BTreeSet;

    /// Its rows with every turn, step and thought open.
    fn rows(c: &Conversation, width: f64) -> Built {
        let all = || c.items.iter().map(|item| item.id.clone()).collect();
        let mut opened = Opened { turns: all(), steps: all(), thoughts: all(), ran: all(), ..Opened::default() };
        all_runs(c, &mut opened, width)
    }

    /// What that of every kind has not: files and a picture sent along, links,
    /// what ran in a turn and the pull request it opened, a message that could
    /// not be sent, and an answer so long that it is folded.
    fn the_rest() -> Conversation {
        let long = (1..=60).map(|n| format!("Paragraph {n} of the notes.")).collect::<Vec<_>>().join("\\n\\n");
        let mut c = conversation(&[
            r#"{"id":"u","kind":"user","at":1,"state":"sent","text":"Where are the notes?","files":[{"name":"notes.txt","path":"/orbit/notes.txt"},{"name":"list.png","path":"/orbit/list.png","type":"image/png","w":640,"h":400}]}"#,
            &format!(r#"{{"id":"x0","kind":"text","at":2,"text":"[The first](https://example.com/first) of them.\n\n{long}\n\n[The last](https://example.com/last) of them."}}"#),
            r#"{"id":"t","kind":"turn","at":3,"began":1000,"ms":72000,"end":"done","files":2,"add":14,"del":3,"ran":{"line":"passed","about":"tests","n":42,"runs":[{"step":"s2","kind":"tests","what":"cargo test","how":"passed","passed":42,"exit":0,"ms":72000}],"others":1},"pulls":[{"url":"https://github.com/team/orbit/pull/3","repo":"team/orbit","number":3}]}"#,
            r#"{"id":"s1","kind":"step","turn":"t","at":4,"verb":"read","title":"Read","what":"src/list.rs","state":"done"}"#,
            r#"{"id":"s2","kind":"step","turn":"t","at":5,"verb":"run","title":"Ran","what":"cargo test","out":"running 42 tests","state":"done","exit":0}"#,
            r#"{"id":"x","kind":"text","turn":"t","at":6,"text":"Read [the notes](https://example.com/notes), `src/list.rs:42` and [**all** of it](https://example.com/all)."}"#,
            r#"{"id":"u2","kind":"user","at":7,"state":"failed","text":"And the order?"}"#,
            r#"{"id":"f","kind":"text","at":8,"text":"The tour:\n\n![The tour](out/tour.mp4)\n\nAnd what was said.","media":[{"n":0,"file":"/orbit/out/tour.mp4","name":"tour.mp4","type":"video/mp4","play":"film","bytes":3145728,"ms":83000,"w":1920,"h":1080,"as":"out/tour.mp4"},{"n":1,"file":"/orbit/call.m4a","name":"call.m4a","type":"audio/mp4","play":"sound","bytes":90000,"as":"call.m4a"}]}"#,
        ]);
        c.apply(&J::parse(r#"{"n":2,"state":{"can":["instead"],"pulls":[{"url":"https://github.com/team/orbit/pull/3","repo":"team/orbit","number":3,"own":true,"title":"Keep the list in its order","state":"open","base":"main","head":"a1","add":64,"del":12,"checks":{"of":5,"passed":5,"failed":0,"running":0},"next":"merge","methods":["squash","merge"]}]}}"#).unwrap());
        c
    }

    /// Whatever a press finds anywhere in a row, the keyboard stops at once,
    /// by its name and where the press counts.
    #[test]
    fn the_keyboard_stops_once_at_each_thing_the_pointer_finds_in_a_row() {
        let mut met = BTreeSet::new();
        for (c, width) in [every_kind(), the_rest()].iter().flat_map(|c| [300., 760.].map(|width| (c, width))) {
            for row in &rows(c, width).rows {
                let of = format!("{} {} at {width}", row.id, row.part);
                let all = spots(row, &[]);
                for (k, spot) in all.iter().enumerate() {
                    let [x, y, wide, high] = spot.at;
                    assert!(!spot.name.trim().is_empty() && wide > 0. && high > 0., "{of}: {spot:?}");
                    assert!(all[..k].iter().all(|other| other.hit != spot.hit), "{of}: twice {spot:?}");
                    let meets = |n: i32| inside(row, 0, x + wide * f64::from(n) / 8., y + high / 2., &[]).as_ref() == Some(&spot.hit);
                    assert!((0..=8).any(meets), "{of}: nothing is pressed at {spot:?}");
                }
                // The Copy in a step that opens is with its line, of which
                // that is what the keys for Copy take.
                let not_met = |hit: &Hit| match hit {
                    Hit::Text(_) => true,
                    Hit::Act(Act::Copy(_)) => row.act.is_some(),
                    // Pulled by the pointer alone: for the keys the box has
                    // its lines for more.
                    Hit::Grip(_) => true,
                    _ => false,
                };
                let from = if matches!(row.body, Body::Bubble { .. }) { -240. } else { 0. };
                let along = (0..).map(|n| from + 8. * f64::from(n)).take_while(|x| *x <= row.width + 4.);
                let down = (row.height / 120.).max(6.);
                for y in (0..).map(|n| 1. + down * f64::from(n)).take_while(|y| *y < row.height) {
                    for hit in along.clone().filter_map(|x| inside(row, 0, x, y, &[])).filter(|hit| !not_met(hit)) {
                        assert!(all.iter().any(|spot| spot.hit == hit), "{of}: {hit:?} is not among {all:?}");
                        met.insert(format!("{hit:?}").split(['(', ' ']).next().unwrap_or_default().to_owned());
                    }
                }
            }
        }
        // Of each of these there was one; a diagram has its own among them.
        assert_eq!(met.into_iter().collect::<Vec<_>>(), ["Act", "Copy", "File", "Film", "Link", "Page", "Part", "Picture", "Read"]);
    }

    #[test]
    fn what_a_folded_text_hides_is_reached_once_it_is_shown_whole() {
        let c = the_rest();
        let links = |opened: &mut Opened| {
            let built = all_runs(&c, opened, 620.);
            let row = built.rows.iter().find(|row| row.id == "x0" && row.part == 0).unwrap();
            spots(row, &[]).into_iter().filter_map(|spot| if let Hit::Link(to) = spot.hit { Some(to) } else { None }).collect::<Vec<_>>()
        };
        let mut opened = Opened::default();
        assert_eq!(links(&mut opened), ["https://example.com/first"]);
        opened.whole.insert("x0".into());
        assert_eq!(links(&mut opened), ["https://example.com/first", "https://example.com/last"]);
    }

    /// The words of one link are one, however each is written; and a picture
    /// that stands for others says how many.
    #[test]
    fn each_is_called_by_what_one_reads_there() {
        let built = rows(&the_rest(), 760.);
        let names = |id: &str, part: u8| spots(built.rows.iter().find(|row| row.id == id && row.part == part).unwrap(), &[]).into_iter().map(|spot| spot.name).collect::<Vec<_>>();
        assert_eq!(names("x", 0), ["the notes", "src/list.rs:42", "all of it"]);
        assert_eq!(names("x", 6)[..2], ["Copy", "Reply"]);
        assert_eq!(names("u", 2), ["list.png", "notes.txt"]);
        let more = feed::Chip { picture: true, more: 3, ..feed::Chip::default() };
        assert_eq!((named(&more), named(&feed::Chip::default())), ("3 more".into(), "Picture".into()));
    }

    #[test]
    fn a_line_is_gone_through_from_its_left_and_the_lines_from_the_top() {
        // A button beside lower words, and a sign among the words under them.
        let all = vec![[90., 0., 28., 28.], [50., 41., 20., 16.], [0., 40., 60., 18.], [0., 6., 60., 18.]];
        assert_eq!(in_order(all, |at| *at), [[0., 6., 60., 18.], [90., 0., 28., 28.], [0., 40., 60., 18.], [50., 41., 20., 16.]]);
    }

    #[test]
    fn a_ring_is_whole_at_the_edge_of_what_is_in_sight() {
        let (sight, at) = (Rect { x: 0, y: 100, width: 400, height: 300 }, |y, height| Rect { x: 10, y, width: 80, height });
        for (is, drawn) in [(at(372, 28), at(372, 24)), (at(372, 32), at(372, 24)), (at(200, 40), at(200, 40)), (at(98, 40), at(104, 34)), (at(300, 500), at(300, 500))] {
            assert_eq!(drawn_in(is, sight, 4), drawn);
        }
    }

    /// The chat of a Terminal can be made by itself on Linux alone.
    #[cfg(target_os = "linux")]
    pub(in crate::app::talk) mod drawn {
        use super::super::super::asking::tests::heard::hears;
        use super::super::super::long::drawn::{chat, draw, frame};
        use super::*;

        const BEGINS: &str = r#"{"hello":1,"epoch":"e1","chat":"c","name":"Claude Code","agent":"claude"}"#;
        const ASKED: &str = r#"{"id":"u","kind":"user","at":1,"state":"sent","text":"Where are the notes?"},{"id":"t","kind":"turn","at":2,"began":1000,"ms":72000,"end":"done","files":2,"add":14,"del":3},{"id":"s1","kind":"step","turn":"t","at":3,"verb":"read","title":"Read","what":"src/list.rs","state":"done"},{"id":"s2","kind":"step","turn":"t","at":4,"verb":"run","title":"Ran","what":"cargo test","out":"running 42 tests","state":"done","exit":0}"#;

        /// A chat with these items, in front.
        pub(in crate::app::talk) fn with_items(items: &str) -> Talk {
            let mut talk = chat(&[BEGINS.into(), format!(r#"{{"n":1,"set":[{items}]}}"#), r#"{"n":1,"ready":true}"#.into()]);
            talk.focused = true;
            draw(&mut talk);
            talk
        }

        /// One that answered with two links, after two steps of work that
        /// changed two files.
        pub(in crate::app::talk) fn answered() -> Talk {
            with_items(&format!(r#"{ASKED},{{"id":"x","kind":"text","turn":"t","at":5,"text":"Read [the notes](https://example.com/notes) and [its order](https://example.com/order)."}}"#))
        }

        /// Does something with a chat as its window does, and draws it.
        pub(in crate::app::talk) fn with<T>(talk: &mut Talk, does: impl FnOnce(&mut Talk, &Frame) -> T) -> T {
            let came = {
                let _size = crate::app::talk::size::held();
                let frame = frame(talk);
                does(talk, &frame)
            };
            draw(talk);
            came
        }

        /// A key while the conversation, or what is around it, has the
        /// keyboard; whether it was theirs.
        pub(in crate::app::talk) fn presses(talk: &mut Talk, code: u16, modifiers: usize) -> bool {
            let key = Key { kind: Some(KeyKind::Down), code, modifiers, ..Key::default() };
            with(talk, |talk, frame| talk.walk_key(frame, &key, true))
        }

        /// What has the keyboard there, as the control channel tells it.
        pub(in crate::app::talk) fn keys(talk: &mut Talk) -> String {
            let mut said = String::new();
            with(talk, |talk, frame| {
                let (height, _) = talk.settle(frame);
                let origin = talk.origin(frame, height);
                talk.describe_walk(frame, origin, &mut said);
                talk.describe_beside(frame, &mut said);
            });
            said.trim_end().to_owned()
        }

        /// The keyboard goes to the conversation; whether it takes it.
        fn enters(talk: &mut Talk) -> bool {
            with(talk, |talk, frame| talk.walk(frame))
        }

        /// What is chosen in the conversation: of which item, and how it is
        /// called.
        fn at(talk: &Talk) -> (String, String) {
            let (k, spot) = talk.chosen().unwrap();
            (talk.built.as_ref().unwrap().1.rows[k].id.clone(), spot.name)
        }

        fn in_sight(talk: &mut Talk) -> bool {
            with(talk, |talk, frame| {
                let (k, spot) = talk.chosen().unwrap();
                talk.sees(frame, k, &spot)
            })
        }

        /// Presses a key that is the conversation's, and what is chosen then
        /// is of `item` and called so, or begins with that.
        fn goes(talk: &mut Talk, code: u16, item: &str, name: &str) {
            let was = at(talk);
            assert!(presses(talk, code, 0));
            let (of, called) = at(talk);
            assert!(of == item && called.starts_with(name), "{code:#x} from {was:?} leads to {called:?} of {of}, not to {name:?} of {item}");
        }

        #[test]
        fn the_arrows_lead_from_line_to_line_open_what_is_folded_and_return_presses() {
            let mut talk = answered();
            assert!(!talk.walks() && enters(&mut talk) && talk.walks());
            // Nearest to the field it begins: under the answer.
            assert_eq!(at(&talk), ("x".into(), "Copy".into()));
            goes(&mut talk, LEFT, "t", "2 files");
            goes(&mut talk, UP, "x", "the notes");
            goes(&mut talk, RIGHT, "x", "its order");
            assert_eq!(talk.copied_there().as_deref(), Some("https://example.com/order"));
            goes(&mut talk, RETURN, "x", "its order");
            assert!(matches!(talk.wants.last(), Some(Want::Open(1, to)) if to == "https://example.com/order"), "{:?}", talk.wants);
            // The turn is shut: there ← does nothing, and → opens it.
            goes(&mut talk, UP, "t", "Worked for 1 m 12 s");
            goes(&mut talk, LEFT, "t", "Worked for 1 m 12 s");
            assert!(!talk.opened.turns.contains("t"));
            goes(&mut talk, RIGHT, "t", "Worked for 1 m 12 s");
            assert!(talk.opened.turns.contains("t"));
            goes(&mut talk, DOWN, "s1", "Copy");
            goes(&mut talk, DOWN, "s2", "Ran cargo test");
            goes(&mut talk, RIGHT, "s2", "Ran cargo test");
            assert!(talk.opened.steps.contains("s2"));
            goes(&mut talk, DOWN, "s2", "Copy Output");
            goes(&mut talk, UP, "s2", "Ran cargo test");
            goes(&mut talk, LEFT, "s2", "Ran cargo test");
            assert!(!talk.opened.steps.contains("s2"));
            // Return and Space open it as well, once however long they are
            // held.
            goes(&mut talk, SPACE, "s2", "Ran cargo test");
            let held = Key { kind: Some(KeyKind::Down), code: RETURN, repeat: true, ..Key::default() };
            assert!(with(&mut talk, |talk, frame| talk.walk_key(frame, &held, true)));
            assert!(talk.opened.steps.contains("s2"));
        }

        #[test]
        fn what_is_written_goes_to_the_field_and_the_conversation_remembers_where_it_was() {
            let mut talk = answered();
            enters(&mut talk);
            goes(&mut talk, UP, "x", "the notes");
            assert!(presses(&mut talk, ESCAPE, 0) && !talk.walks() && keys(&mut talk).is_empty());
            assert!(!presses(&mut talk, DOWN, 0), "the field’s own again");
            assert!(enters(&mut talk) && at(&talk).1 == "the notes");
            let letter = Key { kind: Some(KeyKind::Down), characters: "a".into(), text: "a".into(), ..Key::default() };
            assert!(!with(&mut talk, |talk, frame| talk.walk_key(frame, &letter, true)) && !talk.walks());
            // More comes meanwhile, and it stays at the same.
            assert!(enters(&mut talk));
            hears(&mut talk, &[r#"{"n":2,"set":[{"id":"u2","kind":"user","at":6,"state":"sent","text":"And the order?"}]}"#.into()]);
            draw(&mut talk);
            assert_eq!(at(&talk), ("x".into(), "the notes".into()));
            // Not while another field of the chat’s is written in.
            talk.walk_off();
            talk.start_renaming();
            assert!(!enters(&mut talk) && !talk.walks());
        }

        #[test]
        fn an_arrow_moves_on_to_what_is_far_and_tab_goes_there_at_once() {
            let long = (1..=80).map(|n| format!("Paragraph {n} of the notes.")).collect::<Vec<_>>().join("\\n\\n");
            let mut talk = with_items(&format!(r#"{ASKED},{{"id":"x","kind":"text","turn":"t","at":5,"text":"{long}"}}"#));
            enters(&mut talk);
            goes(&mut talk, LEFT, "t", "2 files");
            // What is said between is read on the way, and not leapt over.
            let mut moves = 0;
            loop {
                let before = talk.top;
                assert!(presses(&mut talk, UP, 0));
                if at(&talk).1.starts_with("Worked for") {
                    break;
                }
                moves += 1;
                assert!((before - talk.top - ON).abs() < 0.01 || talk.top <= 0., "{moves}: from {before} to {}", talk.top);
                assert!(moves < 60);
            }
            assert!(moves > 10 && in_sight(&mut talk), "{moves}");
            goes(&mut talk, TAB, "t", "2 files");
            assert!(in_sight(&mut talk));
            assert!(presses(&mut talk, TAB, modifiers::SHIFT));
            assert!(at(&talk).1.starts_with("Worked for") && in_sight(&mut talk));
            // Where one has gone on otherwise, it is from what is in sight.
            goes(&mut talk, TAB, "t", "2 files");
            assert!(presses(&mut talk, HOME, 0) && !talk.follow && talk.top <= 0.);
            goes(&mut talk, DOWN, "u", "");
            assert!(presses(&mut talk, END, 0) && talk.follow);
            goes(&mut talk, UP, "x", "Copy");
        }
    }
}
