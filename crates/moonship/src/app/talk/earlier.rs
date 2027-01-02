//! Earlier messages come by themselves as somebody goes up to them, the
//! sooner the faster they go. Over the first of those held it says that more
//! come, or that they could not be loaded, with a button that asks again; a
//! turn says the same of its steps, in their place.

use super::feed::{Act, Body, DIVIDER, Row};
use super::view::{Frame, Hit, Talk, far};
use crate::app::card::{Paint, tint};
use crate::app::glyphs::Style;
use crate::app::icons::Icon;
use crate::app::look::{self, State};
use crate::app::renderer::Align;
use crate::app::sidebar::Rect;
use crate::app::theme::Theme;
use crate::chat::js::J;
use std::fmt::Write as _;
use std::time::{Duration, Instant};

/// How long it may take until what was asked for says that it is coming, and
/// until it counts as not to be had. What comes later than that is taken.
const SLOW: Duration = Duration::from_millis(300);
const LONG: Duration = Duration::from_secs(10);

/// The room over the first message held while there are earlier ones, in
/// points.
const OVER: f64 = DIVIDER + 8.;

const COMES: &str = "Loading earlier messages";
const FAILED: &str = "Could not load earlier messages.";
const AGAIN: &str = "Try Again";
/// The button, how high it is and how far from the words, in points.
const BUTTON: f64 = 24.;
const GAP: f64 = 10.;

/// How fast somebody goes counts up to so many points a second, and that they
/// go on so for so many seconds.
const FASTEST: f64 = 8_000.;
const AHEAD: f64 = 0.6;
/// It is measured over so many milliseconds at least; and who does not move
/// for so long stands.
const SAMPLE: f64 = 8.;
const STILL: f64 = 400.;

/// A request on its way.
#[derive(Debug)]
pub(super) struct Awaited {
    pub key: String,
    /// Since when what it is for is awaited, and this part of it.
    pub since: Instant,
    asked: Instant,
}

impl Awaited {
    pub fn new(key: String, since: Instant) -> Awaited {
        Awaited { key, since, asked: Instant::now() }
    }

    pub fn slow(&self) -> bool {
        self.since.elapsed() >= SLOW
    }

    pub fn long(&self) -> bool {
        self.asked.elapsed() >= LONG
    }

    /// For tests: so long ago.
    #[cfg(test)]
    pub fn ago(&mut self, by: Duration) {
        (self.since, self.asked) = (self.since - by, self.asked - by);
    }
}

/// Since when something is awaited that a press asked for: it says so at once.
pub(super) fn pressed() -> Instant {
    Instant::now().checked_sub(SLOW).unwrap_or_else(Instant::now)
}

/// What stands over the first message held.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(super) enum Stands {
    #[default]
    Nothing,
    Comes,
    Failed,
}

#[derive(Debug, Default)]
pub(super) struct Earlier {
    /// The request for a page of them.
    asked: Option<Awaited>,
    /// Since when they are awaited, one page after another.
    since: Option<Instant>,
    /// The keys of those given up, which may be answered yet.
    late: Vec<String>,
    /// They could not be loaded: nobody asks for them until a person does, or
    /// the chat is connected anew.
    refused: bool,
    /// Who was on their way further up is taken to where that is said.
    shows: bool,
    /// They were on their way to the beginning, and had moved the view so
    /// often by then.
    to_top: Option<u64>,
    stands: Stands,
    speed: Speed,
}

impl Earlier {
    /// The chat is connected, or tells its conversation anew: what could not
    /// be loaded can be asked for.
    pub fn anew(&mut self) {
        self.refused = false;
    }

    /// For tests: a page is on its way under that key.
    #[cfg(test)]
    pub fn awaits(&mut self, key: &str) {
        self.asked = Some(Awaited::new(key.to_owned(), Instant::now()));
    }

    #[cfg(test)]
    pub fn awaited(&self) -> Option<&str> {
        self.asked.as_ref().map(|asked| asked.key.as_str())
    }
}

