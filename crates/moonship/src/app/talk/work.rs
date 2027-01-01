//! What goes on by itself in a chat, as the list over the field has it, which
//! the line there opens. It has room of its own in the chat and covers
//! nothing, unless something is asked meanwhile or the chat is too low for
//! that. A sub-agent stands there by what it was begun for,
//! and under that what it does now; those that ended beside the ones at work
//! come after them, the worst first, with what came of each (0.48). A command
//! in the background is one line. There may be any number of them: the list
//! scrolls.

use super::feed::{called, letters, took};
use super::model::{Conversation, Item};
use super::now::time;
use super::reading::Spot;
use super::view::{Frame, Talk};
use crate::app::card::{self, Paint, tint};
use crate::app::glyphs::Style;
use crate::app::icons::Icon;
use crate::app::renderer::{Align, Mark};
use crate::app::sidebar::Rect;
use crate::app::theme::Theme;
use std::collections::HashSet;
use std::fmt::Write as _;

/// How high a command's row is, in points, and a sub-agent's, which has a
/// line under its name.
const ROW: f64 = 40.;
const TWO: f64 = 50.;
/// The air over the rows and under them; the room of the line between those
/// at work and those that ended, and of Stop All under the rows.
const PAD: f64 = 6.;
const RULE: f64 = 9.;
const FOOT: f64 = 36.;
/// The most of the rows in sight: half of one at the end says that there are
/// more. The most of the chat the list takes for itself, and the gap to the
/// line under it.
const MOST: f64 = 381.;
const PART: f64 = 0.4;
const GAP: f64 = 6.;

/// What goes on by itself: a sub-agent, or a command in the background.
#[derive(Debug, Clone, PartialEq)]
pub struct Work {
    pub id: String,
    pub agent: bool,
    /// The Terminal of an agent that this one began in a tab of its own: a
    /// press leads there (0.53).
    pub tab: Option<u32>,
    pub title: String,
    pub what: String,
    /// The letters `what` is in.
    pub letters: Style,
    pub since: Option<f64>,
    pub stop: bool,
    /// It asks the person something now.
    pub asks: bool,
    /// What a sub-agent does now, and since when, "" where that is not known;
    /// or what came of it.
    pub under: String,
    pub under_since: Option<f64>,
    /// How it ended, and how long it took: none while it goes on.
    pub ended: Option<(End, Option<f64>)>,
}

/// How a sub-agent ended, the worst first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum End {
    Failed,
    Stopped,
    Done,
}

impl Work {
    /// One that goes on.
    fn on(item: &Item, conv: &Conversation) -> Work {
        let agent = item.str("verb") == "agent";
        let (words, told) = called(item);
        let alone = told || agent && !words.is_empty();
        let does = item.j.get("does").filter(|_| agent);
        Work {
            id: item.id.clone(),
            agent,
            tab: None,
            title: if alone { words.clone() } else { item.str("title").to_owned() },
            what: if alone { String::new() } else { words },
            letters: letters(item.str("verb")),
            since: item.j.num("began").filter(|b| *b > 1e12).or_else(|| conv.doing_since.get(&item.id).copied()),
            stop: item.j.flag("stop"),
            asks: false,
            under: does.and_then(|does| does.str("text")).unwrap_or_default().to_owned(),
            under_since: does.and_then(|does| does.num("since")),
            ended: None,
        }
    }

    /// A sub-agent that ended; none of a step that never ran.
    fn over(item: &Item, conv: &Conversation) -> Option<Work> {
        let (end, words) = match item.str("state") {
            "failed" => (End::Failed, "Failed"),
            "stopped" => (End::Stopped, "Stopped"),
            "done" => (End::Done, "Done"),
            _ => return None,
        };
        let under = item.j.str("came").unwrap_or(words).to_owned();
        Some(Work { under, under_since: None, stop: false, ended: Some((end, item.j.num("ms"))), ..Work::on(item, conv) })
    }

    fn high(&self) -> f64 {
        if self.agent { TWO } else { ROW }
    }

