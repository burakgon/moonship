//! The person's messages in a chat: the rail of them beside it, the card that
//! shows those around the one the pointer is at, and the keys that go from one
//! to the next. They are those of the whole conversation (0.49): the program
//! tells the ones from before the part that is held here, and going to one of
//! those has the pages up to it come first.

use super::feed::{Body, Built, Row};
use super::model::Conversation;
use super::reading::Spot;
use super::view::{Frame, Talk};
use crate::app::card::{self, Paint, tint};
use crate::app::glyphs::Style;
use crate::app::renderer::Align;
use crate::app::sidebar::Rect;
use crate::app::theme::Theme;
use crate::chat::js::J;
use std::collections::HashSet;
use std::fmt::Write as _;

/// The rail's marks: how far apart at most and at least, how wide, and how
/// many, so that it never reads as a scrollbar.
const MARK_GAP: f64 = 14.;
const MARK_LEAST: f64 = 5.;
const MARK_WIDE: f64 = 18.;
const MARKS: usize = 12;
/// How far from the rail a press still reaches it: the card begins there.
const REACH: f64 = 10.;
/// The card: how wide it is, how many messages it shows, how high the row of
/// each is and the line under the one it is around, and what keeps them from
/// its edge.
const WIDE: f64 = 380.;
const SHOWN: usize = 7;
const ROW: f64 = 28.;
const UNDER: f64 = 20.;
const PAD: f64 = 6.;
/// How far a wheel turns for one message, in points.
const NOTCH: f64 = 24.;
/// How many times older ones are asked for: a hundred come at once.
const ASKS: u8 = 30;

/// A message that is held: where its row is in the feed, and whether the
/// agent waits for an answer in the turn it began.
#[derive(Debug, Clone, PartialEq)]
pub struct Said {
    pub id: String,
    pub y: f64,
    pub asked: bool,
}

/// One the program told: its place in the conversation, its first line, and
/// when it was said.
#[derive(Debug)]
struct Told {
    id: String,
    at: f64,
    line: String,
    said: Option<f64>,
}

/// They are counted from the first of all: those told that are not held yet,
/// then those held.
#[derive(Debug, Default)]
pub struct Messages {
    pub held: Vec<Said>,
    told: Vec<Told>,
    /// How many of those told come before the part that is held.
    older: usize,
    asks: u8,
    /// The one the card is around, while it is open; and how far a wheel
    /// turned that has not come to a message yet.
    around: Option<usize>,
    turned: f64,
}

impl Messages {
    pub fn count(&self) -> usize {
        self.older + self.held.len()
    }

    fn id(&self, n: usize) -> &str {
        n.checked_sub(self.older).map_or_else(|| self.told[n].id.as_str(), |held| self.held[held].id.as_str())
    }

    /// The part that is held begins elsewhere now, or other messages are in
    /// it.
    pub fn renew(&mut self, conv: &Conversation, held: Vec<Said>) {
        self.held = held;
        let first = conv.first().map_or(f64::INFINITY, |item| item.at);
        self.older = self.told.partition_point(|told| told.at < first);
    }

    /// What lies before item `at` is let go: of the messages in it as much is
    /// known from now on as of those the program told.
    pub fn let_go(&mut self, conv: &Conversation, at: usize) {
        let first = conv.items.get(at).map_or(f64::INFINITY, |item| item.at);
        let mut known: HashSet<String> = self.told.iter().map(|told| told.id.clone()).collect();
        let goes = self.held.iter().filter_map(|said| conv.get(&said.id)).filter(|item| item.at < first && known.insert(item.id.clone()));
        let told: Vec<Told> = goes.map(|item| Told { id: item.id.clone(), at: item.at, line: first_line(item.str("text")).to_owned(), said: conv.said(&item.id) }).collect();
        self.told.extend(told);
        self.told.sort_by(|a, b| a.at.total_cmp(&b.at));
        // All of them are known then, where none was missing.
        if !conv.more {
            self.asks = ASKS;
        }
    }