/// How fast somebody goes up through the conversation, in points a second.
#[derive(Debug, Default)]
struct Speed {
    /// Up to when it was measured, how far they went since then, and how fast
    /// they went before.
    at: Option<Instant>,
    by: f64,
    up: f64,
}

impl Speed {
    /// The view moved `by` points down, or up for less than none.
    fn moved(&mut self, by: f64, now: Instant) {
        let ms = self.at.map_or(f64::INFINITY, |at| now.saturating_duration_since(at).as_secs_f64() * 1000.);
        if ms > STILL {
            *self = Speed { at: Some(now), by: 0., up: 0. };
            return;
        }
        self.by -= by;
        if ms < SAMPLE {
            return;
        }
        // One jump of a wheel is not yet a speed.
        self.up = self.up * 0.6 + self.by / ms * 1000. * 0.4;
        (self.at, self.by) = (Some(now), 0.);
    }

    fn at(&self, now: Instant) -> f64 {
        let goes = self.at.is_some_and(|at| now.saturating_duration_since(at).as_secs_f64() * 1000. <= STILL);
        if goes { self.up } else { 0. }
    }
}

/// How near the first message held the view of a feed `room` high comes until
/// earlier ones are asked for, `up` as fast: they are to be there before the
/// view is. What is held is `scrolls` higher than the view; most of that is
/// gone through first, as one page is much of a short conversation.
fn near(room: f64, scrolls: f64, up: f64) -> f64 {
    let least = (1.25 * room).max(700.);
    let ahead = least + up.clamp(0., FASTEST) * AHEAD;
    ahead.min((3. * room).max(2_400.)).min(0.65 * scrolls).max(least)
}

/// Where the words of what could not be loaded and their button stand in a
/// line `width` points wide: from its left, and how wide. The words give way.
fn places(words: &str, width: f64) -> [(f64, f64); 2] {
    let button = f64::from(look::small_wide(AGAIN, 1.)) + 2.;
    let said = (Style::Note.wide(words) + 4.).min((width - GAP - button).max(0.));
    let left = ((width - said - GAP - button) / 2.).max(0.);
    [(left, said), (left + said + GAP, button)]
}

/// Where the button stands in such a line, from its left and its top.
pub(super) fn button_in(words: &str, width: f64) -> [f64; 4] {
    let (left, wide) = places(words, width)[1];
    [left, (DIVIDER - BUTTON) / 2., wide, BUTTON]
}

/// Whether a point of such a line, from its left and its top, is on the
/// button.
pub(super) fn on_button(words: &str, width: f64, (x, y): (f64, f64)) -> bool {
    let (left, wide) = places(words, width)[1];
    (left..=left + wide).contains(&x) && ((DIVIDER - BUTTON) / 2. ..=(DIVIDER + BUTTON) / 2.).contains(&y)
}

fn button(words: &str, r: Rect, scale: f64) -> Rect {
    let px = |v: f64| (v * scale).round() as i32;
    let (left, wide) = places(words, f64::from(r.width) / scale)[1];
    Rect { x: r.x + px(left), y: r.y + (r.height - px(BUTTON)) / 2, width: px(wide), height: px(BUTTON) }
}

/// Draws in the middle of `r` that something could not be loaded, with the
/// button that asks again.
pub(super) fn paint_failed(p: &mut Paint<'_, '_>, t: &Theme, r: Rect, words: &str, state: State) {
    let (left, wide) = places(words, f64::from(r.width) / p.scale)[0];
    p.text(Rect { x: r.x + p.px(left), width: p.px(wide), ..r }, words, Style::Note, Align::Center, t.chrome.secondary);
    let b = button(words, r, p.scale);
    look::small(p, b, AGAIN, state, t);
}

/// Where that button stands, for the description of a line at `r`.
pub(super) fn describe_failed(id: &str, r: Rect, words: &str, off: bool, scale: f64, out: &mut String) {
    let b = button(words, r, scale);
    let _ = writeln!(out, "talk-again {id} {} {} {} {} {AGAIN}{}", b.x, b.y, b.width, b.height, if off { " off" } else { "" });
}

