//! Several questions of one card, each in its turn. They stand in a row at
//! the card's foot, right over its buttons: each by the agent's short name for
//! it, and with what was answered, so that all of it is read before it goes.
//! A press goes to any of them, as it was left. The card grows upwards, so
//! that its foot is what stays where it is from one question to the next; and
//! each has the same width, so that none moves as another gets its answer.

use super::asking::{Asking, Pick};
use super::model::Item;
use super::question::recommended;
use super::text;
use crate::app::{
    card::{Paint, tint},
    glyphs::Style,
    icons::Icon,
    renderer::Align,
    sidebar::Rect,
    theme::Theme,
};
use crate::chat::js::J;

/// The most questions of a card that stand so; how high each is in points,
/// the room between two and under all of them, and the least width of one.
const MOST: usize = 8;
const HIGH: f64 = 26.;
const GAP: f64 = 6.;
const UNDER: f64 = 12.;
const LEAST: f64 = 112.;
/// The room before and after its words, and that of its tick.
const SIDE: f64 = 10.;
const TICK: f64 = 16.;
/// The room between a name and the answer after it.
const APART: f64 = 7.;

/// One of them: its name, what was answered, and whether it was passed over;
/// and of a form's field whether that is done, and does not fit.
struct Each {
    name: String,
    answer: String,
    passed: bool,
    done: bool,
    wrong: bool,
}

/// All of them, in so many columns.
pub(super) struct InTurn {
    each: Vec<Each>,
    columns: usize,
}

/// Whether the questions of `ask` stand in a row.
pub(super) fn stand(ask: &Item) -> bool {
    (2..=MOST).contains(&ask.j.arr("questions").len())
}

/// What was answered to question `n` in words: the names of what was chosen,
/// and one's own words, which stand in quotes where they are a note to it.
pub(super) fn answer_of(asking: &Asking, n: usize, q: &J) -> String {
    let chosen = asking.chosen.get(n).map_or(&[][..], Vec::as_slice);
    let name = |choice: &J| choice.str("plain").or(choice.str("name")).map(|name| recommended(name).0.to_owned());
    let named = |id: &String| q.arr("choices").iter().find(|choice| choice.str("id") == Some(id)).and_then(name).unwrap_or_else(|| id.clone());
    let in_a_line = |words: &str| words.split_whitespace().collect::<Vec<_>>().join(" ");
    let own = asking.own.get(n).filter(|own| own.on && !own.blank()).map(|own| in_a_line(&own.words.field.value));
    let answer = chosen.iter().map(named).chain(own).collect::<Vec<_>>().join(", ");
    match asking.note_of(n, q) {
        Some(note) => format!("{answer} · “{}”", in_a_line(note)),
        None => answer,
    }
}

impl InTurn {
    /// Those of `ask` in a card `width` points wide; none where it asks one
    /// thing, or so many that they are only counted.
    pub fn of(ask: &Item, asking: &Asking, width: f64) -> Option<InTurn> {
        if !stand(ask) {
            return None;
        }
        let each: Vec<Each> = ask.j.arr("questions").iter().enumerate().map(|(n, q)| {
            let name = q.str("header").filter(|header| !header.trim().is_empty()).map_or_else(|| format!("Question {}", n + 1), text::as_is);
            let answer = answer_of(asking, n, q);
            let passed = answer.is_empty() && asking.passed.get(n) == Some(&true);
            let done = !answer.is_empty() && asking.field_done(n).unwrap_or(true);
            Each { name, answer, passed, done, wrong: asking.field_wrong(n) }
        }).collect();
        // As many in a row as have room, and no row with one alone where they
        // go on in the next.
        let fit = ((width - 32. + GAP) / (LEAST + GAP)).floor().max(1.) as usize;
        let columns = each.len().div_ceil(each.len().div_ceil(fit));
        Some(InTurn { each, columns })
    }

    fn rows(&self) -> usize {
        self.each.len().div_ceil(self.columns)
    }

    /// How high they stand over the buttons, with the room under them.
    pub fn high(&self) -> f64 {
        self.rows() as f64 * (HIGH + GAP) - GAP + UNDER
    }

    /// In words, for the control channel.
    pub fn told(&self) -> impl Iterator<Item = String> {
        self.each.iter().map(|each| format!("{} | {}{}", each.name, if each.passed { "Skipped" } else { &each.answer }, if each.wrong { " (wrong)" } else if each.done || each.answer.is_empty() { "" } else { " (not yet)" }))
    }

    /// Draws them down from `inner`'s top, in its width; `at` is the one shown.
    pub fn paint(&self, p: &mut Paint<'_, '_>, t: &Theme, inner: Rect, at: usize, hover: Option<&Pick>, hits: &mut Vec<(Pick, Rect)>) {
        let c = &t.chrome;
        let wide = (inner.width - p.px(GAP) * (self.columns as i32 - 1)) / self.columns as i32;
        for (n, each) in self.each.iter().enumerate() {
            let (row, column) = ((n / self.columns) as i32, (n % self.columns) as i32);
            let r = Rect { x: inner.x + column * (wide + p.px(GAP)), y: inner.y + row * p.px(HIGH + GAP), width: wide, height: p.px(HIGH) };
            let (pick, shown) = (Pick::Step(n), n == at);
            p.fill(r, 8., tint(c.label, if shown { 0x1c } else if hover == Some(&pick) { 0x12 } else { 0x0a }));
            let mut x = r.x + p.px(SIDE);
            let end = r.x + r.width - p.px(SIDE);
            if each.done {
                p.sized(Rect { x: x - p.px(1.), width: p.px(12.), ..r }, Icon::Check, 11., t.blue());
                x += p.px(TICK);
            }
            let answer = if each.passed { "Skipped" } else { &each.answer };
            // A long name leaves at least half of the room to the answer.
            let (name_wide, room) = (p.px(text::wide(Style::Entry, &each.name)) + 2, end - x);
            let kept = if answer.is_empty() { 0 } else { (p.px(text::wide(Style::Entry, answer) + APART) + 2).min(room / 2) };
            let name = Rect { x, width: name_wide.min(room - kept), ..r };
            p.text(name, &each.name, Style::Entry, Align::Start, if shown || each.answer.is_empty() && !each.passed { c.label } else { c.secondary });
            let after = Rect { x: name.x + name.width + p.px(APART) - 2, width: end - name.x - name.width - p.px(APART) + 4, ..r };
            p.text(after, answer, Style::Entry, Align::Start, if each.passed { c.tertiary } else if each.wrong { c.status[2] } else { c.label });
            hits.push((pick, r));
        }
    }
}