    /// The rows from `from` on stand elsewhere now: the same messages are
    /// held.
    pub fn moves(&mut self, rows: &[Row], from: usize) {
        let bubbles = rows[from.min(rows.len())..].iter().rev().filter(|row| matches!(row.body, Body::Bubble { .. }));
        for (said, row) in self.held.iter_mut().rev().zip(bubbles) {
            said.y = row.y;
        }
    }

    /// The pointer went to another part of the chat, or to none.
    pub fn hovers(&mut self, spot: Option<&Spot>) {
        match spot {
            Some(Spot::Mark(n)) => self.around = Some(*n),
            Some(Spot::Message(_) | Spot::Messages) => {}
            _ => self.around = None,
        }
        self.turned = 0.;
    }
}

/// What is shown of a message in one line.
fn first_line(text: &str) -> &str {
    text.lines().map(str::trim).find(|line| !line.is_empty()).unwrap_or("A picture")
}

/// The person's messages in the feed, where their rows are.
pub fn held(conv: &Conversation, built: &Built) -> Vec<Said> {
    // A turn with a question that waits for an answer: the message that
    // began it is marked. Once it has one there is nothing to look for.
    let mut asked = HashSet::new();
    let mut last: Option<&str> = None;
    for item in &conv.items {
        match item.kind.as_str() {
            "user" => last = Some(item.id.as_str()),
            "ask" if item.str("state") == "open" => {
                if let Some(id) = last {
                    asked.insert(id);
                }
            }
            _ => {}
        }
    }
    let mut seen = HashSet::new();
    built
        .rows
        .iter()
        .filter(|row| matches!(row.body, Body::Bubble { .. }) && seen.insert(row.id.as_str()))
        .map(|row| Said { id: row.id.clone(), y: row.y, asked: asked.contains(row.id.as_str()) })
        .collect()
}

/// Where the rail's marks are: the rail, and each mark's place down it, in
/// pixels, with the messages it stands for. None where there is no room
/// for one, or fewer than two messages.
struct Rail {
    rect: Rect,
    /// Each mark: its y, the first message it stands for and how many.
    marks: Vec<(i32, usize, usize)>,
}

fn rail(frame: &Frame, count: usize) -> Option<Rail> {
    let right = frame.area.x + frame.area.width;
    let gutter = right - (frame.column.x + frame.column.width);
    if count < 2 || gutter < frame.px(18.) || frame.feed.height < frame.px(160.) {
        return None;
    }
    let room = f64::from(frame.feed.height) / frame.scale - 120.;
    let height = ((count.min(MARKS) - 1) as f64 * MARK_GAP).min(room).max(8.);
    let shown = ((height / MARK_LEAST).floor() as usize + 1).clamp(2, count).min(MARKS);
    let top = frame.feed.y + (frame.feed.height - frame.px(height)) / 2;
    let x = frame.column.x + frame.column.width + (gutter - frame.px(MARK_WIDE)) / 2;
    let rect = Rect { x, y: top, width: frame.px(MARK_WIDE), height: frame.px(height) };
    let mut marks: Vec<(i32, usize, usize)> = Vec::with_capacity(shown);
    for n in 0..count {
        let k = if shown >= count { n } else { ((n as f64 / (count - 1) as f64) * (shown - 1) as f64).round() as usize };
        let y = top + frame.px(height * k as f64 / (shown - 1) as f64);
        match marks.last_mut() {
            Some(last) if last.0 == y => last.2 += 1,
            _ => marks.push((y, n, 1)),
        }
    }
    Some(Rail { rect, marks })
}

impl Rail {
    /// The message at a height: as far down among all as that is down the
    /// rail.
    fn message(&self, y: f64, count: usize) -> usize {
        let down = (y - f64::from(self.rect.y)) / f64::from(self.rect.height.max(1));
        (down.clamp(0., 1.) * (count - 1) as f64).round() as usize
    }

