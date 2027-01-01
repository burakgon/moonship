//! The list of what the agent does, over the field (0.49): in the row there
//! the step it is at and how much of it is done; and over that, once a press
//! opened it, its steps. It has room of its own in the chat and covers
//! nothing. Which list stands, and until when, the program says.

use super::feed::took;
use super::model::Conversation;
use super::view::{Frame, Talk};
use crate::app::card::{Paint, tint};
use crate::app::glyphs::Style;
use crate::app::icons::Icon;
use crate::app::kept;
use crate::app::renderer::{Align, Mark};
use crate::app::sidebar::Rect;
use crate::app::theme::Theme;
use std::cell::Cell;
use std::fmt::Write as _;

/// How high a step is, in points, the air over the first and under the last,
/// and the gap to the row under the list.
const ROW: f64 = 28.;
const PAD: f64 = 7.;
const GAP: f64 = 6.;
/// The most of its steps in sight: half of one says that there are more. And
/// the most of the chat it takes.
const MOST: f64 = 6.5;
const PART: f64 = 0.4;

thread_local! {
    /// Whether the lists of all chats are open, once that is known.
    static OPEN: Cell<Option<bool>> = const { Cell::new(None) };
}

fn place() -> Option<std::path::PathBuf> {
    kept::path("chat", &["to-dos"])
}

/// Whether a person has the lists open: for every chat, until they fold one.
pub fn open() -> bool {
    OPEN.get().unwrap_or_else(|| {
        let open = place().and_then(|path| kept::read(&path).ok().flatten()).is_some();
        OPEN.set(Some(open));
        open
    })
}