    /// The line under a sub-agent's name: that it is one, where no more is
    /// known of it.
    fn below(&self) -> &str {
        if self.tab.is_some() && self.under.is_empty() {
            "In a tab of its own"
        } else if self.agent && self.under.is_empty() {
            "Sub-agent"
        } else { &self.under }
    }
}

/// Whether an item is the step of a sub-agent of the agent's own.
fn of_agent(item: &Item) -> bool {
    item.kind == "step" && item.inside.is_none() && item.str("verb") == "agent"
}

/// What goes on by itself now: sub-agents at work and steps in the
/// background, in the order they began.
pub fn works(conv: &Conversation) -> Vec<Work> {
    let open: HashSet<&str> = conv.going().filter(|item| item.kind == "ask").filter_map(|item| item.j.str("in")).collect();
    let on = conv.going().filter(|item| item.kind == "step" && item.inside.is_none());
    on.filter(|item| item.j.flag("background") || of_agent(item)).map(|item| Work { asks: open.contains(item.id.as_str()), ..Work::on(item, conv) }).collect()
}

/// The agents this one began in tabs of their own (`moonship ask`, `moonship
/// assign`), as the chat's program tells of them: those at work or that ask,
/// and those that are done, stopped or failed, whose tabs are there still. The
/// first begun first (0.53).
pub fn tabs(conv: &Conversation) -> Vec<Work> {
    let one = |helper: &crate::chat::js::J| {
        let word = |key: &str| helper.str(key).unwrap_or_default().trim().to_owned();
        let tab = word("terminal").parse().ok()?;
        let (at, says, about) = (word("at"), word("says"), word("about"));
        let ended = match at.as_str() {
            "works" | "asks" => None,
            "failed" => Some((End::Failed, None)),
            "stopped" => Some((End::Stopped, None)),
            _ => Some((End::Done, None)),
        };
        let under = [says, about].into_iter().find(|words| !words.is_empty()).unwrap_or_default();
        Some(Work { id: format!("tab-{tab}"), agent: true, tab: Some(tab), title: super::text::as_is(&word("name")), what: String::new(), letters: Style::Entry, since: None, stop: false, asks: at == "asks", under: super::text::as_is(&under), under_since: None, ended })
    };
    conv.state.arr("helpers").iter().filter_map(one).collect()
}

/// The sub-agents that ended beside those at work, in a turn of theirs or
/// after the first of them began: the worst first, then the newest.
pub fn over(conv: &Conversation) -> Vec<Work> {
    let at_work = || conv.going().filter(|item| of_agent(item));
    let Some(first) = at_work().next() else { return Vec::new() };
    let turns: HashSet<&str> = at_work().filter_map(|item| item.turn.as_deref()).collect();
    // None of theirs is before the first turn they are in.
    let heads: Option<Vec<&Item>> = turns.iter().map(|turn| conv.get(turn)).collect();
    let since = heads.map_or(&conv.items[..], |heads| conv.from(heads.into_iter().fold(first, |first, head| if head.at < first.at { head } else { first })));
    let beside = |item: &&Item| of_agent(item) && (item.at > first.at || item.turn.as_deref().is_some_and(|turn| turns.contains(turn)));
    let mut over: Vec<Work> = since.iter().rev().filter(beside).filter_map(|item| Work::over(item, conv)).collect();
    over.sort_by_key(|work| work.ended.map(|(end, _)| end));
    over
}

/// Where the list is, in pixels.
struct List {
    card: Rect,
    /// Where its rows are seen, and how far they can be scrolled, in points.
    inside: Rect,
    most: f64,
    /// Each row with its Stop; the line between those at work and those that
    /// ended; and Stop All.
    rows: Vec<(Rect, Option<Rect>)>,
    rule: Option<i32>,
    all: Option<Rect>,
}

impl Talk {
    /// Its rows: what goes on, then what ended beside it.
    fn listed(&self) -> impl Iterator<Item = &Work> {
        self.reading.works.iter().chain(&self.reading.over)
    }