    fn height(&self, n: usize, count: usize) -> i32 {
        self.rect.y + (f64::from(self.rect.height) * n as f64 / (count - 1) as f64).round() as i32
    }
}

/// Which of `count` messages the card shows around the one at `around`: as
/// many either way, and at an end more of the other side.
fn shown(around: usize, count: usize) -> std::ops::Range<usize> {
    let many = count.min(SHOWN);
    let from = around.saturating_sub(SHOWN / 2).min(count - many);
    from..from + many
}

/// The card, in pixels: the row of each message, and under the one it is
/// around what came of it.
struct Card {
    card: Rect,
    around: usize,
    rows: Vec<(usize, Rect)>,
    under: Option<String>,
}

impl Talk {
    /// Asks for the messages from before the part that is held, once it is
    /// known which that is.
    pub(super) fn ask_messages(&mut self) {
        if self.messages.asks > 0 || !self.conv.ready || !self.conv.more || !self.conv.hello.flag("find") {
            return;
        }
        if let Some(first) = self.conv.first().map(|item| item.id.clone()) {
            self.ask_messages_before(&first);
        }
    }

    fn ask_messages_before(&mut self, id: &str) {
        self.messages.asks += 1;
        self.ask(J::obj().with("do", "find").with("of", "user").with("before", id));
    }

    /// What the program told of them, the newest first.
    pub(super) fn messages_told(&mut self, answer: &J) {
        let told = |found: &J| Some(Told { id: found.str("id")?.to_owned(), at: found.num("at")?, line: found.str("line")?.to_owned(), said: found.num("said") });
        let told: Vec<Told> = answer.arr("found").iter().rev().filter_map(told).collect();
        let messages = &mut self.messages;
        messages.around = messages.around.map(|n| n + told.len());
        messages.told.splice(0..0, told);
        let held = std::mem::take(&mut messages.held);
        messages.renew(&self.conv, held);
        if let Some(before) = answer.str("before").filter(|_| self.messages.asks < ASKS) {
            self.ask_messages_before(before);
        }
    }

    /// What of the rail, or of its card, is at a point.
    pub(super) fn messages_at(&self, frame: &Frame, x: f64, y: f64) -> Option<Spot> {
        if let Some(card) = self.messages_card(frame).filter(|card| card.card.contains(x, y)) {
            let row = card.rows.iter().find(|(_, row)| (f64::from(row.y)..f64::from(row.y + row.height)).contains(&y));
            return Some(row.map_or(Spot::Messages, |(n, _)| Spot::Message(*n)));
        }
        let count = self.messages.count();
        let rail = rail(frame, count)?;
        let reach = frame.px(REACH);
        let wide = Rect { x: rail.rect.x - reach, y: rail.rect.y - reach, width: rail.rect.width + 2 * reach, height: rail.rect.height + 2 * reach };
        wide.contains(x, y).then(|| Spot::Mark(rail.message(y, count)))
    }

    /// The card, while the pointer is at the rail or on it.
    fn messages_card(&self, frame: &Frame) -> Option<Card> {
        let count = self.messages.count();
        let (rail, around) = (rail(frame, count)?, self.messages.around?.min(count - 1));
        let under = around.checked_sub(self.messages.older).and_then(|held| self.reply_to(&self.messages.held[held].id));
        let rows = shown(around, count);
        let high = |n: usize| ROW + if n == around && under.is_some() { UNDER } else { 0. };
        let height = 2. * PAD + rows.clone().map(high).sum::<f64>();
        // The one it is around stands beside its place on the rail.
        let over = PAD + (around - rows.start) as f64 * ROW + ROW / 2.;
        let width = frame.px(WIDE).min(frame.column.width - frame.px(20.));
        let (least, most) = (frame.feed.y + frame.px(4.), frame.feed.y + frame.feed.height - frame.px(height + 4.));
        let y = (rail.height(around, count) - frame.px(over)).min(most).max(least);
        let card = Rect { x: rail.rect.x - frame.px(REACH) - width, y, width, height: frame.px(height) };
        let mut down = PAD;
        let row = |n: usize| {
            let (top, foot) = (frame.px(down), frame.px(down + high(n)));
            down += high(n);
            (n, Rect { x: card.x + frame.px(PAD), y: card.y + top, width: card.width - 2 * frame.px(PAD), height: foot - top })
        };
        Some(Card { card, around, rows: rows.map(row).collect(), under })
    }

