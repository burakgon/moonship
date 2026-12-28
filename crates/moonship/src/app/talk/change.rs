//! What an edit changed, read whole where it stands in the conversation:
//! each line with its number and its sign, in the colours of its file, what
//! changed within it marked, a long one on as many rows as it needs. Its
//! words are laid out as those of an answer are, so that they are chosen and
//! copied like them; what stands beside them is drawn here.

use super::feed::Act;
use super::model::Item;
use super::text::{self, Deco, Ink, Laid, Line, Run};
use crate::app::card::{Paint, tint};
use crate::app::changes::difference;
use crate::app::files::syntax;
use crate::app::glyphs::Style;
use crate::app::pane::thousands;
use crate::app::renderer::Align;
use crate::app::sidebar::Rect;
use crate::app::theme::Theme;
use crate::chat::diff;
use std::collections::VecDeque;
use std::ops::Range;

/// How many rows stand there at first, and how many at most once all of them
/// were asked for: what is longer is read in Changes.
const FIRST: usize = 400;
pub(super) const MOST: usize = 5000;
const STYLE: Style = Style::Printed;
/// The room between two places of a file, and that of a name over what is
/// its.
const GAP: f64 = 11.;
const NAME: f64 = 28.;
/// The edge of the box.
const EDGE: f64 = 1.;
/// How wide the numbers are at least. The sign begins so far after them, and
/// the words so far.
const NUMBERS: f64 = 32.;
const SIGN: f64 = 12.;
const WORDS: f64 = 26.;
/// How high a row is.
fn high() -> f64 {
    text::high_code(19.)
}

/// How high the line is that brings the rest.
pub const REST: f64 = 26.;

/// What a change has beside its words.
#[derive(Debug, Clone, Default)]
pub struct Beside {
    /// Each line: the row it begins on, its number where that is known, and
    /// its sign.
    lines: Vec<(usize, Option<u64>, char)>,
    /// The ground under lines that came or went, one under those that follow
    /// one another: from where to where, and whether they came.
    grounds: Vec<(f64, f64, bool)>,
    /// What changed within a line: its row, from where to where on it, and
    /// whether it came.
    changed: Vec<(usize, f64, f64, bool)>,
    /// Where lines of the file are left out.
    gaps: Vec<f64>,
    /// How wide the numbers are.
    numbers: f64,
    /// How many lines the change has, how many of them came and went, and
    /// whether all of them stand there.
    of: usize,
    counts: (usize, usize),
    all: bool,
}

impl Beside {
    /// What is known of it far from the view.
    pub fn far(&self) -> Beside {
        Beside { of: self.of, counts: self.counts, all: self.all, ..Beside::default() }
    }
}

/// A line as it is shown: four blanks for a tab, and by its name what is not
/// seen or turns the text around.
struct Shown {
    text: String,
    /// What stands for something else, which is never broken: where it is in
    /// what is shown, where that was written, and whether it is a name.
    stands: Vec<(Range<usize>, usize, bool)>,
}

impl Shown {
    fn of(line: &str) -> Shown {
        if line.bytes().all(|byte| (b' '..=b'~').contains(&byte)) {
            return Shown { text: line.to_owned(), stands: vec![] };
        }
        let (mut text, mut stands) = (String::with_capacity(line.len()), vec![]);
        for (at, c) in line.char_indices() {
            let from = text.len();
            match c {
                '\t' => text.push_str("    "),
                c if c.is_ascii_graphic() || c == ' ' || c.is_alphanumeric() => text.push(c),
                c => text.push_str(&text::as_is(c.encode_utf8(&mut [0; 4]))),
            }
            if text[from..].chars().ne([c]) {
                stands.push((from..text.len(), at, c != '\t'));
            }
        }
        Shown { text, stands }
    }

    /// Where in the line the byte `at` of what is shown was written.
    fn written(&self, at: usize, line: &str) -> usize {
        let past = self.stands.partition_point(|(shown, ..)| shown.start <= at);
        let Some((shown, from, _)) = past.checked_sub(1).map(|last| &self.stands[last]) else { return at };
        if at < shown.end {
            return *from;
        }
        from + line[*from..].chars().next().map_or(0, char::len_utf8) + at - shown.end
    }

    /// What is never broken, in order: a character with what is joined to it,
    /// or what stands for one.
    fn units(&self) -> impl Iterator<Item = Range<usize>> {
        let (mut at, plain) = (0, self.text.is_ascii());
        let mut next = self.stands.iter().map(|(shown, ..)| shown.clone()).peekable();
        std::iter::from_fn(move || {
            let rest = self.text.get(at..).filter(|rest| !rest.is_empty())?;
            let end = match next.next_if(|stands| stands.start == at) {
                Some(stands) => stands.end,
                None if plain => at + 1,
                None => at + vt::graphemes(rest).next().map_or(1, str::len),
            };
            Some(std::mem::replace(&mut at, end)..end)
        })
    }

    /// The runs of one ink, in order; each name is one of its own.
    fn inks(&self, language: syntax::Language) -> Vec<(Range<usize>, Ink)> {
        let mut inks: Vec<(Range<usize>, Ink)> = vec![];
        let mut names = self.stands.iter().filter(|(.., name)| *name).map(|(shown, ..)| shown).peekable();
        for (range, tone) in syntax::lex(language, &self.text) {
            let mut at = inks.last().map_or(0, |(last, _)| last.end);
            while at < range.end {
                while names.next_if(|name| name.end <= at).is_some() {}
                let (end, ink) = match names.peek() {
                    Some(name) if name.start <= at => (name.end, Ink::Amber),
                    Some(name) => (name.start.min(range.end), Ink::Tone(tone)),
                    None => (range.end, Ink::Tone(tone)),
                };
                inks.push((at..end, ink));
                at = end;
            }
        }
        inks
    }
}

