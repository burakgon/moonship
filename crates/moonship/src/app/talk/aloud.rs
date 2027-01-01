//! What is read aloud of a chat (`app::aloud`), in it: its block and its word
//! lit under the words, the view that goes along with it, a press on a word,
//! which reads on from there, and the bar over the field.
//!
//! The rules by which the view goes along are those of T3 Code's
//! `readAloudFollow.ts`, under the MIT License: see LICENSE-T3CODE.

use super::composer::Press;
use super::feed::{Body, Row};
use super::text::{self, Laid};
use super::view::{Frame, Grain, Point, Talk, Want, intersect, laid_of, shift, src_at, text_left, text_top, x_at};
use crate::app::aloud::{Shown, named};
use crate::app::{
    card::{Paint, tint},
    glyphs::Style,
    icons::Icon,
    look::{self, Kind},
    page::{self, Tone},
    renderer::Align,
    sidebar::Rect,
    theme::Theme,
};
use desktop::window as native;
use std::ops::Range;
use std::time::{Duration, Instant};

/// How long the view rests once its person moved it: then it goes along again
/// as soon as what is read is in sight.
const RESTS: Duration = Duration::from_secs(3);
/// What is read stays between a fifth and four fifths of the feed's height;
/// from outside it comes to two fifths.
const BAND: Range<f64> = 0.2..0.8;
const COMES_TO: f64 = 0.4;
/// How long the view takes there.
const GLIDES: Duration = Duration::from_millis(260);

/// A button of the bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bar {
    /// Pauses, or goes on.
    Pause,
    Speed,
    Stop,
    /// Back to what is read, once it is out of sight.
    There,
}

impl Bar {
    pub fn name(self) -> &'static str {
        match self {
            Bar::Pause => "pause",
            Bar::Speed => "speed",
            Bar::Stop => "stop",
            Bar::There => "there",
        }
    }
}

/// What is asked of what reads.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Asks {
    Pause,
    Stop,
    Speed(f64),
    /// To read on from what is written there in the answer.
    From(usize),
}

/// Where what is read lies, of what is in sight.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Off {
    Above,
    Below,
}

/// What a chat has of what is read in it.
#[derive(Default)]
pub(super) struct Read {
    shown: Option<Shown>,
    /// The reading the view went along with last, and what was lit in it.
    along: Option<(u32, Range<usize>)>,
    /// When its person moved the view last, until it goes along again.
    moved: Option<Instant>,
    /// The view is on its way: from where, to where, since when.
    glide: Option<(f64, f64, Instant)>,
    off: Option<Off>,
    /// A press now only lets go of what was chosen before it.
    lets_go: bool,
}

impl Read {
    /// Its person moved the view, or it was brought somewhere for them.
    pub fn moves(&mut self) {
        (self.moved, self.glide) = (Some(Instant::now()), None);
    }

    pub fn glides(&self) -> bool {
        self.glide.is_some()
    }
}

/// How far the view goes for what is read, which reaches from `read.start` to
/// `read.end` where the view does from `view.start` to `view.end`: nothing
/// where it stands well there. None while the view rests: its person moved it
/// so long ago (`moved`), and they are never pulled back.
fn goes(read: &Range<f64>, view: &Range<f64>, moved: Option<Duration>) -> Option<f64> {
    if let Some(ago) = moved
        && (ago < RESTS || off(read, view).is_some())
    {
        return None;
    }
    let part = |part: f64| view.start + (view.end - view.start) * part;
    let stands = read.start >= part(BAND.start) && read.end <= part(BAND.end);
    Some(if stands { 0. } else { read.start - part(COMES_TO) })
}

/// Where what is read lies while nothing of it is in sight.
fn off(read: &Range<f64>, view: &Range<f64>) -> Option<Off> {
    if read.end < view.start {
        Some(Off::Above)
    } else if read.start > view.end {
        Some(Off::Below)
    } else {
        None
    }
}