/// Draws a break in the middle of `r`: the ring at `spin` while it is under
/// way, its words, and a short rule on each side that fades toward them.
pub(super) fn paint_divider(p: &mut Paint<'_, '_>, t: &Theme, r: Rect, words: &str, spin: Option<u8>) {
    let c = &t.chrome;
    let px = |v: f64| (v * p.scale).round() as i32;
    let lead = if spin.is_some() { px(22.) } else { 0 };
    let wide = (px(Style::Note.wide(words) + 8.) + lead).min(r.width - px(80.)).max(0);
    let left = r.x + (r.width - wide) / 2;
    let mid = r.y + r.height / 2;
    let ring = px(16.);
    if let Some(spin) = spin {
        p.sized(Rect { x: left, y: mid - ring / 2, width: ring, height: ring }, Icon::Spinner(spin), 13., t.accent());
    }
    p.text(Rect { x: left + lead, width: wide - lead, ..r }, words, Style::Note, Align::Center, if spin.is_some() { c.secondary } else { c.tertiary });
    paint_rules(p, t, left, left + wide, mid);
}

/// A short rule on each side of what stands from `left` to `right`, which
/// fades toward its ends.
pub(super) fn paint_rules(p: &mut Paint<'_, '_>, t: &Theme, left: i32, right: i32, mid: i32) {
    let (rule, gap, thin) = (p.px(28.), p.px(10.), p.px(1.).max(1));
    for (k, from) in [(0, left - gap - rule), (1, right + gap)] {
        for s in 0..7 {
            let part = rule / 7;
            let alpha = (0x40 * (if k == 0 { s + 1 } else { 7 - s }) / 7) as u8;
            p.fill(Rect { x: from + s * part, y: mid, width: part + 1, height: thin }, 0., tint(t.chrome.label, alpha));
        }
    }
}

impl Talk {
    /// The room over the first message held, in points: under the card of the
    /// find, and for what is said of earlier ones while there are any.
    pub(super) fn room_over(&self, frame: &Frame) -> f64 {
        self.under_card(frame) + if self.conv.more { OVER } else { 0. }
    }

    /// Whether there are earlier ones to ask for, and somebody to ask.
    pub(super) fn has_older(&self) -> bool {
        self.conv.more && self.line.is_some() && self.lost.is_none() && !self.earlier.refused
    }

    /// Whether the chat is without its line for so long that it says so.
    pub(super) fn cut_off(&self) -> bool {
        self.lost.is_some() && self.lost_at.is_none()
    }

    /// The person moved the view `by` points down, or up.
    pub(super) fn sped(&mut self, by: f64) {
        self.earlier.speed.moved(by, Instant::now());
    }

    /// Asks for older items when the view nears the top of those held, or
    /// what its find bar says is not in them.
    pub fn older(&mut self, frame: &Frame) {
        if !self.inner {
            self.lets_go(frame);
        }
        self.complete();
        self.ask_messages();
        if self.earlier.asked.is_some() || !self.has_older() {
            return;
        }
        let scrolls = self.built.as_ref().map_or(0., |(_, built)| built.height - frame.height());
        let near = near(frame.height(), scrolls, self.earlier.speed.at(Instant::now()));
        let far = self.goes_further();
        let first = self.conv.first().map(|first| first.id.clone());
        let Some(first) = first.filter(|_| far || self.find.as_ref().is_some_and(super::find::Find::seeks) || self.another_page(self.top > near)) else {
            self.earlier.since = None;
            return;
        };
        let count = if far { crate::chat::PAGE_MAX as u64 } else { 60 };
        let key = self.ask(J::obj().with("do", "page").with("before", first).with("count", count).with("folded", true));
        let since = *self.earlier.since.get_or_insert_with(Instant::now);
        self.earlier.asked = Some(Awaited::new(key, since));
        self.wakes_for_awaited();
    }