/// How a line is put on rows: how wide the first is, how much less those
/// after it have, and how many there are at most.
struct Rows {
    room: f64,
    indent: f64,
    most: usize,
}

/// Where a line goes on, on another row: after a blank, where that leaves a
/// row two thirds full, else where it is full.
fn breaks(shown: &Shown, rows: &Rows, wide: &dyn Fn(&str) -> f64) -> Vec<usize> {
    let mut all = vec![];
    let text = shown.text.as_str();
    if wide(text) <= rows.room {
        return all;
    }
    let (mut from, mut used, mut blank, mut room) = (0, 0., None, rows.room);
    for unit in shown.units() {
        let width = wide(&text[unit.clone()]);
        if used + width > room + 0.01 && unit.start > from {
            let cut = blank.filter(|&(_, filled)| filled >= room * 2. / 3.).map_or(unit.start, |(after, _)| after);
            all.push(cut);
            if all.len() >= rows.most {
                break;
            }
            (from, used, blank, room) = (cut, wide(&text[cut..unit.start]), None, rows.room - rows.indent);
        }
        used += width;
        if &text[unit.clone()] == " " {
            blank = Some((unit.end, used));
        }
    }
    all
}

/// A change as it is laid out, line by line.
struct Sheet {
    laid: Laid,
    beside: Beside,
    y: f64,
    /// Where the words begin, and the room they have.
    left: f64,
    room: f64,
    cell: f64,
    /// How many rows may still come.
    left_over: usize,
}

impl Sheet {
    /// A name over the lines that are its: of a file, which opens it, or of a
    /// place in one.
    fn name(&mut self, name: &str, opens: bool) {
        let (x, y, width) = (self.left, self.y, text::wide(Style::Note, name).min(self.room));
        self.laid.decos.push(if opens {
            Deco::Named { x, y, width, height: NAME, path: name.to_owned() }
        } else {
            Deco::Word { x, y, width: self.room, height: NAME, text: text::as_is(name), style: Style::Note, ink: Ink::Tertiary, align: Align::Start }
        });
        self.y += NAME;
    }

    /// A line of the file, written from byte `start` of the change on;
    /// `changed` is what is new or gone in it.
    fn line(&mut self, (sign, number, line): (char, Option<u64>, &str), start: usize, shown: &Shown, changed: Option<Range<usize>>, language: syntax::Language) {
        let first = self.laid.lines.len();
        self.beside.lines.push((first, number, sign));
        let ascii = shown.text.is_ascii();
        let cell = self.cell;
        let wide = |text: &str| if ascii { cell * text.len() as f64 } else { text::wide(STYLE, text) };
        let rows = Rows { room: self.room, indent: 2. * cell, most: self.left_over };
        let cuts = breaks(shown, &rows, &wide);
        let cut = cuts.len() == self.left_over;
        let ends = cuts.into_iter().chain((!cut).then_some(shown.text.len()));
        let inks = shown.inks(language);
        let (mut from, mut ink, top) = (0, 0, self.y);
        for end in ends {
            let goes_on = from > 0;
            let mut row = Line { x: self.left, y: self.y, height: high(), goes_on: goes_on.then_some(0), ..Line::default() };
            let mut x = if goes_on { rows.indent } else { 0. };
            let mut at = from;
            while at < end {
                let (range, colour) = &inks[ink];
                let to = range.end.min(end);
                let text = &shown.text[at..to];
                let run = Run { x, width: wide(text), text: text.to_owned(), style: STYLE, ink: *colour, looks: 0, code: false, strike: false, link: None, src: start + shown.written(at, line), drawn: None };
                x += run.width;
                row.runs.push(run);
                ink += usize::from(to == range.end);
                at = to;
            }
            if let Some(changed) = &changed {
                let (a, b) = (changed.start.max(from), changed.end.min(end));
                if a < b {
                    let x = |at: usize| if goes_on { rows.indent } else { 0. } + wide(&shown.text[from..at]);
                    self.beside.changed.push((self.laid.lines.len(), self.left + x(a), self.left + x(b), sign == '+'));
                }
            }
            self.laid.lines.push(row);
            self.y += high();
            self.left_over -= 1;
            from = end;
        }
        self.beside.all &= !cut;
        if sign != ' ' {
            match self.beside.grounds.last_mut() {
                Some((_, bottom, came)) if *bottom == top && *came == (sign == '+') => *bottom = self.y,
                _ => self.beside.grounds.push((top, self.y, sign == '+')),
            }
        }
    }
}

/// Where a line that says where the next ones stand names the place by
/// numbers, and else the words it names it by.
fn place(said: &str) -> Result<(), &str> {
    let words = said.trim_start_matches('@').trim();
    if said.starts_with("@@ -") && words.split(' ').nth(1).is_some_and(|new| new.starts_with('+')) { Ok(()) } else { Err(words) }
}

/// The unified `diff` of the file `path`, or of those it names, laid out in a
/// box `room` points wide: its first rows, or, `whole`, all there are place
/// for.
pub fn laid(diff: &str, path: &str, room: f64, whole: bool) -> Laid {
    first(diff, path, room, if whole { MOST } else { FIRST })
}