    /// How high all its rows are, in points, and Stop All under them.
    fn list_whole(&self) -> (f64, f64) {
        let rows = 2. * PAD + self.listed().map(Work::high).sum::<f64>() + if self.reading.over.is_empty() { 0. } else { RULE };
        (rows, if self.reading.works.iter().filter(|work| work.stop).count() >= 2 { FOOT } else { 0. })
    }

    /// How high the list that is open stands over the line, with the gap
    /// between them, where the chat has `spare` of its `room` points left:
    /// what goes on, or else what the agent does, one at a time.
    pub(super) fn lists_high(&self, spare: f64, room: f64) -> f64 {
        let shows = self.reading.listed && self.panel.is_none() && self.approval().is_none() && !self.question_shown();
        let (rows, foot) = self.list_whole();
        let most = (MOST + foot).min(room * PART).min(spare - GAP);
        let high = if shows && most >= (rows + foot).min(TWO + 2. * PAD + foot) { (rows + foot).min(most) + GAP } else { 0. };
        self.reading.list_high.set(high);
        high + self.todos_high(if high > 0. { 0. } else { spare }, room)
    }

    /// The list over the line, as high as there is room and need: in the
    /// place the dock has for it, else over the conversation.
    fn list_place(&self, frame: &Frame) -> Option<List> {
        if !self.reading.listed || frame.strip.height == 0 {
            return None;
        }
        let px = |v: f64| frame.px(v);
        let on = self.reading.works.len();
        let (whole, foot) = self.list_whole();
        let own = Some(self.reading.list_high.get()).filter(|high| *high > 0.).zip(self.reading.line_row);
        let (seen, low) = match own {
            Some((high, row)) => (whole.min(high - GAP - foot), row.y - px(GAP)),
            None => {
                let room = f64::from(frame.strip.y - frame.feed.y) / frame.scale - 16. - foot;
                (whole.min(MOST).min(room.max(TWO + 2. * PAD)), frame.strip.y - px(GAP))
            }
        };
        let height = px(seen) + px(foot);
        let card = Rect { x: frame.column.x, y: low - height, width: frame.column.width, height };
        let most = whole - seen;
        let mut y = PAD - crate::between(self.reading.scrolled, 0., most);
        let mut rule = None;
        let mut rows = Vec::with_capacity(on + self.reading.over.len());
        for (k, work) in self.listed().enumerate() {
            if k == on {
                rule = Some(card.y + px(y + RULE / 2.));
                y += RULE;
            }
            let (top, foot) = (px(y), px(y + work.high()));
            y += work.high();
            let row = Rect { x: card.x + px(PAD), y: card.y + top, width: card.width - 2 * px(PAD), height: foot - top };
            let stop = work.stop.then(|| Rect { x: row.x + row.width - px(62.), y: row.y + (row.height - px(24.)) / 2, width: px(54.), height: px(24.) });
            rows.push((row, stop));
        }
        let all = (foot > 0.).then(|| Rect { x: card.x + card.width - px(PAD + 78.), y: card.y + px(seen) + (px(foot) - px(PAD) - px(24.)) / 2, width: px(70.), height: px(24.) });
        let inside = Rect { x: card.x + 1, y: card.y + 1, width: card.width - 2, height: px(seen) - 2 };
        Some(List { card, inside, most, rows, rule, all })
    }

    /// What of the list is at a point.
    pub(super) fn listed_at(&self, frame: &Frame, x: f64, y: f64) -> Option<Spot> {
        let has = |r: &Rect| r.contains(x, y);
        let list = self.list_place(frame).filter(|list| has(&list.card))?;
        if list.all.as_ref().is_some_and(has) {
            return Some(Spot::HaltAll);
        }
        let row = list.rows.iter().zip(self.listed()).find(|((row, _), _)| has(row) && has(&list.inside));
        Some(row.map_or(Spot::Card, |((_, stop), work)| if stop.as_ref().is_some_and(has) { Spot::Halt(work.id.clone()) } else { Spot::Work(work.id.clone()) }))
    }