    /// The window looks again once what was just asked for is slow, and once
    /// it takes too long.
    pub(super) fn wakes_for_awaited(&self) {
        for by in [SLOW, LONG] {
            self.waker.wake_after(by + Duration::from_millis(5));
        }
    }

    /// Whether somebody goes to what is further up than all that is held: a
    /// message, the beginning, where they were, a match of the find.
    fn goes_further(&self) -> bool {
        self.reading.bring.as_ref().is_some_and(|id| far(&self.conv, id)) || self.place.goes_to_top() || self.back_is_far() || self.find_page().is_some_and(|(page, _)| page)
    }

    /// Takes in what came for a page asked for `before` an item; whether
    /// anything did. None where `key` is of no such request.
    pub(super) fn earlier_told(&mut self, key: &str, before: Option<&str>, answer: &J) -> Option<bool> {
        let late = self.earlier.late.iter().position(|late| late == key).map(|at| self.earlier.late.remove(at));
        if self.earlier.asked.take_if(|asked| asked.key == key).is_none() && late.is_none() {
            return None;
        }
        // Asked for again on another connection it can be of an epoch before:
        // what it brings does not reach to where the part held now begins.
        if self.conv.first().map(|first| first.id.as_str()) != before {
            return Some(false);
        }
        if answer.get("error").is_some() {
            self.earlier_fail();
            return Some(false);
        }
        self.earlier.refused = false;
        Some(self.conv.older(answer).items)
    }

    /// Earlier messages could not be loaded. Whoever goes further up than
    /// those held comes as far as that goes, where it says so.
    fn earlier_fail(&mut self) {
        self.earlier.shows = self.goes_further() && !self.back_is_far();
        self.earlier.to_top = self.place.goes_to_top().then(|| self.place.moves());
        (self.earlier.refused, self.earlier.since) = (true, None);
        self.place.ends_here();
    }

    /// What says over the first message held that it could not load those
    /// before is where somebody is taken who was on their way there.
    pub(super) fn shows_earlier(&mut self) -> bool {
        std::mem::take(&mut self.earlier.shows)
    }

    /// Whether something else stands over the first message held from now on.
    pub(super) fn earlier_stands(&mut self) -> bool {
        if self.lost.is_none()
            && let Some(asked) = self.earlier.asked.take_if(|asked| asked.long())
        {
            self.earlier.late.push(asked.key);
            self.earlier_fail();
        }
        let awaited = self.earlier.asked.as_ref();
        let now = if !self.conv.more {
            Stands::Nothing
        } else if self.earlier.refused || self.cut_off() && (awaited.is_some() || !self.follow) {
            Stands::Failed
        } else if awaited.is_some_and(Awaited::slow) {
            Stands::Comes
        } else {
            Stands::Nothing
        };
        std::mem::replace(&mut self.earlier.stands, now) != now
    }

    /// What could not be loaded is asked for again, as somebody pressed the
    /// button that offers it: the steps of a turn, or earlier messages, and
    /// from there on what they wanted there.
    pub(super) fn load_again(&mut self, turn: Option<&str>) {
        if let Some(turn) = turn {
            self.turn_again(turn);
            return;
        }
        let to_top = self.earlier.to_top.take() == Some(self.place.moves());
        let bring = self.reading.bring.take();
        self.earlier.anew();
        self.earlier.since = Some(pressed());
        self.place.moved();
        self.place.go_to_top(to_top);
        self.reading.bring = bring;
        if let Some(find) = &mut self.find {
            find.comes |= find.current().is_some_and(|(id, _)| self.conv.get(id).is_none());
        }
    }

    /// Where it is said over the first message held, which begins at
    /// `origin`, in points; in pixels. None while it is out of sight, or
    /// nothing stands there.
    fn earlier_place(&self, frame: &Frame, origin: f64) -> Option<Rect> {
        let px = |v: f64| (v * frame.scale).round() as i32;
        let r = Rect { x: frame.column.x, y: px(origin - OVER), width: frame.column.width, height: px(DIVIDER) };
        (self.earlier.stands != Stands::Nothing && r.y + r.height > frame.feed.y && r.y < frame.feed.y + frame.feed.height).then_some(r)
    }

