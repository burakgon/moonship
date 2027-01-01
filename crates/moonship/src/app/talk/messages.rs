//! The person's messages in a chat: the rail of them beside it, the card that
//! shows those around the one the pointer is at, and the keys that go from one
//! to the next. They are those of the whole conversation (0.49): the program
//! tells the ones from before the part that is held here, and going to one of
//! those has the pages up to it come first. The one that is sought among many
//! is found by typing (`sought`).

mod sought;

use self::sought::{FIELD, Sought};
use super::feed::{Body, Built, Row};
use super::model::Conversation;
use super::reading::Spot;
use super::view::{Frame, Talk};
use crate::app::card::{self, Paint, tint};
use crate::app::glyphs::Style;
use crate::app::renderer::Align;
use crate::app::sidebar::Rect;
use crate::app::theme::Theme;
use crate::chat::{js::J, outline};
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

/// One the program told: its place in the conversation, its first line and,
/// where that is more, how it begins, what came of it, and when it was said.
#[derive(Debug)]
struct Told {
    id: String,
    at: f64,
    line: String,
    text: Option<String>,
    came: Option<Came>,
    said: Option<f64>,
}

/// What came of a message, in a line: how many steps and what was answered,
/// or what the agent asks since.
#[derive(Debug, Clone, PartialEq)]
struct Came {
    says: String,
    asks: bool,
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
    /// What is looked for among them, while the card's field has the keys.
    sought: Option<Sought>,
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
        let lit = self.around.filter(|&n| self.sought.is_some() && n < self.count()).map(|n| self.id(n).to_owned());
        self.held = held;
        let first = conv.first().map_or(f64::INFINITY, |item| item.at);
        self.older = self.told.partition_point(|told| told.at < first);
        if let Some(lit) = lit {
            self.around = self.number(&lit).or(self.count().checked_sub(1));
        }
        self.fit(conv);
    }

    /// What lies before item `at` is let go: of the messages in it as much is
    /// known from now on as of those the program told.
    pub fn let_go(&mut self, conv: &Conversation, at: usize) {
        let first = conv.items.get(at).map_or(f64::INFINITY, |item| item.at);
        let mut known: HashSet<String> = self.told.iter().map(|told| told.id.clone()).collect();
        let goes = self.held.iter().filter(|said| conv.get(&said.id).is_some_and(|item| item.at < first) && known.insert(said.id.clone()));
        let told: Vec<Told> = goes
            .filter_map(|said| {
                let item = conv.get(&said.id)?;
                Some(Told { id: said.id.clone(), at: item.at, line: first_line(conv, said).to_owned(), text: Some(outline::words(item.str("text"))), came: what_came(conv, &said.id), said: conv.said(&said.id) })
            })
            .collect();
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
            // With the keys in it the card stays as it is.
            _ if self.sought.is_some() => {}
            Some(Spot::Mark(n)) => self.around = Some(*n),
            Some(Spot::Message(_) | Spot::Messages | Spot::Sought) => {}
            _ => self.around = None,
        }
        self.turned = 0.;
    }
}

/// What is shown of a message in one line.
fn first_line<'a>(conv: &'a Conversation, said: &Said) -> &'a str {
    conv.get(&said.id).map_or("", |item| outline::line(&item.j))
}

impl Came {
    fn of(steps: usize, answer: Option<String>, asked: Option<String>) -> Option<Came> {
        let asks = asked.is_some();
        let steps = Some(steps).filter(|steps| *steps > 0 && !asks).map(super::feed::of_steps);
        let said: Vec<String> = steps.into_iter().chain(asked.map(|asked| format!("Asked: {asked}")).or(answer)).collect();
        (!said.is_empty()).then(|| Came { says: said.join(" · "), asks })
    }
}