/// The same, at most so many rows of it.
pub(super) fn first(diff: &str, path: &str, room: f64, most: usize) -> Laid {
    // "\ No newline at end of file" is no line of it.
    let parts: Vec<diff::Line<'_>> = diff::read(diff).filter(|part| !matches!(part, diff::Line::Place(said) if said.starts_with('\\'))).collect();
    let count = |sign: char| parts.iter().filter(|part| matches!(part, diff::Line::Of(one, ..) if *one == sign)).count();
    let counts = (count('+'), count('-'));
    let of = counts.0 + counts.1 + count(' ');
    let files = parts.iter().filter(|part| matches!(part, diff::Line::File(..))).count();
    let highest = parts.iter().filter_map(|part| if let diff::Line::Of(_, number, _) = part { Some(*number) } else { None }).take(most).max().unwrap_or(0);
    let cell = text::wide(STYLE, "0000000000") / 10.;
    let numbers = (highest.to_string().len() as f64 * cell + 6.).max(NUMBERS);
    let left = EDGE + numbers + WORDS;
    let mut sheet = Sheet {
        laid: Laid::default(),
        beside: Beside { numbers, of, counts, all: true, ..Beside::default() },
        y: EDGE,
        left,
        room: (room - left - EDGE - 8.).max(4. * cell),
        cell,
        left_over: most,
    };
    let mut language = syntax::language(path);
    // Whether lines are left out before the next, and whether their numbers
    // are the file's.
    let (mut apart, mut numbered, mut fresh) = (false, true, true);
    // What changed in each of the lines that follow and belong together.
    let mut changed: VecDeque<Option<Range<usize>>> = VecDeque::new();
    let sign = |k: usize| if let Some(diff::Line::Of(sign, ..)) = parts.get(k) { *sign } else { ' ' };
    for (k, part) in parts.iter().enumerate() {
        match *part {
            diff::Line::File(name, gone) => {
                language = syntax::language(name);
                (apart, numbered, fresh) = (false, true, true);
                if files > 1 {
                    if !sheet.laid.lines.is_empty() && sheet.left_over > 0 {
                        sheet.beside.gaps.push(sheet.y);
                    }
                    if sheet.left_over > 0 {
                        sheet.name(name, !gone);
                    }
                }
            }
            diff::Line::Place(said) => {
                let named = place(said).err();
                (apart, numbered) = (!fresh, named.is_none());
                if let Some(words) = named.filter(|words| !words.is_empty() && sheet.left_over > 0) {
                    if std::mem::take(&mut apart) {
                        sheet.beside.gaps.push(sheet.y);
                    }
                    sheet.name(words, false);
                }
            }
            diff::Line::Of(kind, number, line) => {
                if sheet.left_over == 0 {
                    sheet.beside.all = false;
                    break;
                }
                if std::mem::take(&mut apart) {
                    sheet.beside.gaps.push(sheet.y + GAP / 2.);
                    sheet.y += GAP;
                }
                fresh = false;
                if kind == '-' && (k == 0 || sign(k - 1) != '-') {
                    let gone = parts[k..].iter().take_while(|part| matches!(part, diff::Line::Of('-', ..))).count();
                    let came = parts[k + gone..].iter().take_while(|part| matches!(part, diff::Line::Of('+', ..))).count();
                    changed = pairs(&parts[k..k + gone], &parts[k + gone..k + gone + came], sheet.left_over).into();
                }
                let marked = if kind == ' ' { None } else { changed.pop_front().flatten() };
                let start = line.as_ptr() as usize - diff.as_ptr() as usize;
                sheet.line((kind, numbered.then_some(number), line), start, &Shown::of(line), marked, language);
            }
        }
    }
    if of == 0 {
        sheet.name("No lines changed", false);
    }
    let Sheet { mut laid, beside, y, .. } = sheet;
    laid.height = y + EDGE;
    laid.widest = room;
    laid.change = Some(Box::new(beside));
    laid
}

/// What changed within lines that went and those that came in their place,
/// each with the one beside it: first of those that went, then of the others.
/// No more than `most` of each are looked at.
fn pairs(gone: &[diff::Line<'_>], came: &[diff::Line<'_>], most: usize) -> Vec<Option<Range<usize>>> {
    let mut changed = vec![None; gone.len() + came.len()];
    for (n, two) in gone.iter().zip(came).take(most).enumerate() {
        if let (diff::Line::Of(_, _, old), diff::Line::Of(_, _, new)) = two {
            (changed[n], changed[gone.len() + n]) = difference(&Shown::of(old).text, &Shown::of(new).text);
        }
    }
    changed
}

/// The most the program tells of a change by itself: more than that is all
/// of it, as it was asked for.
const TOLD: usize = 64 << 10;

/// Whether the program told only the beginning of a change, of which `came`
/// and `went` are here: all of it comes once it is asked for.
fn is_cut(item: &Item, (came, went): (usize, usize)) -> bool {
    let told = |name: &str| item.j.num(name).unwrap_or(0.) as usize;
    if item.kind == "ask" { item.j.flag("cut") } else { came < told("add") || went < told("del") }
}

/// Whether its program has more of it than is here.
fn has_more(item: &Item) -> bool {
    !item.whole && item.str("diff").len() <= TOLD
}

/// Whether more of a change comes once it is asked for, of an item that was
/// not laid out.
pub fn cut(item: &Item) -> bool {
    let (came, went) = diff::counts(item.str("diff"));
    !item.str("diff").is_empty() && has_more(item) && is_cut(item, (came as usize, went as usize))
}