    /// What can be pressed in it, from the top, each where it is: also in the
    /// rows that are scrolled away.
    pub(super) fn listed_parts(&self, frame: &Frame) -> Vec<(Rect, Spot)> {
        let Some(list) = self.list_place(frame) else { return vec![] };
        let mut parts = vec![];
        for ((row, stop), work) in list.rows.iter().zip(self.listed()) {
            parts.push((*row, Spot::Work(work.id.clone())));
            parts.extend(stop.map(|stop| (stop, Spot::Halt(work.id.clone()))));
        }
        parts.extend(list.all.map(|all| (all, Spot::HaltAll)));
        parts
    }

    /// Scrolls its rows as far as they must for the one of `id` to be seen
    /// whole.
    pub(super) fn list_to(&mut self, frame: &Frame, id: &str) {
        let Some(list) = self.list_place(frame) else { return };
        let Some((row, _)) = list.rows.iter().zip(self.listed()).find(|(_, work)| work.id == id).map(|(row, _)| *row) else { return };
        let (over, under) = (list.inside.y - row.y, row.y + row.height - list.inside.y - list.inside.height);
        if over > 0 || under > 0 {
            self.list_by(list.most, f64::from(if over > 0 { over } else { -under }) / frame.scale);
        }
    }

    /// Moves its rows by `dy` points, down where that is more than nothing,
    /// where the point is on it: whether they moved, or none where the wheel
    /// is not the list's.
    pub fn scroll_list(&mut self, frame: &Frame, x: f64, y: f64, dy: f64) -> Option<bool> {
        if !self.reading.listed && self.todos_at(x, y) {
            return self.scroll_todos(frame, x, y, dy);
        }
        let list = self.list_place(frame).filter(|list| list.card.contains(x, y))?;
        // With all of it in sight in its own room the wheel is the chat's.
        if list.most == 0. && !self.reading.list_floats() {
            return None;
        }
        Some(self.list_by(list.most, dy))
    }

    /// The same by so many times what is seen of it; whether it is open.
    pub fn page_list(&mut self, frame: &Frame, pages: f64) -> bool {
        let Some(list) = self.list_place(frame) else { return false };
        self.list_by(list.most, pages * f64::from(list.inside.height) / frame.scale * 0.85);
        true
    }

    fn list_by(&mut self, most: f64, dy: f64) -> bool {
        let was = crate::between(self.reading.scrolled, 0., most);
        self.reading.scrolled = crate::between(was - dy, 0., most);
        self.reading.scrolled != was
    }

    pub(super) fn paint_list(&self, frame: &Frame, p: &mut Paint<'_, '_>, t: &Theme, spin: u8) {
        let Some(list) = self.list_place(frame) else { return };
        let c = &t.chrome;
        if self.reading.list_floats() {
            card::small(list.card, 12., frame.scale, t, p.marks);
        } else {
            let r = list.card;
            p.marks.push(Mark::Edge { x: r.x, y: r.y, width: r.width as u16, height: r.height as u16, radius: p.px(10.) as u16, line: p.px(1.).max(1) as u16, color: c.edge });
        }
        if let Some(all) = list.all {
            let lit = self.reading.hover == Some(Spot::HaltAll);
            p.fill(all, 12., tint(c.label, if lit { 0x26 } else { 0x14 }));
            p.text(all, "Stop All", Style::Note, Align::Center, c.label);
        }
        let page = p.clip();
        p.marks.push(Mark::Clip(Some(page.map_or(list.inside, |page| list.inside.within(page)))));
        if let Some(y) = list.rule {
            p.fill(Rect { x: list.card.x + p.px(14.), y, width: list.card.width - p.px(28.), height: p.px(1.).max(1) }, 0., c.edge);
        }
        let now = self.conv.now();
        for (at, work) in list.rows.iter().zip(self.listed()).filter(|((row, _), _)| row.within(list.inside).height > 0) {
            self.paint_work(work, *at, p, t, spin, now);
        }
        p.marks.push(Mark::Clip(page));
    }