/// The characters of `line` that were written within `range`: what is drawn
/// in place of its words is in it as a whole.
fn chars_in(line: &text::Line, range: &Range<usize>) -> Option<Range<usize>> {
    let (mut all, mut before): (Option<Range<usize>>, usize) = (None, 0);
    for run in &line.runs {
        let count = run.text.chars().count();
        let inside = match &run.drawn {
            Some(drawn) => if run.src < range.end && range.start < drawn.end { 0..count } else { 0..0 },
            None => {
                let within = |to: usize| run.text.char_indices().take_while(|(at, _)| run.src + at < to).count();
                within(range.start)..within(range.end)
            }
        };
        if !inside.is_empty() {
            let from = all.map_or(before + inside.start, |all| all.start);
            all = Some(from..before + inside.end);
        }
        before += count;
    }
    all
}

/// The lines of `laid` that show what was written within `range`, those with
/// nothing in them between two of them too.
fn lines_in(laid: &Laid, range: &Range<usize>) -> Option<Range<usize>> {
    let shows = |line: &text::Line| chars_in(line, range).is_some();
    let first = laid.lines.iter().position(shows)?;
    Some(first..laid.lines.iter().rposition(shows)? + 1)
}

/// The box around some lines, in points from the text's top left: from the
/// first letter to the last, as far as a table that moves sideways has room.
fn around(laid: &Laid, lines: Range<usize>, pans: &[f64]) -> (Range<f64>, Range<f64>) {
    let (mut across, mut down) = (f64::MAX..0f64, f64::MAX..0f64);
    for line in &laid.lines[lines] {
        let (mut from, mut to) = (line.x - shift(line, pans), line.x + line.runs.last().map_or(0., |run| run.x + run.width) - shift(line, pans));
        if let Some(pan) = usize::from(line.pan).checked_sub(1).and_then(|pan| laid.pans.get(pan)) {
            (from, to) = (from.max(pan.x), to.min(pan.x + pan.room));
        }
        across = across.start.min(from)..across.end.max(to);
        down = down.start.min(line.y)..down.end.max(line.y + line.height);
    }
    (across, down)
}

/// Where each of some lines has what was written within `range`, in points
/// from the text's top left.
fn marks_of(laid: &Laid, lines: Range<usize>, range: &Range<usize>, pans: &[f64]) -> Vec<(Range<f64>, Range<f64>)> {
    let mark = |line: &text::Line| {
        let part = chars_in(line, range)?;
        let (from, to) = (x_at(line, text::whole(line, part.start, false)), x_at(line, text::whole(line, part.end, true)));
        let at = line.x - shift(line, pans);
        let (mut from, mut to) = (at + from, at + to);
        if let Some(pan) = usize::from(line.pan).checked_sub(1).and_then(|pan| laid.pans.get(pan)) {
            (from, to) = (from.max(pan.x), to.min(pan.x + pan.room));
        }
        Some((from..to, line.y..line.y + line.height))
    };
    laid.lines[lines].iter().filter_map(mark).collect()
}