/// What stands under a change that is not there whole, and what a press on it
/// does: the rest of it comes in place, and only what is longer than one
/// reads in a conversation is left to Changes.
pub fn rest(item: &Item, laid: &Laid, whole: bool) -> Option<(String, Act)> {
    let beside = laid.change.as_ref()?;
    if super::given::read(item) {
        return super::given::rest(item, laid, beside.of).filter(|_| !whole);
    }
    let cut = is_cut(item, beside.counts);
    if beside.all && !cut {
        return None;
    }
    let all = if beside.all { !has_more(item) } else { whole };
    if all {
        return Some(("The rest is in Changes".into(), Act::More(item.id.clone())));
    }
    let words = if cut { "All lines".to_owned() } else { format!("All {} lines", thousands(beside.of)) };
    Some((words, Act::Whole(item.id.clone())))
}

/// The lines of a change as they read, each with its number and its sign.
pub fn words(laid: &Laid) -> String {
    let Some(beside) = &laid.change else { return String::new() };
    let mut out = vec![];
    for (k, (first, number, sign)) in beside.lines.iter().enumerate() {
        let end = beside.lines.get(k + 1).map_or(laid.lines.len(), |(next, ..)| *next);
        let mut line = number.map_or(String::new(), |number| format!("{number} "));
        line.push(if *sign == '-' { '−' } else { *sign });
        line.push(' ');
        line.extend(laid.lines[*first..end].iter().flat_map(|row| &row.runs).map(|run| run.text.as_str()));
        out.push(line.trim_end().to_owned());
    }
    out.join("\n")
}

/// What the lines of a change say as they are shown, one under the other.
pub fn said(diff: &str) -> String {
    let line = |part| if let diff::Line::Of(_, _, line) = part { Some(Shown::of(line).text + "\n") } else { None };
    diff::read(diff).filter_map(line).collect()
}

/// The change as it is copied where all of it was chosen: its lines with
/// their signs; what was read has none.
pub fn signed(diff: &str) -> String {
    if diff::counts(diff) == (0, 0) {
        return diff::read(diff).filter_map(|part| if let diff::Line::Of(_, _, line) = part { Some(line) } else { None }).collect::<Vec<_>>().join("\n");
    }
    diff::read(diff).filter_map(|part| if let diff::Line::Of(sign, _, line) = part { Some(format!("{sign}{line}")) } else { None }).collect::<Vec<_>>().join("\n")
}

/// The number of the line whose own number is at a point of the box.
pub(super) fn number_at(laid: &Laid, x: f64, y: f64) -> Option<usize> {
    let beside = laid.change.as_ref().filter(|beside| (0.0..beside.numbers + SIGN).contains(&x))?;
    let row = laid.lines.iter().position(|line| (line.y..line.y + line.height).contains(&y))?;
    let line = beside.lines.iter().rev().find(|(first, ..)| *first <= row)?;
    line.1.map(|number| number as usize)
}

/// What is chosen in a change, from one place to another, each a row and a
/// character of it: as the file has it, without numbers and signs.
pub fn chosen(laid: &Laid, from: (usize, usize), to: (usize, usize), diff: &str) -> String {
    let mut out = String::new();
    for (n, line) in laid.lines.iter().enumerate().take(to.0.saturating_add(1)).skip(from.0) {
        if n > from.0 && line.goes_on.is_none() {
            out.push('\n');
        }
        let (start, end) = (if n == from.0 { from.1 } else { 0 }, if n == to.0 { to.1 } else { usize::MAX });
        let mut before = 0;
        for run in &line.runs {
            let count = run.text.chars().count();
            let (a, b) = (start.saturating_sub(before).min(count), end.saturating_sub(before).min(count));
            before += count;
            if a < b {
                out.push_str(written(run, a, b, diff));
            }
        }
    }
    out
}

/// What the characters from `a` to `b` of a run were written as.
fn written<'d>(run: &Run, a: usize, b: usize, diff: &'d str) -> &'d str {
    let source = diff.get(run.src..).unwrap_or_default();
    let (mut at, mut from, mut to) = (0, None, 0);
    for (i, c) in source.char_indices() {
        // A name stands for one character, four blanks for a tab.
        let long = match (run.ink, c) {
            (Ink::Amber, _) => usize::MAX,
            (_, '\t') => 4,
            _ => 1,
        };
        if at >= b {
            break;
        }
        at = at.saturating_add(long);
        if at > a {
            from.get_or_insert(i);
            to = i + c.len_utf8();
        }
    }
    &source[from.unwrap_or(to)..to]
}