/// What came of message `id`, which is held: the last the agent said in the
/// turn it began, or what it asks since, after as many steps as the line of
/// that turn says; of one sent into a turn, what was said next.
fn what_came(conv: &Conversation, id: &str) -> Option<Came> {
    let at = conv.index_of(id)?;
    let (into, after) = (conv.items[at].turn.is_some(), &conv.items[at + 1..]);
    let ends = after.iter().position(|item| item.kind == "user" && (into || item.turn.is_none())).unwrap_or(after.len());
    // A sub-agent's words are no answer.
    let own = || after[..ends].iter().filter(|item| item.inside.is_none());
    // One without words shows a page, and goes by what that is called.
    let page = |text: &str| crate::chat::visuals::line::placed(text).first().map(|placed| placed.page.title.clone());
    let answered = |item: &super::model::Item| outline::answered(item.str("text")).or_else(|| page(item.str("text")));
    if into {
        return Came::of(0, own().find(|item| item.kind == "text").and_then(answered), None);
    }
    let last = own().rev().find(|item| matches!(item.kind.as_str(), "text" | "ask"));
    let (asked, answer) = match last {
        Some(card) if card.kind == "ask" => (Some(outline::asked(&card.j)), None),
        last => (None, last.and_then(answered)),
    };
    let steps = |turn: Option<&str>| own().filter(|item| item.kind == "step" && item.turn.as_deref() == turn).count();
    let of_turn = |turn: &super::model::Item| {
        let told = turn.j.num("steps").map(|steps| steps as usize).or_else(|| conv.steps_of(&turn.id));
        told.unwrap_or_else(|| if conv.follows(turn) { steps(Some(&turn.id)) } else { 0 })
    };
    let turns = own().filter(|item| item.kind == "turn").map(of_turn).sum::<usize>();
    Came::of(turns + steps(None), answer, asked)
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
    let shown = crate::between((height / MARK_LEAST).floor() as usize + 1, 2, count).min(MARKS);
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

/// Which of `count` messages the card shows around the one at `around`, where
/// it has room for `rows`: as many either way, and at an end more of the other
/// side.
fn shown(around: usize, count: usize, rows: usize) -> std::ops::Range<usize> {
    let many = count.min(rows);
    let from = around.saturating_sub(rows / 2).min(count - many);
    from..from + many
}

/// The card, in pixels: its field, where they are more than it shows or the
/// keys are in it, the row of each message, and under the one it is around
/// what came of it. In place of the rows it says that there is none.
struct Card {
    card: Rect,
    field: Option<Rect>,
    around: usize,
    /// Which of those listed the first row is.
    first: usize,
    rows: Vec<(usize, Rect)>,
    none: Option<Rect>,
    under: Option<Came>,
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
        let told = |found: &J| {
            let of = |name: &str| found.str(name).map(str::to_owned);
            let came = Came::of(found.num("steps").map_or(0, |steps| steps as usize), of("answer"), of("asked"));
            Some(Told { id: of("id")?, at: found.num("at")?, line: of("line")?, text: of("text"), came, said: found.num("said") })
        };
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
            if card.field.is_some_and(|field| field.contains(x, y)) {
                return Some(Spot::Sought);
            }
            let row = card.rows.iter().find(|(_, row)| (f64::from(row.y)..f64::from(row.y + row.height)).contains(&y));
            return Some(row.map_or(Spot::Messages, |(n, _)| Spot::Message(*n)));
        }
        let count = self.messages.count();
        let rail = rail(frame, count)?;
        let reach = frame.px(REACH);
        let wide = Rect { x: rail.rect.x - reach, y: rail.rect.y - reach, width: rail.rect.width + 2 * reach, height: rail.rect.height + 2 * reach };
        wide.contains(x, y).then(|| Spot::Mark(rail.message(y, count)))
    }

    /// The card, while the pointer is at the rail or on it, or the keys are in
    /// its field.
    fn messages_card(&self, frame: &Frame) -> Option<Card> {
        let messages = &self.messages;
        let (count, listed) = (messages.count(), messages.listed());
        let (rail, sought) = (rail(frame, count), messages.sought.as_ref());
        if rail.is_none() && sought.is_none() {
            return None;
        }
        let around = messages.around?.min(count.saturating_sub(1));
        let field = if sought.is_some() || count > SHOWN { FIELD } else { 0. };
        // As many as the conversation has room for.
        let room = f64::from(frame.feed.height) / frame.scale - 8. - 2. * PAD - field - UNDER;
        let rows = ((room / ROW) as usize).clamp(1, SHOWN);
        let place = messages.place(around).min(listed.saturating_sub(1));
        let rows = match sought.and_then(|sought| sought.first) {
            Some(first) => {
                let first = first.min(listed - listed.min(rows));
                first..listed.min(first + rows)
            }
            None => shown(place, listed, rows),
        };
        let under = Some(around).filter(|&n| listed > 0 && rows.contains(&place) && messages.nth(place) == n).and_then(|n| self.came_of(n));
        let high = |k: usize| ROW + if k == place && under.is_some() { UNDER } else { 0. };
        let height = field + 2. * PAD + rows.clone().map(high).sum::<f64>() + if rows.is_empty() { ROW } else { 0. };
        let width = frame.px(WIDE).min(frame.column.width - frame.px(20.));
        let x = rail.as_ref().map_or(frame.column.x + frame.column.width, |rail| rail.rect.x - frame.px(REACH)) - width;
        let y = match (sought.and_then(|sought| sought.top), &rail) {
            (Some(top), _) => frame.feed.y + frame.px(top),
            // The one it is around stands beside its place on the rail.
            (None, Some(rail)) => rail.height(around, count) - frame.px(field + PAD + (place - rows.start) as f64 * ROW + ROW / 2.),
            (None, None) => frame.feed.y,
        };
        let (least, most) = (frame.feed.y + frame.px(4.), frame.feed.y + frame.feed.height - frame.px(height + 4.));
        let card = Rect { x, y: y.min(most).max(least), width, height: frame.px(height) };
        let line = |from: f64, to: f64| Rect { x: card.x + frame.px(PAD), y: card.y + frame.px(from), width: card.width - 2 * frame.px(PAD), height: frame.px(to) - frame.px(from) };
        let mut down = field + PAD;
        let none = rows.is_empty().then(|| line(down, down + ROW));
        let first = rows.start;
        let row = |k: usize| {
            let from = down;
            down += high(k);
            (messages.nth(k), line(from, down))
        };
        Some(Card { card, field: (field > 0.).then(|| line(0., field)), around, first, rows: rows.map(row).collect(), none, under })
    }

    /// What came of message `n`.
    fn came_of(&self, n: usize) -> Option<Came> {
        match n.checked_sub(self.messages.older) {
            Some(held) => what_came(&self.conv, &self.messages.held.get(held)?.id),
            None => self.messages.told[n].came.clone(),
        }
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
        if self.messages.sought.is_some() {
            let moved = self.roll_listed(frame, -rows as isize);
            // Another row is under the pointer now.
            self.reading.hover = self.messages_at(frame, x, y).filter(|spot| !matches!(spot, Spot::Mark(_))).or(self.reading.hover.take());
            return Some(moved);
        }
        let now = crate::between(was as f64 - rows, 0., most as f64) as usize;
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
            Spot::Mark(n) => self.messages.around.filter(|_| self.messages.sought.is_none()).unwrap_or(*n),
            Spot::Message(n) => *n,
            _ => return,
        };
        self.go_to_message(n);
    }

    /// One that is not held yet is gone to once the pages up to it are here.
    fn go_to_message(&mut self, n: usize) {
        self.messages.close();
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
        let said = &self.messages.held[held];
        (first_line(&self.conv, said), self.conv.said(&said.id))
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

    /// The card. Where the caret of its field is, while that has the keys.
    pub(super) fn paint_messages(&self, frame: &Frame, p: &mut Paint<'_, '_>, t: &Theme) -> Option<Rect> {
        let shown = self.messages_card(frame)?;
        let c = &t.chrome;
        card::small(shown.card, 12., frame.scale, t, p.marks);
        let caret = self.paint_sought(&shown, p, t);
        let Card { around, rows, under, .. } = shown;
        let lit = self.lit_message();
        let now = self.conv.now();
        for (n, row) in rows {
            if Some(n) == lit {
                p.fill(row, 7., c.hover);
            }
            let line = Rect { x: row.x + p.px(8.), width: row.width - p.px(16.), height: p.px(ROW), ..row };
            let (words, said) = self.message(n);
            let time = said.and_then(|at| super::under::when(at, now, crate::sys::utc_offset((at / 1000.) as u64))).unwrap_or_default();
            let wide = if time.is_empty() { 0 } else { p.px(Style::Note.wide(&time) + 12.) };
            let said = Rect { width: line.width - wide, ..line };
            let found = self.found_in(n, f64::from(said.width) / p.scale);
            let words = found.as_ref().map_or(words, |(words, _)| words);
            p.text(said, words, Style::Tab, Align::Start, if Some(n) == lit { c.label } else { c.secondary });
            if let Some((words, at)) = &found {
                sought::underline(p, said, words, at, t);
            }
            p.text(line, &time, Style::Note, Align::End, c.tertiary);
            if let Some(Came { says, asks }) = under.as_ref().filter(|_| n == around) {
                p.text(Rect { y: line.y + p.px(ROW - 5.), height: p.px(UNDER), ..line }, says, Style::Note, Align::Start, if *asks { c.status[2] } else { c.secondary });
            }
        }
        caret
    }

    /// The rail and its card, in words.
    pub(super) fn describe_messages(&self, frame: &Frame, out: &mut String) {
        self.describe_card(frame, out);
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
    }

    fn describe_card(&self, frame: &Frame, out: &mut String) {
        let (terminal, messages) = (self.terminal, &self.messages);
        let Some(Card { card, field, rows, under, .. }) = self.messages_card(frame) else { return };
        let _ = writeln!(out, "talk-messages {terminal} {} {} {} {}{}", card.x, card.y, card.width, card.height, under.map(|came| format!(" under {}", came.says)).unwrap_or_default());
        if let Some(field) = field {
            let says = match (&messages.sought, messages.typed()) {
                (None, _) => "",
                (_, None) => " keys",
                (_, Some(typed)) => &format!(" keys {} typed {typed}", self.found_words()),
            };
            let _ = writeln!(out, "talk-messages-field {terminal} {} {} {} {}{says}", field.x, field.y, field.width, field.height);
        }
        let lit = self.lit_message();
        for (n, row) in rows {
            let found = self.found_in(n, f64::from(row.width) / frame.scale - 16.).map_or_else(|| self.message(n).0.to_owned(), |(words, at)| format!("{}[{}]{}", &words[..at.start], &words[at.clone()], &words[at.end..]));
            let _ = writeln!(out, "talk-message {} {} {} {} {} {}{found}", messages.id(n), row.x, row.y, row.width, row.height, if Some(n) == lit { "lit " } else { "" });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_card_shows_as_many_either_way_and_at_an_end_more_of_the_other_side() {
        assert_eq!([shown(20, 40, 7), shown(0, 40, 7), shown(39, 40, 7), shown(1, 3, 7), shown(20, 40, 3), shown(0, 0, 7)], [17..24, 0..7, 33..40, 0..3, 19..22, 0..0]);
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
        let told = |n: u32| Told { id: format!("u{n}"), at: f64::from(n * 10), line: String::new(), text: None, came: None, said: None };
        let held = |n: u32| Said { id: format!("u{n}"), y: 0., asked: false };
        let mut messages = Messages { told: (1..5).map(told).collect(), ..Messages::default() };
        messages.renew(&conv, vec![held(5)]);
        assert_eq!((messages.count(), messages.id(3), messages.id(4)), (5, "u4", "u5"));
        // The page with the last two of them came.
        conv.older(&J::parse(r#"{"items":[{"id":"u3","kind":"user","at":30,"text":"Three"},{"id":"u4","kind":"user","at":40,"text":"Four"}],"more":true}"#).unwrap());
        messages.renew(&conv, vec![held(3), held(4), held(5)]);
        assert_eq!((messages.count(), messages.older, messages.id(1), messages.id(2)), (5, 2, "u2", "u3"));
    }

    #[test]
    fn what_came_of_a_message_is_the_last_that_was_said_after_as_many_steps_as_its_turn_says() {
        let step = |id: &str, turn: &str| format!(r#"{{"id":"{id}","kind":"step","turn":"{turn}","verb":"run","title":"Ran","what":"ls","state":"done"}}"#);
        let say = |id: &str, turn: &str, text: &str| format!(r#"{{"id":"{id}","kind":"text","turn":"{turn}","text":"{text}"}}"#);
        let ask = |id: &str| format!(r#"{{"id":"{id}","kind":"user","text":"Look"}}"#);
        let turn = |id: &str, more: &str| format!(r#"{{"id":"{id}","kind":"turn","began":1000{more}}}"#);
        let ended = r#","ms":9000,"end":"done""#;
        let came = |part: &str, items: &[String]| {
            let items: Vec<String> = items.iter().enumerate().map(|(at, item)| item.replacen('{', &format!(r#"{{"at":{},"#, at + 1), 1)).collect();
            let mut conv = Conversation::default();
            conv.apply(&J::parse(&format!(r#"{{"hello":1,"epoch":"e","part":{part}}}"#)).unwrap());
            conv.apply(&J::parse(&format!(r#"{{"n":1,"set":[{}]}}"#, items.join(","))).unwrap());
            // What the line of the turn says of its steps.
            let built = super::super::feed::build(&conv, &mut Default::default(), &Default::default(), 700., 0.);
            let line = built.rows.iter().find_map(|row| if let Body::Fold { label, .. } = &row.body { Some(label.clone()) } else { None }).unwrap_or_default();
            (what_came(&conv, "u1").map_or_else(|| "-".into(), |came| format!("{}{}", came.says, if came.asks { "?" } else { "" })), line)
        };
        let all = r#"{"from":1,"more":false,"left":{}}"#;
        let begins = say("x1", "t1", "I look at it first.");
        let ends = say("x2", "t1", "It is **right** now. All of it is.");
        // Before the first word one step was done, and three in all.
        let held = [ask("u1"), turn("t1", ended), step("s1", "t1"), begins.clone(), step("s2", "t1"), step("s3", "t1"), ends.clone(), ask("u2"), turn("t2", ""), say("x3", "t2", "Another")];
        assert_eq!(came(all, &held), ("3 steps · It is right now.".into(), "Worked for 9 s · 3 steps".into()));
        // It was told folded: with the number the program told.
        let folded = r#"{"from":1,"more":false,"left":{"t1":243}}"#;
        assert_eq!(came(folded, &[ask("u1"), turn("t1", ended), step("s3", "t1"), ends.clone()]), ("243 steps · It is right now.".into(), "Worked for 9 s · 243 steps".into()));
        // A question that waits, and what is said after it.
        let asks = r#"{"id":"a1","kind":"ask","turn":"t1","of":"choose","state":"open","title":"Which one?"}"#.to_owned();
        assert_eq!(came(all, &[ask("u1"), turn("t1", ""), step("s1", "t1"), begins.clone(), asks.clone()]).0, "Asked: Which one??");
        assert_eq!(came(all, &[ask("u1"), turn("t1", ""), step("s1", "t1"), asks.clone(), ends.clone()]).0, "1 step · It is right now.");
        // What a sub-agent says is no answer, and one sent into the work has
        // what was said next.
        let report = r#"{"id":"r1","kind":"text","turn":"t1","in":"s1","text":"A report"}"#.to_owned();
        assert_eq!(came(all, &[ask("u1"), turn("t1", ""), step("s1", "t1"), report]).0, "1 step");
        let into = r#"{"id":"u1","kind":"user","turn":"t1","text":"This one too"}"#.to_owned();
        assert_eq!(came(all, &[ask("u0"), turn("t1", ended), into, step("s1", "t1"), begins, ends]).0, "I look at it first.");
        assert_eq!(came(all, &[ask("u1")]).0, "-");
    }
}