/// Lights the block that is read of the row `row`, and in it the word, or the
/// sentence of a voice that tells no words: under the words.
pub(super) fn light(p: &mut Paint<'_, '_>, t: &Theme, row: &Row, shown: &Shown, (x, y): (i32, i32), feed: Rect, pans: &[f64]) {
    let Some(laid) = laid_of(row) else { return };
    let (lit, dark) = (&shown.lit, t.is_dark());
    let scale = p.scale;
    let px = |v: f64| (v * scale).round() as i32;
    let (left, top) = (x + px(text_left(row)), y + px(text_top(row)));
    // One that is long shows only a part of itself while it is folded.
    let feed = intersect(feed, Rect { x: feed.x, y, width: feed.width, height: px(row.height) });
    let mut fill = |across: Range<f64>, down: Range<f64>, round: f64, alpha: u8| {
        let r = Rect { x: left + px(across.start), y: top + px(down.start), width: px(across.end - across.start), height: px(down.end - down.start) };
        let r = Rect { y: r.y.max(feed.y - 40), height: r.height.min(r.y + r.height - r.y.max(feed.y - 40)), ..r };
        if r.width > 0 && intersect(r, feed).height > 0 {
            p.fill(r, round, tint(t.accent(), alpha));
        }
    };
    let Some(lines) = lines_in(laid, &lit.block) else { return };
    let (across, down) = around(laid, lines.clone(), pans);
    fill(across.start - 6.0..across.end + 6., down.start - 2.0..down.end + 2., 7., if dark { 0x38 } else { 0x17 });
    let Some(word) = &lit.word else { return };
    let alpha = match (lit.sentence, dark) {
        (false, true) => 0x8c,
        (false, false) => 0x52,
        (true, true) => 0x57,
        (true, false) => 0x2e,
    };
    for (across, down) in marks_of(laid, lines, word, pans) {
        fill(across.start - 2.0..across.end + 2., down.start + 1.0..down.end - 1., 4., alpha);
    }
}

/// How wide the speed's button is: as its widest word needs, so that nothing
/// beside it moves as another is chosen.
fn speed_wide(scale: f64) -> i32 {
    let words = crate::app::aloud::SPEEDS.map(|speed| look::small_wide(&named(speed), scale));
    words.into_iter().max().unwrap_or_default()
}

const BACK: &str = "Go to Current Line";

impl Talk {
    /// What is read of this chat now, or that nothing is.
    pub(super) fn reads(&mut self, shown: Option<Shown>) {
        if shown.is_none() && self.read.shown.is_some() {
            self.read = Read::default();
        }
        self.read.shown = shown;
    }

    /// Whether the answer that is read stands there as it is read: what an
    /// agent wrote anew is not lit in places of what it was.
    pub(super) fn read_now(&self) -> Option<&Shown> {
        let shown = self.read.shown.as_ref()?;
        let same = self.conv.get(&shown.lit.item).is_some_and(|item| item.str("text") == &*shown.lit.answer);
        same.then_some(shown)
    }

    pub(super) fn reads_aloud(&self) -> bool {
        self.read.shown.is_some()
    }

    /// Whether the bar stands over the field, as the chat was drawn last.
    pub(super) fn shows_reading(&self) -> bool {
        self.dock_hits.iter().any(|(press, _)| *press == Press::Aloud(Bar::Stop))
    }

    /// What is lit in the row of item `id`.
    fn lit_in(&self, id: &str) -> Option<&Shown> {
        self.read_now().filter(|shown| shown.lit.item == id)
    }

    /// Where the first line of what is lit stands in the feed, and all of it,
    /// in points from the feed's beginning; and which row that is, and which
    /// of its lines.
    fn read_place(&mut self, frame: &Frame) -> Option<(Range<f64>, Range<f64>, usize, usize)> {
        let lit = self.read_now()?.lit.clone();
        let of = |row: &Row| row.id == lit.item && matches!(row.body, Body::Text { .. });
        let k = self.rows(frame.width()).rows.iter().position(of)?;
        self.materialize(k);
        let row = self.row(k)?;
        let laid = laid_of(row)?;
        let lines = lit.word.as_ref().and_then(|word| lines_in(laid, word)).or_else(|| lines_in(laid, &lit.block))?;
        let top = row.y + text_top(row);
        let down = |lines: Range<usize>| {
            let (_, down) = around(laid, lines, &[]);
            top + down.start..top + down.end
        };
        Some((down(lines.start..lines.start + 1), down(lines.clone()), k, lines.start))
    }