fn choose(open: bool) {
    OPEN.set(Some(open));
    if let Some(path) = place() {
        kept::later(&path, if open { b"open".to_vec() } else { Vec::new() }, None);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Next,
    Doing,
    Done,
}

#[derive(Debug, Default)]
pub struct Todos {
    /// The item it is, and its steps, each in the words for how it stands.
    of: String,
    pub steps: Vec<(String, State)>,
    /// The one it is at; none once all are done.
    pub at: Option<usize>,
    /// How far down the person scrolled it, in points: until then the step it
    /// is at stays in sight.
    scrolled: Option<f64>,
    /// How high it stands with the gap under it, and where it was drawn.
    high: Cell<f64>,
    card: Option<Rect>,
}

impl Todos {
    pub fn heard(&mut self, conv: &Conversation) {
        let plan = match conv.state.get("todos") {
            Some(told) => told.str("item").and_then(|id| conv.get(id)),
            // A program of before tells none: that of the turn that runs.
            None => conv.running().and_then(|turn| conv.from(turn).iter().rev().find(|item| item.kind == "plan" && item.turn.as_deref() == Some(turn.id.as_str()))),
        };
        let Some(plan) = plan else {
            (self.steps, self.at) = (Vec::new(), None);
            return;
        };
        if self.of != plan.id {
            (self.of, self.scrolled) = (plan.id.clone(), None);
        }
        self.steps = plan.j.arr("steps").iter().map(step).collect();
        self.at = self.steps.iter().position(|(_, state)| *state == State::Doing).or_else(|| self.steps.iter().position(|(_, state)| *state != State::Done));
    }

    pub fn done(&self) -> usize {
        self.steps.iter().filter(|(_, state)| *state == State::Done).count()
    }

    /// How high it stands over the row, with the gap between them.
    pub fn high(&self) -> f64 {
        self.high.get()
    }

    /// How far down it is scrolled where `seen` points of it are in sight,
    /// and how far it can be.
    fn scroll(&self, seen: f64) -> (f64, f64) {
        let most = (self.steps.len() as f64 * ROW + 2. * PAD - seen).max(0.);
        let to_it = self.at.map_or(most, |at| (at as f64 - 1.) * ROW);
        (crate::between(self.scrolled.unwrap_or(to_it), 0., most), most)
    }
}

/// A step's words, those for it under way where it is, and how it stands.
pub(super) fn step(step: &crate::chat::js::J) -> (String, State) {
    let state = match step.str("state") {
        Some("done") => State::Done,
        Some("doing") => State::Doing,
        _ => State::Next,
    };
    let words = step.str("does").filter(|_| state == State::Doing).or_else(|| step.str("text")).unwrap_or_default();
    (words.lines().map(str::trim).find(|line| !line.is_empty()).unwrap_or_default().to_owned(), state)
}

/// The letters of a step's words: the one under way is strong.
pub(super) fn letters(state: State) -> Style {
    if state == State::Doing { Style::Name } else { Style::Quiet }
}

/// Draws a step in the row `r`: done, it is struck through; under way it is
/// strong, with a ring while the agent `works`.
pub(super) fn paint_step(p: &mut Paint<'_, '_>, t: &Theme, r: Rect, (words, state): (&str, State), works: bool, spin: u8) {
    let c = &t.chrome;
    let sign = Rect { width: p.px(15.), ..r };
    let (style, ink) = (letters(state), if state == State::Done { c.tertiary } else { c.label });
    match state {
        State::Done => p.sized(sign, Icon::Complete, 15., c.tertiary),
        State::Doing if works => p.sized(sign, Icon::Spinner(spin), 15., t.accent()),
        _ => p.sized(sign, Icon::Dot, 15., if state == State::Doing { t.accent() } else { c.tertiary }),
    }
    let r = Rect { x: r.x + p.px(24.), width: r.width - p.px(24.), ..r };
    p.text(r, words, style, Align::Start, ink);
    if state == State::Done {
        let wide = p.px(style.wide_in(words, f64::from(r.width) / p.scale)).min(r.width);
        p.fill(Rect { x: r.x, y: r.y + r.height / 2 + p.px(0.5), width: wide, height: p.px(1.).max(1) }, 0., tint(c.tertiary, 0xff));
    }
}

impl Talk {
    /// How high the list stands over the row, with the gap between them,
    /// where the chat has `spare` of its `room` points left for it. Nothing
    /// else that opens over the field shares that place with it.
    pub(super) fn todos_high(&self, spare: f64, room: f64) -> f64 {
        let todos = &self.reading.todos;
        let shows = open() && !todos.steps.is_empty() && self.panel.is_none() && self.approval().is_none() && !self.question_shown();
        let whole = todos.steps.len() as f64 * ROW + 2. * PAD;
        let most = (MOST * ROW + 2. * PAD).min(room * PART).min(spare - GAP);
        let high = if shows && most >= whole.min(2. * ROW + PAD) { whole.min(most) + GAP } else { 0. };
        todos.high.set(high);
        high
    }

    /// Whether the list stands open but for the one of what goes on, which has
    /// its place.
    pub(super) fn todos_kept(&self) -> bool {
        open() && self.reading.todos.high() == 0. && !self.reading.list_floats()
    }

    /// Opens the lists of all chats, or folds them.
    pub(super) fn toggle_todos(&mut self) {
        choose(!open());
        self.reading.todos.scrolled = None;
    }

    /// For how long the turn has worked that the list is of, while one runs.
    pub(super) fn turn_time(&self) -> Option<String> {
        let now = self.conv.now();
        let began = self.conv.running()?.j.num("began").filter(|began| *began > 0. && *began <= now)?;
        Some(took((now - began).max(1000.)))
    }

    /// Draws the list over the line whose top is `row`, and returns its own.
    pub(super) fn paint_todos(&mut self, frame: &Frame, p: &mut Paint<'_, '_>, t: &Theme, row: i32) -> i32 {
        let high = self.reading.todos.high();
        if high == 0. {
            self.reading.todos.card = None;
            return row;
        }
        let y = row - p.px(high);
        let card = Rect { x: frame.column.x, y, width: frame.column.width, height: p.px(high - GAP) };
        self.reading.todos.card = Some(card);
        p.marks.push(Mark::Edge { x: card.x, y: card.y, width: card.width as u16, height: card.height as u16, radius: p.px(10.) as u16, line: p.px(1.).max(1) as u16, color: t.chrome.edge });
        let page = p.clip();
        let inside = Rect { y: card.y + 1, height: card.height - 2, ..card };
        p.marks.push(Mark::Clip(Some(page.map_or(inside, |page| inside.within(page)))));
        let works = self.working();
        for (r, step) in self.todo_rows(card, p.scale) {
            paint_step(p, t, r, (&step.0, step.1), works, self.spin);
        }
        p.marks.push(Mark::Clip(page));
        y
    }

    /// Its steps in sight, each where it is.
    fn todo_rows(&self, card: Rect, scale: f64) -> impl Iterator<Item = (Rect, &(String, State))> {
        let px = move |v: f64| (v * scale).round() as i32;
        let (from, _) = self.reading.todos.scroll(f64::from(card.height) / scale);
        let place = move |n: usize| {
            let top = PAD + n as f64 * ROW - from;
            Rect { x: card.x + px(10.), y: card.y + px(top), width: card.width - px(22.), height: px(top + ROW) - px(top) }
        };
        self.reading.todos.steps.iter().enumerate().map(move |(n, step)| (place(n), step)).filter(move |(r, _)| r.y + r.height > card.y && r.y < card.y + card.height)
    }

    /// Whether the point is on the list.
    pub(super) fn todos_at(&self, x: f64, y: f64) -> bool {
        self.reading.todos.card.is_some_and(|card| card.contains(x, y))
    }

    /// Moves its steps by `dy` points, as the wheel does: whether they moved,
    /// or none where the wheel is not the list's.
    pub(super) fn scroll_todos(&mut self, frame: &Frame, x: f64, y: f64, dy: f64) -> Option<bool> {
        let card = self.reading.todos.card.filter(|card| card.contains(x, y))?;
        let (was, most) = self.reading.todos.scroll(f64::from(card.height) / frame.scale);
        if most == 0. {
            return None;
        }
        self.reading.todos.scrolled = Some(crate::between(was - dy, 0., most));
        Some(self.reading.todos.scrolled != Some(was))
    }

    /// Lines for the control channel's `describe`.
    pub(super) fn describe_todos(&self, frame: &Frame, out: &mut String) {
        let Some(card) = self.reading.todos.card else { return };
        let id = self.terminal;
        let (from, most) = self.reading.todos.scroll(f64::from(card.height) / frame.scale);
        let _ = writeln!(out, "talk-todos {id} {} {} {} {} {from:.0} of {most:.0}", card.x, card.y, card.width, card.height);
        for (r, (words, state)) in self.todo_rows(card, frame.scale) {
            let _ = writeln!(out, "talk-todo {id} {} {} {} {} {state:?} {words}", r.x, r.y, r.width, r.height);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chat::js::J;

    #[test]
    fn the_list_that_stands_is_the_one_the_program_names() {
        let mut conv = Conversation::default();
        let steps = |two: &str| format!(r#"[{{"text":"Look","state":"done","does":"Looking"}},{{"text":"Mend\nit","state":"{two}","does":"Mending"}},{{"text":"Test","state":"next"}}]"#);
        let set = |n: u32, two: &str, state: &str| J::parse(&format!(r#"{{"n":{n},"set":[{{"id":"t","kind":"turn","at":1,"began":1000}},{{"id":"p","kind":"plan","turn":"t","at":2,"steps":{}}}],"state":{state}}}"#, steps(two))).unwrap();
        let mut todos = Todos::default();
        let mut stands = |conv: &Conversation| {
            todos.heard(conv);
            (todos.done(), todos.at.map(|at| todos.steps[at].0.clone()))
        };
        conv.apply(&set(1, "doing", r#"{"phase":"working","todos":{"item":"p","done":1,"of":3,"at":1}}"#));
        assert_eq!(stands(&conv), (1, Some("Mending".into())));
        conv.apply(&set(2, "next", r#"{"phase":"working"}"#));
        // A program of before tells no list, and the running turn has one.
        assert_eq!(stands(&conv), (1, Some("Mend".into())));
        conv.apply(&J::parse(r#"{"n":3,"set":[{"id":"t","kind":"turn","at":1,"began":1000,"end":"done"}],"state":{"phase":"quiet"}}"#).unwrap());
        assert_eq!(stands(&conv), (0, None));
        // It stands past its turn where the program says so.
        conv.apply(&J::parse(r#"{"n":4,"state":{"phase":"quiet","todos":{"item":"p","done":1,"of":3,"at":1}}}"#).unwrap());
        assert_eq!(stands(&conv), (1, Some("Mend".into())));
    }

    #[test]
    fn a_long_list_shows_the_step_it_is_at_until_the_person_scrolls_it() {
        let mut todos = Todos { steps: vec![(String::new(), State::Next); 20], at: Some(9), ..Todos::default() };
        assert_eq!(todos.scroll(196.), (8. * ROW, 20. * ROW + 2. * PAD - 196.));
        todos.at = Some(0);
        assert_eq!(todos.scroll(196.).0, 0.);
        (todos.at, todos.scrolled) = (Some(19), Some(30.));
        assert_eq!(todos.scroll(196.).0, 30.);
        todos.steps.truncate(3);
        assert_eq!(todos.scroll(196.), (0., 0.));
    }
}