/// Draws the box of a change in `r` and what lies under its words and beside
/// them; of it only what is between the top and the foot of `clip`.
pub fn paint(laid: &Laid, p: &mut Paint<'_, '_>, t: &Theme, r: Rect, clip: Rect) {
    let Some(beside) = &laid.change else { return };
    let c = &t.chrome;
    p.fill(text::in_sight(r, clip, p.px(11.)), 11., c.edge);
    p.fill(text::in_sight(Rect { x: r.x + 1, y: r.y + 1, width: r.width - 2, height: r.height - 2 }, clip, p.px(10.)), 10., tint(t.background, 0xff));
    let dark = t.is_dark();
    let ink = |came: bool| c.status[if came { 3 } else { 4 }];
    let seen = |from: i32, to: i32| to >= clip.y && from <= clip.y + clip.height;
    let inner = Rect { x: r.x + 1, width: r.width - 2, ..r };
    // Down to where the next begins, whatever the size: the grounds of two
    // show no seam.
    let y = |points: f64| r.y + (points * p.scale).round() as i32;
    let (grounds, changed): (Vec<_>, Vec<_>) = (
        beside.grounds.iter().map(|&(from, to, came)| (y(from), y(to), came)).filter(|&(from, to, _)| seen(from, to)).collect(),
        beside.changed.iter().map(|&(row, from, to, came)| (y(laid.lines[row].y), y(laid.lines[row].y + high()), from, to, came)).filter(|&(top, foot, ..)| seen(top, foot)).collect(),
    );
    let gaps: Vec<i32> = beside.gaps.iter().map(|&at| y(at)).filter(|&at| seen(at, at)).collect();
    let numbers: Vec<_> = beside.lines.iter().map(|&(row, number, sign)| (y(laid.lines[row].y), number, sign)).filter(|&(top, ..)| seen(top, top + p.px(high()))).collect();
    for (from, to, came) in grounds {
        p.fill(text::in_sight(Rect { y: from, height: to - from, ..inner }, clip, 0), 0., tint(ink(came), 0x24));
    }
    for (top, foot, from, to, came) in changed {
        let x = r.x + p.px(from);
        p.fill(Rect { x, y: top, width: (r.x + p.px(to) - x).max(1), height: foot - top }, 2., tint(ink(came), if dark { 0x48 } else { 0x36 }));
    }
    for at in gaps {
        p.fill(Rect { y: at, height: 1, ..inner }, 0., c.rule);
    }
    for (top, number, sign) in numbers {
        let row = Rect { y: top, height: p.px(high()), ..inner };
        if let Some(number) = number {
            p.text(Rect { width: p.px(beside.numbers), ..row }, &number.to_string(), STYLE, Align::End, c.tertiary);
        }
        if sign != ' ' {
            p.text(Rect { x: row.x + p.px(beside.numbers + SIGN), width: p.px(WORDS - SIGN), ..row }, if sign == '+' { "+" } else { "−" }, STYLE, Align::Start, c.secondary);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::feed::{self, Body, Built, Cache, Opened, Row};
    use super::super::model::Conversation;
    use super::*;
    use crate::app::glyphs::Size;
    use crate::app::renderer::Mark;
    use crate::chat::js::J;

    fn step(id: &str, diff: &str) -> J {
        let (add, del) = diff::counts(diff);
        J::obj().with("id", id).with("kind", "step").with("at", 1.).with("verb", "edit").with("title", "Edited").with("what", "src/draw.rs").with("state", "done").with("add", add as f64).with("del", del as f64).with("diff", diff)
    }

    fn held(item: J) -> Conversation {
        let mut conv = Conversation::default();
        conv.apply(&J::obj().with("n", 1.).with("set", J::Arr(vec![item])));
        conv
    }

    fn opened(id: &str) -> Opened {
        let mut opened = Opened::default();
        opened.toggle(&Act::Step(id.into()));
        opened
    }

    fn change(built: &Built) -> (&Row, &Laid, Option<&str>) {
        built.rows.iter().find_map(|row| if let Body::Change { laid, more } = &row.body { Some((row, &**laid, more.as_deref())) } else { None }).unwrap()
    }

    fn added(lines: usize) -> String {
        format!("--- /dev/null\n+++ b/a.txt\n@@ -0,0 +1,{lines} @@\n{}", (1..=lines).map(|n| format!("+line {n}\n")).collect::<String>())
    }

    /// Where each row of a change ends, its words as they are shown.
    fn rows(laid: &Laid) -> Vec<(f64, String)> {
        laid.lines.iter().map(|line| (line.x + line.runs.last().map_or(0., |run| run.x + run.width), feed::line_text(line))).collect()
    }

    #[test]
    fn an_edit_opens_to_all_of_its_lines_with_their_numbers_and_signs() {
        let conv = held(step("e", "--- a/src/draw.rs\n+++ b/src/draw.rs\n@@ -8,18 +8,19 @@\n fn draw() {\n-    old();\n+    new();\n+    more();\n a\n b\n c\n d\n e\n f\n g\n h\n i\n j\n k\n l\n m\n n\n o\n p\n"));
        let built = feed::build(&conv, &mut Cache::default(), &opened("e"), 600., 0.);
        let (row, _, more) = change(&built);
        let said = feed::words(row);
        assert_eq!((said.lines().count(), more, row.act.clone()), (20, None, None), "{said}");
        assert!(said.starts_with("8   fn draw() {\n9 −     old();\n9 +     new();\n10 +     more();\n11   a\n") && said.ends_with("\n26   p"), "{said}");
    }

    #[test]
    fn a_long_line_goes_on_in_the_next_row_and_none_leaves_the_box() {
        let words = "let frame = self.compose(pane, size, theme); ".repeat(9);
        let wide = "ünlü bir satır, göğü çiz ".repeat(12);
        let diff = format!("--- a/x.rs\n+++ b/x.rs\n@@ -1,1 +1,3 @@\n {words}\n+{wide}\n+{}\n", "x".repeat(300));
        for room in [220., 420., 900.] {
            let laid = laid(&diff, "x.rs", room, false);
            let rows = rows(&laid);
            assert!(rows.iter().all(|(end, _)| *end <= room - 8.), "{room}: {rows:?}");
            // The words are all there, and a row that goes on says so.
            let whole = laid.lines.iter().zip(&rows).fold(String::new(), |all, (line, (_, text))| all + if line.goes_on.is_none() { "\n" } else { "" } + text);
            assert_eq!(whole, format!("\n{words}\n{wide}\n{}", "x".repeat(300)));
            assert_eq!(laid.height, EDGE + rows.len() as f64 * high() + EDGE);
            // Broken after a word where there is one near, and else where the
            // row is full.
            let broken = laid.lines.iter().zip(&rows).skip(1).take_while(|(line, _)| line.goes_on.is_some()).count();
            let far = |text: &str| text.rfind(' ').is_none_or(|at| (at + 1) * 3 <= (text.len() + 3) * 2);
            assert!(rows[..broken].iter().all(|(_, text)| text.ends_with(' ') || far(text)), "{room}: {rows:?}");
        }
        // A line that fits is one row, whatever is in it.
        assert_eq!(laid(&diff, "x.rs", 20_000., false).lines.len(), 3);
    }

    #[test]
    fn what_changed_within_a_line_is_marked_in_the_old_and_in_the_new() {
        let marks = |diff: &str, room: f64| {
            let laid = laid(diff, "a.rs", room, false);
            let cell = text::wide(STYLE, "0000000000") / 10.;
            laid.change.as_ref().unwrap().changed.iter().map(|&(row, from, to, came)| {
                let line = &laid.lines[row];
                let at = |x: f64| ((x - line.x - line.runs[0].x) / cell).round() as usize;
                (came, feed::line_text(line).chars().skip(at(from)).take(at(to) - at(from)).collect::<String>())
            }).collect::<Vec<_>>()
        };
        let two = |old: &str, new: &str| format!("@@ -1,2 +1,2 @@\n a\n-{old}\n+{new}\n");
        assert_eq!(marks(&two("let ink = theme.pink;", "let ink = theme.blue;"), 600.), [(false, "pink".into()), (true, "blue".into())]);
        // A tab is four blanks wide, and the words after it stay marked.
        assert_eq!(marks(&two("\tink(pink)", "\tink(blue)"), 600.), [(false, "pink".into()), (true, "blue".into())]);
        // Lines with little in common are other lines.
        assert_eq!(marks(&two("fn a() {}", "struct Orbit;"), 600.), []);
        // Each line beside its own, and what goes on in the next row there.
        let long = |word: &str| format!("{} {word} {}", "a".repeat(30), "b".repeat(30));
        let both = format!("@@ -1,2 +1,2 @@\n-one = 1\n-{}\n+one = 2\n+{}\n", long("pink"), long("blue"));
        assert_eq!(marks(&both, 300.), [(false, "1".into()), (false, "pink".into()), (true, "2".into()), (true, "blue".into())]);
        // The end of a file without a line's end parts nothing.
        assert_eq!(marks("@@ -1 +1 @@\n-ink = 1\n\\ No newline at end of file\n+ink = 2\n\\ No newline at end of file\n", 600.).len(), 2);
    }

    #[test]
    fn a_very_long_change_shows_its_first_rows_and_all_of_them_in_place() {
        let conv = held(step("e", &added(1240)));
        let mut open = opened("e");
        let at = |open: &Opened| {
            let built = feed::build(&conv, &mut Cache::default(), open, 600., 0.);
            let (row, laid, more) = change(&built);
            (laid.lines.len(), more.map(str::to_owned), row.act.clone())
        };
        assert_eq!(at(&open), (400, Some("All 1,240 lines".into()), Some(Act::Whole("e".into()))));
        open.whole.insert("e".into());
        assert_eq!(at(&open), (1240, None, None));
        // One line that needs more rows than that is no exception.
        let laid = laid(&format!("@@ -0,0 +1,1 @@\n+{}\n", "word ".repeat(60_000)), "a.txt", 400., false);
        assert_eq!((laid.lines.len(), laid.change.as_ref().unwrap().all), (400, false));
        // What nobody reads in a conversation is left to Changes.
        let conv = held(step("e", &added(9000)));
        let built = feed::build(&conv, &mut Cache::default(), &open, 600., 0.);
        let (row, laid, more) = change(&built);
        assert_eq!((laid.lines.len(), more, row.act.clone()), (5000, Some("The rest is in Changes"), Some(Act::More("e".into()))));
    }

    #[test]
    fn a_change_told_only_in_part_says_that_there_is_more_of_it() {
        let whole = added(300);
        let part: String = whole.lines().take(100).map(|line| format!("{line}\n")).collect();
        let conv = held(step("e", &whole).with("diff", part.as_str()));
        let built = feed::build(&conv, &mut Cache::default(), &opened("e"), 600., 0.);
        let (row, laid, more) = change(&built);
        assert_eq!((laid.lines.len(), more, row.act.clone()), (97, Some("All lines"), Some(Act::Whole("e".into()))));
        assert!(cut(conv.get("e").unwrap()) && !cut(held(step("e", &whole)).get("e").unwrap()));
    }

    /// Of a change that was kept in part no more comes than that, and what is
    /// missing is said to be where it is.
    #[test]
    fn the_rest_of_a_change_no_program_has_is_in_changes() {
        let part = step("e", &added(300)).with("add", 900.);
        let mut conv = held(part.clone());
        let mut opened = feed::Opened { steps: ["e".to_owned()].into(), ..Default::default() };
        let more = |conv: &Conversation, opened: &feed::Opened| feed::build(conv, &mut feed::Cache::default(), opened, 700., 0.).rows.into_iter().find_map(|row| if let feed::Body::Change { more, .. } = row.body { Some((more, row.act)) } else { None }).unwrap();
        assert_eq!(more(&conv, &opened), (Some("All lines".into()), Some(Act::Whole("e".into()))));
        // On its way, and then as short as it was.
        opened.whole.insert("e".into());
        assert_eq!(more(&conv, &opened).0.as_deref(), Some("All lines"));
        conv.whole(&J::obj().with("item", part));
        assert!(!cut(conv.get("e").unwrap()));
        assert_eq!(more(&conv, &opened), (Some("The rest is in Changes".into()), Some(Act::More("e".into()))));
    }

    #[test]
    fn places_of_a_file_stand_apart_and_each_of_several_files_has_its_name() {
        let laid = laid("--- a/a.rs\n+++ b/a.rs\n@@ -1,1 +1,1 @@\n-a\n+b\n@@ -90,1 +90,1 @@\n c\n--- a/old.rs\n+++ /dev/null\n@@ -1,1 +0,0 @@\n-gone\n", "a.rs, old.rs", 600., false);
        let beside = laid.change.as_ref().unwrap();
        let named: Vec<_> = laid.decos.iter().map(|deco| match deco {
            Deco::Named { path, .. } => format!("opens {path}"),
            Deco::Word { text, .. } => text.clone(),
            other => format!("{other:?}"),
        }).collect();
        // One that is gone opens nothing.
        assert_eq!((beside.gaps.len(), named), (2, vec!["opens a.rs".to_owned(), "old.rs".into()]));
        assert_eq!(laid.height, 2. * EDGE + 4. * high() + GAP + 2. * NAME);
        // Alone, its name is on the step's own line.
        assert!(super::laid(&added(2), "a.txt", 600., false).decos.is_empty());
    }

    /// Codex names the place of a change by the line over it, where it was
    /// refused one: "@@ ## Özet". Numbers of ours would look like the file's.
    #[test]
    fn a_change_whose_place_is_named_in_words_says_those_and_no_numbers() {
        let laid = laid("--- a/x\n+++ b/x\n@@ ## 🚀 Kurulum\n-eski\n+yeni\n@@ çiz() Özet\n satır", "x", 600., false);
        assert_eq!(words(&laid), "− eski\n+ yeni\n  satır");
        assert_eq!(laid.decos.iter().map(|deco| if let Deco::Word { text, .. } = deco { text.as_str() } else { "" }).collect::<Vec<_>>(), ["## 🚀 Kurulum", "çiz() Özet"]);
    }

    #[test]
    fn no_line_of_a_change_is_left_out_whatever_it_begins_with() {
        let laid = laid("--- a/q.sql\n+++ b/q.sql\n@@ -1,2 +1,2 @@\n--- DROP TABLE x;\n+++i;\n b\n--- a/a.yml\n+++ b/a.yml\n@@ -1 +0,0 @@\n----\n", "q.sql, a.yml", 600., false);
        assert_eq!(words(&laid), "1 − -- DROP TABLE x;\n1 + ++i;\n2   b\n1 − ---");
    }

    #[test]
    fn what_is_chosen_in_a_change_is_copied_as_the_file_has_it() {
        let diff = "@@ -1,2 +1,3 @@\n \tif ready {\n+\t\tgo(\"\u{202e}now\");\n+\u{200d}ünlü\t= 1\n";
        let laid = laid(diff, "a.go", 600., false);
        let rows = rows(&laid);
        // What turns the text around is shown by its name.
        assert_eq!(rows.iter().map(|(_, text)| text.as_str()).collect::<Vec<_>>(), ["    if ready {", "        go(\"‹U+202E›now\");", "‹U+200D›ünlü    = 1"]);
        let all = "\tif ready {\n\t\tgo(\"\u{202e}now\");\n\u{200d}ünlü\t= 1";
        assert_eq!(chosen(&laid, (0, 0), (2, usize::MAX), diff), all);
        let at = |row: usize, of: &str| rows[row].1[..rows[row].1.find(of).unwrap()].chars().count();
        assert_eq!(chosen(&laid, (0, at(0, "ready")), (1, at(1, "\"")), diff), "ready {\n\t\tgo(");
        assert_eq!(chosen(&laid, (1, at(1, "‹")), (1, at(1, ")")), diff), "\u{202e}now\"");
        assert_eq!(chosen(&laid, (2, at(2, "lü")), (2, at(2, "1")), diff), "lü\t= ");
        assert_eq!(chosen(&laid, (1, 3), (1, 3), diff), "");
        // A line the column broke is one.
        let long = format!("@@ -1 +1 @@\n+{}\n", "word ".repeat(60));
        let narrow = super::laid(&long, "a.txt", 240., false);
        assert!(narrow.lines.len() > 5);
        assert_eq!(chosen(&narrow, (0, 0), (usize::MAX, usize::MAX), &long), "word ".repeat(60));
        assert_eq!(signed(diff), " \tif ready {\n+\t\tgo(\"\u{202e}now\");\n+\u{200d}ünlü\t= 1");
    }

    /// A change is laid out once, however many words come after it, and its
    /// words are let go while it is out of sight.
    #[test]
    fn a_change_is_laid_out_once_and_let_go_far_from_the_view() {
        let mut conv = held(step("e", &added(300)));
        let (mut cache, open) = (Cache::default(), opened("e"));
        let slot = |built: &mut Built| built.rows.iter_mut().find(|row| matches!(row.body, Body::Change { .. })).and_then(|row| feed::laid_slot(&mut row.body).cloned()).unwrap();
        let first = slot(&mut feed::build(&conv, &mut cache, &open, 600., 0.));
        conv.apply(&J::parse(r#"{"n":2,"set":[{"id":"x","kind":"text","at":2,"text":"So.","open":true}]}"#).unwrap());
        assert!(std::rc::Rc::ptr_eq(&first, &slot(&mut feed::build(&conv, &mut cache, &open, 600., 0.))));
        let far = cache.far("e", 1).unwrap();
        assert!(far.stub && far.lines.is_empty() && far.height == first.height);
        let built = feed::build(&conv, &mut cache, &open, 600., 0.);
        let (row, _, more) = change(&built);
        assert_eq!((row.height, more), (first.height, None));
    }

    /// Lines stand right under one another at every size of the text, the
    /// ground of those that went and of those that came with no seam between,
    /// and the sign of each is drawn, not cut.
    #[test]
    fn the_lines_of_a_change_meet_and_show_their_signs_at_every_size_of_the_text() {
        for points in 11..=20 {
            let _size = Size::of(points).hold();
            let laid = laid("@@ -1,9 +1,9 @@\n-a\n-b\n-c\n-d\n+e\n+f\n+g\n+h\n+i\n", "a.rs", 400., false);
            for window in [1., 1.25, 2.] {
                let scale = window * Size::now().by();
                let all = Rect { x: 0, y: 0, width: 2000, height: 2000 };
                let mut marks = Vec::new();
                paint(&laid, &mut Paint { marks: &mut marks, scale }, &crate::app::theme::DARK, Rect { width: (400. * scale) as i32, height: (laid.height * scale) as i32, ..all }, all);
                let ends: Vec<(i32, i32)> = marks.iter().filter_map(|m| if let Mark::Rect { y, height, color: [_, _, _, 0x24], .. } = m { Some((*y, y + i32::from(*height))) } else { None }).collect();
                assert!(ends.len() == 2 && ends[0].1 == ends[1].0, "{points} at {window}: {ends:?}");
                let signs = marks.iter().filter(|m| matches!(m, Mark::Label { text, width, .. } if (text == "+" || text == "−") && f64::from(*width) >= STYLE.wide(text) * scale)).count();
                assert_eq!(signs, 9, "{points} at {window}");
            }
        }
    }

    /// Of a change of thousands of lines only what is in sight is drawn, and
    /// no ground is higher than any mark can be.
    #[test]
    fn of_a_change_of_thousands_of_lines_what_is_in_sight_is_drawn() {
        let laid = laid(&added(5000), "a.txt", 600., true);
        let clip = Rect { x: 0, y: 0, width: 1400, height: 1000 };
        let mut marks = Vec::new();
        paint(&laid, &mut Paint { marks: &mut marks, scale: 2. }, &crate::app::theme::LIGHT, Rect { x: 40, y: -90_000, width: 1200, height: (laid.height * 2.) as i32 }, clip);
        let grounds: Vec<(i32, i32)> = marks.iter().filter_map(|m| if let Mark::Rect { y, height, color: [_, _, _, 0x24], .. } = m { Some((*y, i32::from(*height))) } else { None }).collect();
        assert!(grounds.len() == 1 && grounds[0].0 <= 0 && grounds[0].0 + grounds[0].1 >= 1000, "{grounds:?}");
        let labels = marks.iter().filter(|m| matches!(m, Mark::Label { .. })).count();
        assert!((50..80).contains(&labels), "{labels}");
    }

    /// The rest of a change is asked for where the program told only its
    /// beginning, and comes under what stands there.
    #[cfg(target_os = "linux")]
    #[test]
    fn the_rest_of_a_change_is_asked_for_once_and_stands_in_place() {
        use super::super::asking::tests::heard::{chat, hears};
        use super::super::view::Hit;
        let whole = added(1500);
        let part: String = whole.lines().take(700).map(|line| format!("{line}\n")).collect();
        let tells = |diff: &str| J::obj().with("set", J::Arr(vec![step("e", &whole).with("diff", diff)])).text();
        let mut talk = chat();
        hears(&mut talk, &[tells(&part)]);
        talk.press(&Hit::Act(Act::Step("e".into())));
        let more = |talk: &mut super::super::view::Talk| talk.rows(700.).rows.iter().find_map(|row| if let Body::Change { laid, more } = &row.body { Some((laid.change.as_ref().unwrap().of, laid.lines.len(), more.clone())) } else { None }).unwrap();
        assert_eq!(more(&mut talk), (697, 400, Some("All lines".into())));
        talk.press(&Hit::Act(Act::Whole("e".into())));
        let asks: Vec<_> = talk.asked.iter().filter(|(_, request)| request.str("do") == Some("item")).cloned().collect();
        assert_eq!(asks.len(), 1);
        assert_eq!(more(&mut talk), (697, 697, Some("All lines".into())));
        hears(&mut talk, &[J::obj().with("re", asks[0].0.as_str()).with("ok", true).with("item", step("e", &whole)).text()]);
        assert_eq!(more(&mut talk), (1500, 1500, None));
        // Told again as it is told by itself, all of it comes with a press.
        hears(&mut talk, &[tells(&part)]);
        assert_eq!(more(&mut talk).2.as_deref(), Some("All lines"));
        talk.press(&Hit::Act(Act::Whole("e".into())));
        assert_eq!(talk.asked.iter().filter(|(_, request)| request.str("do") == Some("item")).count(), 1);
    }
}