    /// The view goes along with what is read, unless its person looks at
    /// something else. Before the chat is drawn.
    pub(super) fn go_along(&mut self, frame: &Frame, now: Instant) {
        let Some(shown) = self.read_now() else {
            (self.read.off, self.read.glide) = (None, None);
            return;
        };
        let (item, nth, at) = (shown.lit.item.clone(), shown.nth, shown.lit.word.clone().unwrap_or(shown.lit.block.clone()));
        if self.read.along.as_ref().is_none_or(|(last, _)| *last != nth) {
            self.read.moved = None;
            // Of a long one all is read, and so all is shown.
            if self.opened.whole.insert(item) {
                self.opened.rev += 1;
            }
        }
        let (_, end) = self.settle(frame);
        if let Some((from, to, since)) = self.read.glide {
            let part = (now.saturating_duration_since(since).as_secs_f64() / GLIDES.as_secs_f64()).min(1.);
            self.stand_at(from + (to.min(end) - from) * (1. - (1. - part).powi(3)), end);
            self.read.glide.take_if(|_| part >= 1.);
        }
        let Some((line, all, ..)) = self.read_place(frame) else {
            self.read.off = None;
            return;
        };
        let there = self.top..self.top + frame.height();
        // On its way it is where it will be.
        let view = self.read.glide.map_or(there.clone(), |(_, to, _)| to..to + frame.height());
        let next = Some((nth, at));
        if self.read.along != next {
            self.read.along = next;
            let moved = self.read.moved.map(|at| now.saturating_duration_since(at));
            if let Some(by) = goes(&line, &view, moved) {
                self.read.moved = None;
                if by != 0. {
                    self.glide_to(view.start + by, end, now);
                }
            }
        }
        self.read.off = off(&all, &there).filter(|_| self.read.glide.is_none());
    }

    /// The view glides to `top`, as far as there is something to show; it is
    /// there at once for who wants less motion, and in a test.
    fn glide_to(&mut self, top: f64, end: f64, now: Instant) {
        let top = crate::between(top, 0f64.min(end), end);
        if (top - self.top).abs() < 1. {
            return;
        }
        if native::less_motion() {
            self.stand_at(top, end);
        } else {
            self.read.glide = Some((self.top, top, now));
        }
    }

    fn stand_at(&mut self, top: f64, end: f64) {
        self.top = top;
        self.follow = end - top <= 1.;
        self.place.moved();
    }

    /// Back to what is read, and along with it again.
    fn back_to_read(&mut self) {
        (self.read.moved, self.read.along) = (None, None);
        if let Some(shown) = &self.read.shown {
            self.read.along = Some((shown.nth, usize::MAX..usize::MAX));
        }
    }

    /// A press in the text begins: one that lets go of what was chosen does
    /// nothing else.
    pub(super) fn read_pressed(&mut self) {
        self.read.lets_go = self.selection.as_ref().is_some_and(|(a, b)| a != b);
    }

    /// A press on a word of what is read reads on from there.
    pub(super) fn read_on_from(&mut self, point: &Point) {
        if std::mem::take(&mut self.read.lets_go) {
            return;
        }
        let Some(row) = self.row(point.row).filter(|row| matches!(row.body, Body::Text { .. })) else { return };
        let Some(shown) = self.lit_in(&row.id) else { return };
        let word = self.taken(point, Grain::Word).0;
        let Some(laid) = laid_of(row) else { return };
        let at = src_at(laid, word.line, word.char, &shown.lit.answer);
        self.wants.push(Want::Aloud(Asks::From(at)));
    }

    /// A press on a button of the bar.
    pub(super) fn read_bar(&mut self, bar: Bar, under: Rect) {
        match bar {
            Bar::Pause => self.wants.push(Want::Aloud(Asks::Pause)),
            Bar::Stop => self.wants.push(Want::Aloud(Asks::Stop)),
            Bar::There => self.back_to_read(),
            Bar::Speed => {
                let now = self.read.shown.as_ref().map(|shown| shown.speed);
                let lines = crate::app::aloud::SPEEDS.iter().map(|speed| (named(*speed), now == Some(*speed), format!("aloud:{speed}"))).collect();
                self.wants.push(Want::Pick(self.terminal, lines, Some(under)));
            }
        }
    }