    /// One row, with its Stop.
    fn paint_work(&self, work: &Work, (row, stop): (Rect, Option<Rect>), p: &mut Paint<'_, '_>, t: &Theme, spin: u8, now: f64) {
        let c = &t.chrome;
        if self.reading.hover == Some(Spot::Work(work.id.clone())) {
            p.fill(row, 8., c.hover);
        }
        let (sign, ink) = match work.ended {
            // A ring says that the agent works: a command goes on alone.
            None if work.agent => (Icon::Spinner(spin), t.accent()),
            None => (Icon::Prompt, c.secondary),
            Some((End::Failed, _)) => (Icon::Failed, c.status[4]),
            Some((End::Stopped, _)) => (Icon::Unfinished, c.tertiary),
            Some((End::Done, _)) => (Icon::Complete, c.tertiary),
        };
        p.sized(Rect { x: row.x + p.px(10.), y: row.y + (row.height - p.px(16.)) / 2, width: p.px(16.), height: p.px(16.) }, sign, 14., ink);
        let (x, right) = (row.x + p.px(36.), stop.map_or(row.x + row.width, |stop| stop.x) - p.px(8.));
        // A sub-agent's name, and what it does under it.
        let below = work.below();
        let line = if below.is_empty() { row } else { Rect { y: row.y + p.px(6.), height: p.px(20.), ..row } };
        let took = match work.ended {
            Some((_, ms)) => ms.filter(|ms| *ms >= 1000.).map(took),
            None => time(work.since, now),
        };
        let long = took.as_ref().map_or(0, |time| p.px(Style::Note.wide(time) + 10.));
        if let Some(time) = &took {
            p.text(Rect { x: right - long, width: long, ..line }, time, Style::Note, Align::End, c.tertiary);
        }
        let mut end = right - long;
        if work.asks {
            p.text(Rect { x: end - p.px(70.), width: p.px(66.), ..line }, "Asks you", Style::Note, Align::End, c.status[2]);
            end -= p.px(74.);
        }
        let wide = p.px(Style::Tab.wide(&work.title) + 8.).min(end - x).max(0);
        let quiet = matches!(work.ended, Some((End::Stopped | End::Done, _)));
        p.text(Rect { x, width: wide, ..line }, &work.title, Style::Tab, Align::Start, if quiet { c.secondary } else { c.label });
        p.text(Rect { x: x + wide, width: (end - x - wide).max(0), ..line }, &work.what, work.letters, Align::Start, c.secondary);
        if !below.is_empty() {
            let line = Rect { y: row.y + p.px(26.), height: p.px(18.), ..row };
            let since = time(work.under_since, now);
            let long = since.as_ref().map_or(0, |time| p.px(Style::Note.wide(time) + 8.));
            let wide = p.px(Style::Note.wide(below) + 2.).min(right - long - x).max(0);
            p.text(Rect { x, width: wide, ..line }, below, Style::Note, Align::Start, if matches!(work.ended, Some((End::Failed, _))) { c.status[4] } else { c.secondary });
            if let Some(time) = &since {
                p.text(Rect { x: x + wide + p.px(6.), width: long, ..line }, time, Style::Note, Align::Start, c.tertiary);
            }
        }
        if let Some(stop) = stop {
            let lit = self.reading.hover == Some(Spot::Halt(work.id.clone()));
            p.fill(stop, 12., tint(c.label, if lit { 0x26 } else { 0x14 }));
            p.text(stop, "Stop", Style::Note, Align::Center, c.label);
        }
    }