    /// Draws it; whether it turns.
    pub(super) fn paint_earlier(&self, frame: &Frame, p: &mut Paint<'_, '_>, t: &Theme, origin: f64, spin: u8) -> bool {
        let Some(r) = self.earlier_place(frame, origin) else { return false };
        if self.earlier.stands == Stands::Comes {
            paint_divider(p, t, r, COMES, Some(spin));
            return true;
        }
        let lit = matches!(&self.hover, Some(Hit::Act(Act::Again(None))));
        paint_failed(p, t, r, FAILED, State::hover(lit).off(self.lost.is_some()));
        false
    }

    /// The button there under a point, in pixels.
    pub(super) fn earlier_at(&self, frame: &Frame, origin: f64, x: f64, y: f64) -> Option<Hit> {
        let r = self.earlier_place(frame, origin).filter(|_| self.earlier.stands == Stands::Failed)?;
        let at = ((x - f64::from(r.x)) / frame.scale, (y - f64::from(r.y)) / frame.scale);
        on_button(FAILED, f64::from(r.width) / frame.scale, at).then_some(Hit::Act(Act::Again(None)))
    }

    /// Where that button is, in pixels, while it stands there.
    pub(super) fn earlier_button(&self, frame: &Frame, origin: f64) -> Option<Rect> {
        let r = self.earlier_place(frame, origin).filter(|_| self.earlier.stands == Stands::Failed)?;
        let px = |v: f64| (v * frame.scale).round() as i32;
        let [x, y, wide, high] = button_in(FAILED, f64::from(r.width) / frame.scale);
        Some(Rect { x: r.x + px(x), y: r.y + px(y), width: px(wide), height: px(high) })
    }

    pub(super) fn describe_earlier(&self, frame: &Frame, origin: f64, out: &mut String) {
        let Some(r) = self.earlier_place(frame, origin) else { return };
        let words = if self.earlier.stands == Stands::Comes { COMES } else { FAILED };
        let _ = writeln!(out, "talk-earlier {} {} {} {} {} {words}", self.terminal, r.x, r.y, r.width, r.height);
        if self.earlier.stands == Stands::Failed {
            describe_failed(&self.terminal.to_string(), r, FAILED, self.lost.is_some(), frame.scale, out);
        }
    }
}