    /// A speed chosen in the bar's menu.
    pub(super) fn read_speed(&mut self, key: &str) {
        self.wants.extend(key.strip_prefix("aloud:").and_then(|speed| speed.parse().ok()).map(|speed| Want::Aloud(Asks::Speed(speed))));
    }

    /// What a button of the bar does, for the pointer over it.
    pub(super) fn read_tip(&self, bar: Bar) -> Option<String> {
        let paused = self.read.shown.as_ref()?.paused;
        Some(match bar {
            Bar::Pause => if paused { "Resume" } else { "Pause" }.to_owned(),
            Bar::Speed => "How fast it is read".to_owned(),
            Bar::Stop => crate::app::shortcuts::hint("Stop reading", crate::app::menus::Command::ReadAloud),
            Bar::There => return None,
        })
    }

    /// Draws the bar in `r`, as the notices beside it stand, and says what it
    /// says.
    pub(super) fn paint_read(&mut self, p: &mut Paint<'_, '_>, t: &Theme, r: Rect) -> String {
        let Some(shown) = &self.read.shown else { return String::new() };
        let c = &t.chrome;
        let (scale, hover) = (p.scale, &self.dock_hover);
        let px = |v: f64| (v * scale).round() as i32;
        let state = |bar: Bar| look::State { hover: *hover == Some(Press::Aloud(bar)), ..Default::default() };
        p.fill(r, 10., Tone::Plain.ground(t));
        let (side, high) = (px(28.), px(page::LOW));
        let square = |x: i32| Rect { x, y: r.y + (r.height - high) / 2, width: side, height: high };
        let (pause, stop) = (square(r.x + px(4.)), square(r.x + r.width - px(4.) - side));
        let mut hits = vec![(Bar::Pause, pause), (Bar::Stop, stop)];
        for (bar, at) in &hits {
            look::button(p, *at, "", None, Kind::Quiet, state(*bar), t);
        }
        let ink = |bar: Bar| if state(bar).hover { c.label } else { c.secondary };
        p.sized(pause, if shown.paused { Icon::Play } else { Icon::Pause }, 14., ink(Bar::Pause));
        crate::app::aloud::sign::square(p, stop, ink(Bar::Stop));
        let wide = speed_wide(scale);
        let speed = Rect { x: stop.x - px(4.) - wide, width: wide, ..stop };
        look::small(p, speed, &named(shown.speed), state(Bar::Speed), t);
        hits.push((Bar::Speed, speed));
        let words = Rect { x: pause.x + pause.width + px(6.), width: speed.x - px(6.) - (pause.x + pause.width + px(6.)), ..r };
        let said = match self.read.off {
            Some(off) if words.width >= px(40.) => {
                let icon = if off == Off::Above { Icon::Up } else { Icon::Down };
                let at = Rect { width: look::button_wide(BACK, true, scale).min(words.width), ..Rect { y: pause.y, height: high, ..words } };
                look::button(p, at, BACK, Some(icon), Kind::Quiet, state(Bar::There), t);
                hits.push((Bar::There, at));
                format!("{} | {BACK}", shown.says)
            }
            _ => {
                p.text(words, &page::cut(Style::Entry, shown.says, words.width, scale), Style::Entry, Align::Start, c.label);
                shown.says.to_owned()
            }
        };
        self.dock_hits.extend(hits.into_iter().map(|(bar, at)| (Press::Aloud(bar), at)));
        format!("{said} | {}", named(shown.speed))
    }