    /// The wheel at the rail, or on its card, goes from message to message:
    /// whether that moved it, or none where the wheel is not theirs.
    pub fn roll_messages(&mut self, frame: &Frame, x: f64, y: f64, dy: f64) -> Option<bool> {
        let spot = self.messages_at(frame, x, y)?;
        let most = self.messages.count().checked_sub(1)?;
        let was = match (self.messages.around, spot) {
            (Some(n), _) | (None, Spot::Mark(n) | Spot::Message(n)) => n.min(most),
            _ => return None,
        };
        self.messages.turned += dy;
        let rows = (self.messages.turned / NOTCH).trunc();
        self.messages.turned -= rows * NOTCH;
        let now = (was as f64 - rows).clamp(0., most as f64) as usize;
        self.messages.around = Some(now);
        // Another row is under the pointer now.
        if let Some(over) = self.messages_at(frame, x, y).filter(|spot| !matches!(spot, Spot::Mark(_))) {
            self.reading.hover = Some(over);
        }
        Some(now != was)
    }

    /// Goes to message `n`, or, by the rail, to the one its card is around.
    pub(super) fn message_press(&mut self, spot: &Spot) {
        let n = match spot {
            Spot::Mark(n) => self.messages.around.unwrap_or(*n),
            Spot::Message(n) => *n,
            _ => return,
        };
        self.go_to_message(n);
    }

    /// One that is not held yet is gone to once the pages up to it are here.
    fn go_to_message(&mut self, n: usize) {
        self.messages.around = None;
        if n >= self.messages.count() {
            return;
        }
        match n.checked_sub(self.messages.older).map(|held| self.messages.held[held].clone()) {
            Some(Said { id, y, .. }) => {
                self.reading.bring = None;
                self.show_at(y);
                self.land(id);
            }
            None => self.reading.bring = Some(self.messages.id(n).to_owned()),
        }
    }

    /// The message before the one at the top of the view, or after it.
    pub(super) fn step_message(&mut self, later: bool) -> bool {
        let top = self.top + 13.;
        let (held, older) = (&self.messages.held, self.messages.older);
        let target = if later { held.iter().position(|m| m.y > top) } else { held.iter().rposition(|m| m.y < top - 2.) };
        match target.map(|n| n + older).or_else(|| older.checked_sub(1).filter(|_| !later)) {
            Some(n) => {
                self.go_to_message(n);
                true
            }
            // Past the last message, the end.
            None if later => {
                self.follow_end();
                true
            }
            None => false,
        }
    }

    /// The first line of message `n`, and when it was said.
    fn message(&self, n: usize) -> (&str, Option<f64>) {
        let Some(held) = n.checked_sub(self.messages.older) else {
            let told = &self.messages.told[n];
            return (&told.line, told.said);
        };
        let id = &self.messages.held[held].id;
        (first_line(self.conv.get(id).map_or("", |item| item.str("text"))), self.conv.said(id))
    }

    /// The first line of the answer to message `id`: what came after it
    /// first, in its turn.
    fn reply_to(&self, id: &str) -> Option<String> {
        let at = self.conv.items.iter().position(|i| i.id == id)?;
        let mut steps = 0;
        for item in self.conv.items.iter().skip(at + 1) {
            match item.kind.as_str() {
                "user" => break,
                "ask" => return Some(format!("Asked: {}", item.str("title"))),
                "text" if item.inside.is_none() => {
                    let said = super::visual::said(item);
                    let line = said.lines().map(|l| l.trim().trim_start_matches(['#', '>', '-', '*', ' '])).find(|l| !l.is_empty()).unwrap_or("A page");
                    return Some(if steps > 0 { format!("{} · {line}", super::feed::of_steps(steps)) } else { line.to_owned() });
                }
                "step" if item.inside.is_none() => steps += 1,
                _ => {}
            }
        }
        (steps > 0).then(|| super::feed::of_steps(steps))
    }