    /// Lines for the control channel's `describe`.
    pub(super) fn describe_list(&self, frame: &Frame, out: &mut String) {
        let Some(list) = self.list_place(frame) else { return };
        let r = list.card;
        let _ = writeln!(out, "talk-works {} {} {} {} {} {:.0} of {:.0}", self.terminal, r.x, r.y, r.width, r.height, crate::between(self.reading.scrolled, 0., list.most), list.most);
        if let Some(a) = list.all {
            let _ = writeln!(out, "talk-work-stop-all {} {} {} {} {}", self.terminal, a.x, a.y, a.width, a.height);
        }
        for ((row, stop), work) in list.rows.iter().zip(self.listed()) {
            let r = row.within(list.inside);
            if r.height == 0 {
                continue;
            }
            let words = [&work.title, &work.what, work.below()].into_iter().filter(|words| !words.is_empty()).collect::<Vec<_>>().join(" · ");
            let time = time(work.under_since, self.conv.now()).map(|time| format!(" {time}")).unwrap_or_default();
            let end = work.ended.map(|(end, _)| format!(" ended {end:?}")).unwrap_or_default();
            let _ = writeln!(out, "talk-work {} {} {} {} {} {words}{time}{}{end}", work.id, r.x, r.y, r.width, r.height, if work.asks { " asks" } else { "" });
            if let Some(s) = stop {
                let _ = writeln!(out, "talk-work-stop {} {} {} {} {}", work.id, s.x, s.y, s.width, s.height);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chat::js::J;

    #[test]
    fn agents_in_tabs_of_their_own_are_known_by_their_tab_whatever_became_of_them() {
        let mut conv = Conversation::default();
        conv.apply(&J::parse(r#"{"n":1,"state":{"helpers":[{"terminal":"7","name":"Codex","at":"works","about":"Look at the list"},{"terminal":"8","name":"Pi","at":"asks","says":"Which one?","about":"Tidy"},{"terminal":"9","name":"Codex","at":"failed"},{"name":"Codex","at":"works"}]}}"#).unwrap());
        let all: Vec<_> = tabs(&conv).into_iter().map(|work| (work.tab, work.asks, work.under, work.ended.map(|(end, _)| end))).collect();
        assert_eq!(all, [(Some(7), false, "Look at the list".into(), None), (Some(8), true, "Which one?".into(), None), (Some(9), false, String::new(), Some(End::Failed))]);
    }

    #[test]
    fn a_sub_agent_is_listed_with_what_it_does_and_the_ended_beside_it_the_worst_first() {
        let mut conv = Conversation::default();
        let step = |id: &str, turn: &str, at: u32, more: &str| format!(r#"{{"id":"{id}","kind":"step","turn":"{turn}","at":{at},"verb":"agent","title":"Asking a sub-agent","what":"Look at {id}",{more}}}"#);
        let steps = [
            step("old", "t0", 1, r#""state":"done""#),
            step("a", "t1", 3, r#""state":"done","ms":5000,"came":"Two of them fail.""#),
            step("b", "t1", 4, r#""state":"doing","does":{"text":"Run the tests","since":1000}"#),
            step("c", "t1", 5, r#""state":"doing""#),
            step("d", "t2", 7, r#""state":"stopped""#),
            step("e", "t2", 8, r#""state":"failed","came":"You’ve hit your weekly limit""#),
            step("f", "t2", 9, r#""state":"done""#),
        ];
        conv.apply(&J::parse(&format!(r#"{{"n":1,"set":[{}]}}"#, steps.join(","))).unwrap());
        let said = |works: &[Work]| works.iter().map(|work| format!("{}: {}", work.title, work.under)).collect::<Vec<_>>();
        // What is not known of one is not said.
        assert_eq!(said(&works(&conv)), ["Look at b: Run the tests", "Look at c: "]);
        assert_eq!(works(&conv)[1].below(), "Sub-agent");
        assert_eq!(said(&over(&conv)), ["Look at e: You’ve hit your weekly limit", "Look at d: Stopped", "Look at f: Done", "Look at a: Two of them fail."]);
        conv.apply(&J::parse(&format!(r#"{{"n":2,"set":[{},{}]}}"#, step("b", "t1", 4, r#""state":"done""#), step("c", "t1", 5, r#""state":"done""#))).unwrap());
        assert!(works(&conv).is_empty() && over(&conv).is_empty(), "none is at work");
    }
}