    /// What is lit in words, for the control channel: where the word stands
    /// that is said, and it.
    pub(super) fn describe_read(&mut self, frame: &Frame, origin: f64, out: &mut String) {
        use std::fmt::Write as _;
        let Some((down, _, k, line)) = self.read_place(frame) else { return };
        let (Some(shown), Some(row)) = (self.read_now(), self.row(k)) else { return };
        let (Some(laid), lit) = (laid_of(row), &shown.lit) else { return };
        let pans = self.pans_of(row);
        let across = lit.word.as_ref().and_then(|word| marks_of(laid, line..line + 1, word, pans).pop()).map_or_else(|| around(laid, line..line + 1, pans).0, |(across, _)| across);
        let px = |v: f64| (v * frame.scale).round() as i32;
        let word = lit.word.clone().map_or("", |word| &lit.answer[word]);
        let block = lit.answer[lit.block.clone()].lines().next().unwrap_or_default();
        let _ = writeln!(out, "talk-read {} {} {} {} {} {word} | {block}", lit.item, frame.column.x + px(row.x + text_left(row) + across.start), px(origin + down.start), px(across.end - across.start), px(down.end - down.start));
    }
}

#[cfg(test)]
mod tests {
    use super::super::feed;
    use super::*;

    const VIEW: Range<f64> = 1000.0..1500.0;

    /// A line of 20 with its top there.
    fn line(top: f64) -> Range<f64> {
        top..top + 20.
    }

    #[test]
    fn what_is_read_stays_in_the_middle_of_the_view() {
        for (top, by) in [(1100., 0.), (1300., 0.), (1380., 0.), (1381., 181.), (1099., -101.), (1600., 400.), (400., -800.)] {
            assert_eq!(goes(&line(top), &VIEW, None), Some(by), "{top}");
        }
    }

    /// Three seconds after its person scrolled it goes along again, where what
    /// is read is in sight by then: nobody is pulled back.
    #[test]
    fn who_scrolls_is_left_alone_and_not_pulled_back() {
        let ago = |seconds: f64| Some(Duration::from_secs_f64(seconds));
        assert_eq!((goes(&line(1450.), &VIEW, ago(0.)), goes(&line(1450.), &VIEW, ago(2.9))), (None, None));
        assert_eq!(goes(&line(1450.), &VIEW, ago(3.)), Some(250.));
        for top in [400., 979., 1501., 3000.] {
            assert_eq!(goes(&line(top), &VIEW, ago(60.)), None, "{top}");
        }
        assert_eq!([line(979.), line(980.), line(1500.), line(1501.)].map(|line| off(&line, &VIEW)), [Some(Off::Above), None, None, Some(Off::Below)]);
    }

    fn laid(source: &str, width: f64) -> Laid {
        text::markdown(source, false, width, text::Ink::Label)
    }

    /// What is lit of each line, for a word and for its block.
    fn lit(source: &str, laid: &Laid, range: Range<usize>) -> Vec<String> {
        let _ = source;
        laid.lines.iter().filter_map(|line| Some(feed::line_text(line).chars().skip(chars_in(line, &range)?.start).take(chars_in(line, &range)?.len()).collect())).collect()
    }

    #[test]
    fn a_word_is_lit_where_it_is_shown_with_its_marks_left_out() {
        let source = "Şimdi **kalın** bir `src/a.rs:42` var.\n\n- One\n- Two words\n\n```rust\nfn a() {}\n\nfn b() {}\n```";
        let laid = laid(source, 600.);
        let of = |word: &str| source.find(word).map(|at| at..at + word.len()).unwrap();
        assert_eq!(lit(source, &laid, of("**kalın**")), ["kalın"]);
        assert_eq!(lit(source, &laid, of("Şimdi")), ["Şimdi"]);
        assert_eq!(lit(source, &laid, of("42` var.")), ["42 var."]);
        assert_eq!(lit(source, &laid, of("Two words")), ["Two words"]);
        assert_eq!(lines_in(&laid, &of("fn a() {}\n\nfn b() {}")).map(|lines| lines.len()), Some(3));
        assert_eq!(lines_in(&laid, &(source.len()..source.len() + 5)), None);
        // One that the column broke is lit on both lines.
        let laid = super::tests::laid(source, 60.);
        let whole = "Şimdi **kalın** bir `src/a.rs:42` var.";
        assert!(lines_in(&laid, &of(whole)).unwrap().len() > 1);
    }
}