    pub(super) fn paint_rail(&self, frame: &Frame, p: &mut Paint<'_, '_>, t: &Theme) {
        let Some(rail) = rail(frame, self.messages.count()) else { return };
        let c = &t.chrome;
        let stands = |n: &usize| rail.marks.iter().position(|(_, first, count)| (*first..first + count).contains(n));
        let at = self.messages.around.as_ref().and_then(stands);
        let (from, to) = (self.top, self.top + f64::from(frame.feed.height) / frame.scale);
        for (k, (y, first, count)) in rail.marks.iter().enumerate() {
            let said = || self.messages.held.iter().enumerate().filter(|(n, _)| (*first..first + count).contains(&(n + self.messages.older))).map(|(_, said)| said);
            let near = at.map(|h| h.abs_diff(k));
            let wide = MARK_WIDE * match near {
                Some(0) => 1.,
                Some(1) => 0.8,
                _ => 0.6,
            };
            let in_view = said().any(|s| s.y >= from - 4. && s.y <= to);
            let asked = said().any(|s| s.asked);
            let color = match (asked, near, in_view) {
                (true, ..) => tint(c.status[2], if near == Some(0) || in_view { 0xff } else { 0xb0 }),
                (_, Some(0), _) => tint(c.label, 0xe0),
                (_, _, true) => tint(c.label, 0x90),
                _ => tint(c.label, 0x66),
            };
            let height = if asked { p.px(3.5) } else { p.px(2.5) };
            let width = p.px(wide);
            p.fill(Rect { x: rail.rect.x + rail.rect.width - width, y: y - height / 2, width, height }, 1., color);
        }
    }

    pub(super) fn paint_messages(&self, frame: &Frame, p: &mut Paint<'_, '_>, t: &Theme) {
        let Some(Card { card, around, rows, under }) = self.messages_card(frame) else { return };
        let c = &t.chrome;
        card::small(card, 12., frame.scale, t, p.marks);
        let lit = if let Some(Spot::Message(n)) = self.reading.hover { n } else { around };
        let now = self.conv.now();
        for (n, row) in rows {
            if n == lit {
                p.fill(row, 7., c.hover);
            }
            let line = Rect { x: row.x + p.px(8.), width: row.width - p.px(16.), height: p.px(ROW), ..row };
            let (words, said) = self.message(n);
            let time = said.and_then(|at| super::under::when(at, now, crate::sys::utc_offset((at / 1000.) as u64))).unwrap_or_default();
            let wide = if time.is_empty() { 0 } else { p.px(Style::Note.wide(&time) + 12.) };
            p.text(Rect { width: line.width - wide, ..line }, words, Style::Tab, Align::Start, if n == lit { c.label } else { c.secondary });
            p.text(line, &time, Style::Note, Align::End, c.tertiary);
            if let Some(under) = under.as_ref().filter(|_| n == around) {
                let asked = self.messages.held[n - self.messages.older].asked;
                p.text(Rect { y: line.y + p.px(ROW - 5.), height: p.px(UNDER), ..line }, under, Style::Note, Align::Start, if asked { c.status[2] } else { c.secondary });
            }
        }
    }