/// The row that says in the place of a turn's steps that they could not be
/// loaded.
pub(super) fn unloaded(row: &Row) -> bool {
    matches!(row.body, Body::Unloaded)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn earlier_messages_are_asked_for_the_sooner_the_faster_somebody_goes_up() {
        // Who stands, or goes down, comes as near as a view and a quarter.
        assert_eq!([(800., 0.), (400., 0.), (800., -4_000.)].map(|(room, up)| near(room, 20_000., up)), [1_000., 700., 1_000.]);
        // What a page takes to come is gone by then, up to three views.
        assert_eq!([500., 1_000., 2_000., 8_000., 60_000.].map(|up| near(800., 20_000., up)), [1_300., 1_600., 2_200., 2_400., 2_400.]);
        assert_eq!(near(1_200., 20_000., 8_000.), 3_600.);
        // Of a short conversation most is gone through first, but it is never
        // later than for who stands.
        assert_eq!([3_000., 2_000., 300.].map(|scrolls| near(800., scrolls, 8_000.)), [1_950., 1_300., 1_000.]);
    }

    #[test]
    fn how_fast_somebody_goes_is_of_what_they_did_just_now() {
        let began = Instant::now();
        let at = |ms: u64| began + Duration::from_millis(ms);
        let mut speed = Speed::default();
        // The first move says nothing yet: nobody knows since when it goes.
        speed.moved(-60., at(0));
        assert_eq!(speed.at(at(0)), 0.);
        for k in 1..=30 {
            speed.moved(-32., at(k * 16));
        }
        let up = speed.at(at(480));
        assert!((1_990. ..=2_000.).contains(&up), "{up}");
        // Several moves within one sample are one.
        let mut parts = Speed::default();
        parts.moved(0., at(0));
        for k in 1..=30 {
            parts.moved(-16., at(k * 16 - 8 + 1));
            parts.moved(-16., at(k * 16));
        }
        assert!((1_900. ..=2_100.).contains(&parts.at(at(480))), "{}", parts.at(at(480)));
        // Down it is less than none; and who rests stands.
        speed.moved(400., at(496));
        assert!(speed.at(at(496)) < 0.);
        assert_eq!((speed.at(at(896)) < 0., speed.at(at(897))), (true, 0.));
        speed.moved(-900., at(2_000));
        assert_eq!(speed.at(at(2_001)), 0.);
    }

    #[test]
    fn what_could_not_be_loaded_keeps_its_button_in_a_narrow_column() {
        for width in [720., 380., 240., 120.] {
            let [(left, said), (at, wide)] = places(FAILED, width);
            assert!(left >= 0. && said >= 0. && at + wide <= width + 0.01, "{width}: {left} {said} {at} {wide}");
            assert!(on_button(FAILED, width, (at + wide / 2., DIVIDER / 2.)) && !on_button(FAILED, width, (at - 4., DIVIDER / 2.)) && !on_button(FAILED, width, (at + 4., 1.)));
        }
        // Its words are whole where there is room for them, in the middle.
        let [(left, said), (at, wide)] = places(FAILED, 720.);
        assert!(said >= Style::Note.wide(FAILED) && (left - (720. - at - wide)).abs() < 0.01);
    }

    /// The chat of a Terminal can be made by itself on Linux alone.
    mod drawn {
        use super::super::super::asking::tests::heard::hears;
        use super::super::super::line::{Heard, Line};
        use super::super::super::long::{drawn::{chat, draw, frame, in_view}, told};
        use super::*;

        const MORE: &str = "The transcript of this conversation cannot be read.";

        /// A chat of `said` items whose last 60 are held, with somebody to
        /// ask for the rest; and all of them.
        fn begun(said: usize) -> (Talk, Vec<J>) {
            holding(said, 60)
        }

        /// The same with its last `items`.
        fn holding(said: usize, items: usize) -> (Talk, Vec<J>) {
            let lines = told(said, 4);
            let set = J::parse(&lines[1]).unwrap();
            let all = set.arr("set").to_vec();
            let held = all[all.len() - items..].to_vec();
            let hello = lines[0].replace(r#""from":1,"more":false"#, &format!(r#""from":{},"more":true"#, held[0].num("at").unwrap()));
            let mut talk = chat(&[hello, set.with("set", J::Arr(held)).text(), lines[2].clone()]);
            talk.line = Some(Line::mute());
            (talk, all)
        }

        /// The pages asked for and not answered, the last at the end.
        fn asked(talk: &Talk) -> Vec<J> {
            talk.asked.iter().map(|(_, request)| request).filter(|request| request.str("do") == Some("page")).cloned().collect()
        }

        /// `asked` as the program answers it of `all`.
        fn answer(talk: &mut Talk, all: &[J], asked: &J) {
            let at = all.iter().position(|item| item.str("id") == asked.str("before")).unwrap();
            let from = at.saturating_sub(asked.num("count").unwrap() as usize);
            let part = J::obj().with("from", all[from].num("at").unwrap()).with("left", J::obj());
            let said = J::obj().with("re", asked.str("key").unwrap()).with("items", J::Arr(all[from..at].to_vec())).with("more", from > 0).with("part", part);
            hears(talk, &[said.text()]);
            draw(talk);
        }

        fn refuse(talk: &mut Talk, asked: &J) {
            hears(talk, &[J::obj().with("re", asked.str("key").unwrap()).with("error", MORE).text()]);
            draw(talk);
        }

        /// What is said over the first message, and its button in pixels.
        fn says(talk: &mut Talk) -> (String, Option<(f64, f64)>) {
            let (frame, mut out) = (frame(talk), String::new());
            talk.describe(&frame, &mut out);
            let of = |name: &str| out.lines().find_map(|line| line.strip_prefix(name)).map(str::to_owned);
            let words = of("talk-earlier 1 ").map_or(String::new(), |line| line.splitn(5, ' ').last().unwrap().to_owned());
            let button = of("talk-again 1 ").map(|line| {
                let of: Vec<f64> = line.split(' ').take(4).map(|n| n.parse().unwrap()).collect();
                (of[0] + of[2] / 2., of[1] + of[3] / 2.)
            });
            (words, button)
        }

        fn press(talk: &mut Talk, (x, y): (f64, f64)) {
            let frame = frame(talk);
            let hit = talk.hit(&frame, x, y).unwrap();
            assert_eq!(hit, Hit::Act(Act::Again(None)));
            talk.press(&hit);
            draw(talk);
        }

        fn up(talk: &mut Talk, by: f64) {
            let frame = frame(talk);
            talk.scroll(&frame, by);
            draw(talk);
        }

        #[test]
        fn earlier_messages_that_could_not_be_loaded_say_so_and_come_as_one_asks_again() {
            let (mut talk, all) = begun(400);
            up(&mut talk, 1e6);
            let [page] = &asked(&talk)[..] else { panic!("{:?}", asked(&talk)) };
            // What comes in a moment says nothing; the room for it is there.
            assert_eq!((says(&mut talk), talk.top), ((String::new(), None), -OVER));
            let seen = in_view(&talk);
            talk.earlier.asked.as_mut().unwrap().ago(SLOW);
            draw(&mut talk);
            assert_eq!((says(&mut talk).0.as_str(), talk.turns), (COMES, true));
            // Refused, it says so, and nobody asks again by themself.
            refuse(&mut talk, page);
            assert_eq!(says(&mut talk).0, FAILED);
            assert!(talk.conv.more && !talk.turns && in_view(&talk) == seen, "{:?}", in_view(&talk));
            for by in [-300., 200., 1e6] {
                up(&mut talk, by);
            }
            assert_eq!(asked(&talk).len(), 0);
            let button = says(&mut talk).1.unwrap();
            press(&mut talk, button);
            let [page] = &asked(&talk)[..] else { panic!("{:?}", asked(&talk)) };
            assert_eq!((says(&mut talk).0.as_str(), page.num("count")), (COMES, Some(60.)));
            answer(&mut talk, &all, page);
            assert_eq!((says(&mut talk).0, talk.conv.items.len()), (String::new(), 120));
            // What was at the top is where it was.
            // The turn cut there has its line and its foot now:
            // its answer stands as it stood.
            let answer = seen.iter().find(|row| row.0.starts_with('a')).unwrap();
            assert!(in_view(&talk).contains(answer), "{:?} {seen:?}", in_view(&talk));
        }

        #[test]
        fn what_takes_ten_seconds_counts_as_not_to_be_had_until_it_comes() {
            let (mut talk, all) = begun(400);
            up(&mut talk, 1e6);
            let page = asked(&talk).remove(0);
            talk.earlier.asked.as_mut().unwrap().ago(LONG);
            assert!(talk.poll() && !talk.poll());
            draw(&mut talk);
            assert_eq!(says(&mut talk).0, FAILED);
            // Asked for again meanwhile, whichever comes first is taken, once.
            let button = says(&mut talk).1.unwrap();
            press(&mut talk, button);
            let second = asked(&talk).remove(1);
            answer(&mut talk, &all, &page);
            assert_eq!((says(&mut talk).0, talk.conv.items.len()), (String::new(), 120));
            hears(&mut talk, &[J::obj().with("re", second.str("key").unwrap()).with("error", MORE).text()]);
            draw(&mut talk);
            assert_eq!((says(&mut talk).0, talk.conv.items.len(), talk.conv.more), (String::new(), 120, true));
        }

        #[test]
        fn who_goes_further_up_comes_to_where_it_says_so_and_on_from_there() {
            type Goes = fn(&mut Talk);
            let (_, all) = begun(900);
            let ways: [(&str, Goes); 3] = [
                ("the beginning", |talk| {
                    let frame = frame(talk);
                    talk.scroll_top(&frame);
                }),
                ("a message of theirs", |talk| talk.reading.bring = Some("u3".into())),
                ("nowhere", |_| {}),
            ];
            for (what, goes) in ways {
                // So many that the end is far from the top in the letters of
                // every system.
                let (mut talk, _) = holding(900, if what == "nowhere" { 120 } else { 60 });
                let stood = talk.top;
                goes(&mut talk);
                draw(&mut talk);
                let pages = asked(&talk);
                if what == "nowhere" {
                    assert!(pages.is_empty() && talk.follow && talk.top == stood);
                    continue;
                }
                assert_eq!(pages[0].num("count"), Some(200.), "{what}");
                refuse(&mut talk, &pages[0]);
                assert_eq!((says(&mut talk).0.as_str(), talk.top, talk.follow), (FAILED, -OVER, false), "{what}");
                let button = says(&mut talk).1.unwrap();
                press(&mut talk, button);
                for _ in 0..9 {
                    let Some(page) = asked(&talk).pop() else { break };
                    answer(&mut talk, &all, &page);
                }
                let first = in_view(&talk).remove(0).0;
                assert_eq!(first, if what == "the beginning" { "u1" } else { "u3" }, "{what}");
                assert!(what != "the beginning" || talk.top == 0. && !talk.conv.more);
            }
        }

        #[test]
        fn without_its_line_a_chat_says_that_they_cannot_be_loaded_and_asks_again_once_it_is_back() {
            let (mut talk, all) = begun(400);
            let lost = || vec![Heard::Lost("The connection to the chat was lost.".into())];
            // At the end nothing more is said than over the field.
            talk.hear(lost());
            assert_eq!(talk.lost_yet(Instant::now() + Duration::from_secs(60)), Ok(true));
            draw(&mut talk);
            assert_eq!(says(&mut talk).0, "");
            up(&mut talk, 1e6);
            let (words, button) = says(&mut talk);
            assert_eq!(words, FAILED);
            // Its button waits for the line too.
            let (x, y) = button.unwrap();
            let frame = frame(&talk);
            assert!(talk.hit(&frame, x, y).is_none() && asked(&talk).is_empty());
            talk.hear(vec![Heard::Open]);
            draw(&mut talk);
            assert_eq!(says(&mut talk).0, "");
            let page = asked(&talk).remove(0);
            // Lost for a moment as it is awaited, it says nothing of it.
            talk.hear(lost());
            draw(&mut talk);
            assert_eq!(says(&mut talk).0, "");
            talk.hear(vec![Heard::Open]);
            answer(&mut talk, &all, &page);
            assert_eq!(talk.conv.items.len(), 120);
        }

        #[test]
        fn who_goes_up_fast_has_the_next_ones_asked_for_sooner() {
            let (mut talk, _) = holding(400, 240);
            let far = |talk: &Talk| near(frame(talk).height(), 1e6, 0.);
            // A little further from the first than one who reads comes near.
            let up_to = far(&talk) + 500.;
            let by = talk.top - up_to;
            up(&mut talk, by);
            talk.earlier.speed = Speed::default();
            draw(&mut talk);
            // What came into view on the way is as high as it is.
            let stood = talk.top;
            assert!(asked(&talk).is_empty() && stood > far(&talk), "{stood} {}", far(&talk));
            // The same place, as they come there with a flick.
            let began = Instant::now().checked_sub(Duration::from_millis(160)).unwrap();
            for k in 0..=10 {
                talk.earlier.speed.moved(-60., began + Duration::from_millis(k * 16));
            }
            draw(&mut talk);
            assert_eq!((asked(&talk).len(), talk.top), (1, stood));
        }
    }
}