    /// The rail and its card, in words.
    pub(super) fn describe_messages(&self, frame: &Frame, out: &mut String) {
        let (terminal, messages) = (self.terminal, &self.messages);
        let Some(rail) = rail(frame, messages.count()) else { return };
        let top = self.top + 13.;
        let current = messages.held.iter().rposition(|m| m.y <= top).map_or("none".to_owned(), |k| (k + messages.older).to_string());
        let r = rail.rect;
        let _ = writeln!(out, "talk-rail {terminal} {} {} {} {} {} messages {} marks current {current}", r.x, r.y, r.width, r.height, messages.count(), rail.marks.len());
        for (y, first, count) in &rail.marks {
            let words: String = self.message(*first).0.chars().take(60).collect();
            let asked = (*first..first + count).filter_map(|n| messages.held.get(n.checked_sub(messages.older)?)).any(|said| said.asked);
            let _ = writeln!(out, "talk-mark {}/{first} {} {} {} {} {words}{}", messages.id(*first), r.x, y - frame.px(3.), r.width, frame.px(6.), if asked { " asked" } else { "" });
        }
        let Some(Card { card, rows, under, .. }) = self.messages_card(frame) else { return };
        let _ = writeln!(out, "talk-messages {terminal} {} {} {} {}{}", card.x, card.y, card.width, card.height, under.map(|words| format!(" under {words}")).unwrap_or_default());
        for (n, row) in rows {
            let _ = writeln!(out, "talk-message {} {} {} {} {} {}", messages.id(n), row.x, row.y, row.width, row.height, self.message(n).0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_card_shows_as_many_either_way_and_at_an_end_more_of_the_other_side() {
        assert_eq!([shown(20, 40), shown(0, 40), shown(39, 40), shown(1, 3)], [17..24, 0..7, 33..40, 0..3]);
    }

    /// The mark of a message is that of one that waits for its person only
    /// while something of what it began does.
    #[test]
    fn a_message_is_marked_while_what_it_began_waits_for_an_answer() {
        let marks = |state: &str| {
            let mut conv = Conversation::default();
            conv.apply(&J::parse(r#"{"hello":1,"epoch":"e"}"#).unwrap());
            conv.apply(&J::parse(&format!(r#"{{"n":1,"set":[{{"id":"u1","kind":"user","at":1,"text":"Go","state":"sent"}},{{"id":"t1","kind":"turn","at":2,"began":1}},{{"id":"a1","kind":"ask","turn":"t1","at":3,"of":"allow","state":"{state}","title":"Run this command?"}},{{"id":"u2","kind":"user","at":4,"text":"On","state":"sent"}}]}}"#)).unwrap());
            let built = super::super::feed::build(&conv, &mut Default::default(), &Default::default(), 700., 0.);
            held(&conv, &built).iter().map(|said| said.asked).collect::<Vec<_>>()
        };
        assert_eq!([marks("open"), marks("answered"), marks("gone")], [[true, false], [false, false], [false, false]]);
    }

    #[test]
    fn those_told_stand_before_those_held_until_their_part_is_held_too() {
        let mut conv = Conversation::default();
        conv.apply(&J::parse(r#"{"hello":1,"epoch":"e","find":true,"part":{"from":50,"more":true,"left":{}}}"#).unwrap());
        conv.apply(&J::parse(r#"{"n":1,"set":[{"id":"u5","kind":"user","at":50,"text":"Five","state":"sent"}]}"#).unwrap());
        let told = |n: u32| Told { id: format!("u{n}"), at: f64::from(n * 10), line: String::new(), said: None };
        let held = |n: u32| Said { id: format!("u{n}"), y: 0., asked: false };
        let mut messages = Messages { told: (1..5).map(told).collect(), ..Messages::default() };
        messages.renew(&conv, vec![held(5)]);
        assert_eq!((messages.count(), messages.id(3), messages.id(4)), (5, "u4", "u5"));
        // The page with the last two of them came.
        conv.older(&J::parse(r#"{"items":[{"id":"u3","kind":"user","at":30,"text":"Three"},{"id":"u4","kind":"user","at":40,"text":"Four"}],"more":true}"#).unwrap());
        messages.renew(&conv, vec![held(3), held(4), held(5)]);
        assert_eq!((messages.count(), messages.older, messages.id(1), messages.id(2)), (5, 2, "u2", "u3"));
    }
}
