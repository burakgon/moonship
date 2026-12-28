//! The words of an answer come at an even pace, however they are heard, and
//! come in softly. What came at once is spread over a moment, word by word,
//! and none waits longer than that; what came with nothing more to follow is
//! there at once, in its place, and comes in from its beginning to its end.
//! All of it is there as it is heard where nobody looks, and where the system
//! asks for less motion.

use super::code;
use super::model::{Conversation, Item};
use super::text::{self, Deco, Laid, wide};
use super::view::Talk;
use crate::app::{
    card::{Paint, tint},
    glyphs::Style,
    sidebar::Rect,
    theme::Theme,
};
use std::cell::Cell;
use std::collections::HashMap;
use std::sync::LazyLock;
use std::time::{Duration, Instant};

/// What came at once is shown within this long, in milliseconds.
const SPREAD: f64 = 280.;
/// How long a word takes to come in, and over how long those begin that are
/// shown together.
const SOFT: f64 = 240.;
const WAVE: f64 = 90.;
/// How often more is shown.
const STEP: Duration = Duration::from_millis(33);

/// The time all this goes by, in milliseconds: no clock that can be set.
fn now() -> f64 {
    static BEGUN: LazyLock<Instant> = LazyLock::new(Instant::now);
    #[cfg(test)]
    if let Some(at) = tests::AT.get() {
        return at;
    }
    BEGUN.elapsed().as_secs_f64() * 1000.
}

/// What was heard at once of an answer: from which byte to which, and when.
#[derive(Debug, Clone, Copy)]
struct Heard {
    from: usize,
    to: usize,
    at: f64,
}

/// What comes in: the bytes, and when the first and the last of them begin to.
#[derive(Debug, Clone, Copy)]
struct Comes {
    from: usize,
    to: usize,
    first: f64,
    last: f64,
}

/// How far an answer is shown.
#[derive(Debug, Default)]
struct Words {
    shown: usize,
    /// What was heard of it within the last moment, the oldest first.
    heard: Vec<Heard>,
    comes: Vec<Comes>,
}

impl Words {
    /// How much of it was heard.
    fn heard(&self) -> usize {
        self.heard.last().map_or(self.shown, |last| last.to)
    }

    /// Shows what is due of `text` at `now`; whether that is more. Of each
    /// part as much is due as there went by of its moment.
    fn show(&mut self, text: &str, open: bool, now: f64) -> bool {
        let mut place = self.heard.first().map_or(self.shown, |first| first.from) as f64;
        let mut whole = self.shown;
        for heard in &self.heard {
            let part = ((now - heard.at) / SPREAD).clamp(0., 1.);
            place += (heard.to - heard.from) as f64 * part;
            if part >= 1. {
                whole = heard.to;
            }
        }
        let begins = text.len() - text.trim_start().len();
        let shown = if open { whole.max(word_end(text, (place as usize).max(begins), whole < text.len())) } else { text.len() };
        self.heard.retain(|heard| open && now - heard.at < SPREAD);
        if shown <= self.shown {
            return false;
        }
        self.comes.push(Comes { from: self.shown, to: shown, first: now, last: now + if open { STEP.as_secs_f64() * 1000. } else { WAVE } });
        self.shown = shown;
        true
    }

    /// How much of the ground still lies over what was written at `at`.
    fn veil(&self, at: usize, now: f64) -> f64 {
        let Some(comes) = self.comes.iter().find(|comes| (comes.from..comes.to).contains(&at)) else { return 0. };
        let along = (at - comes.from) as f64 / (comes.to - comes.from) as f64;
        let part = ((now - comes.first - along * (comes.last - comes.first)) / SOFT).clamp(0., 1.);
        (1. - part) * (1. - part)
    }
}

/// Where the word at byte `at` of `text` ends, that is all shown or not at
/// all: one that is not written to its end yet is held back where `holds`,
/// but never the first of a text. In scripts that put no space between words
/// each letter is one.
fn word_end(text: &str, at: usize, holds: bool) -> usize {
    let mut at = at.min(text.len());
    while !text.is_char_boundary(at) {
        at += 1;
    }
    let ends = |c: char| c.is_whitespace() || alone(c);
    if let Some((end, _)) = text[at..].char_indices().find(|(_, c)| ends(*c)) {
        return at + end;
    }
    if !holds {
        return text.len();
    }
    match text[..at].char_indices().rfind(|(_, c)| ends(*c)) {
        Some((before, c)) => before + c.len_utf8(),
        None => text.len(),
    }
}

/// Whether a letter is of a script that puts no space between words: Han,
/// Hiragana, Katakana and Bopomofo, with their signs and their wide forms. A
/// mark that belongs to the letter before it is none.
fn alone(c: char) -> bool {
    matches!(c,
        '\u{2e80}'..='\u{2fdf}' // the parts of Han letters
        | '\u{3001}'..='\u{3029}' // 、 。 「 」 and the like
        | '\u{3031}'..='\u{3098}' | '\u{309b}'..='\u{30ff}' // kana
        | '\u{3105}'..='\u{312f}' | '\u{31a0}'..='\u{31bf}' // Bopomofo
        | '\u{31f0}'..='\u{31ff}' // small kana
        | '\u{3400}'..='\u{4dbf}' | '\u{4e00}'..='\u{9fff}' | '\u{f900}'..='\u{faff}' | '\u{20000}'..='\u{3ffff}' // Han
        | '\u{ff01}'..='\u{ff9f}') // wide and narrow forms
}

/// The answers of a chat whose words are on their way.
#[derive(Debug, Default)]
pub struct Pace {
    of: HashMap<String, Words>,
    /// The place of the last item there was as this was asked before, once the
    /// conversation is there: what comes after it comes while one looks on.
    last: Option<f64>,
    /// When it is woken to show more.
    due: Option<f64>,
    /// Whether one of them was in sight as the chat was drawn last.
    pub seen: Cell<bool>,
}

/// Among so many of the last items one that is being written is looked for.
const NEAR: usize = 40;

/// What came of a step.
#[derive(Debug, Default, PartialEq)]
struct Stepped {
    /// The answers of which more is shown.
    more: Vec<String>,
    /// Whether anything is to be drawn anew, and whether it has to be woken
    /// for the next step.
    draws: bool,
    wakes: bool,
}

impl Pace {
    /// Goes on with what was heard, at `now`: `even` while one looks on, and
    /// `shows` tells the items whose words can be seen.
    fn step(&mut self, conv: &Conversation, even: bool, now: f64, shows: impl Fn(&Item) -> bool) -> Stepped {
        let last = conv.ready.then(|| conv.items.last().map_or(f64::MIN, |item| item.at));
        let before = std::mem::replace(&mut self.last, last);
        if !even || !conv.ready {
            let more: Vec<String> = self.of.drain().filter(|(_, words)| !words.heard.is_empty()).map(|(id, _)| id).collect();
            return Stepped { draws: !more.is_empty(), more, wakes: false };
        }
        let new = |item: &Item| before.is_some_and(|before| item.at > before);
        let said = |item: &&Item| matches!(item.kind.as_str(), "text" | "thought") && shows(item);
        // Those that came since, also where their first word is not heard
        // yet, and one that was being written before this looked on, as far as
        // it is.
        for (_, item) in conv.items.iter().rev().enumerate().take_while(|(n, item)| *n < NEAR || new(item)) {
            if (item.open() || new(item)) && said(&item) && !self.of.contains_key(&item.id) {
                self.of.insert(item.id.clone(), Words { shown: if new(item) { 0 } else { item.str("text").len() }, ..Words::default() });
            }
        }
        let steps = self.due.is_none_or(|due| now >= due - 1.);
        let mut goes_on = false;
        let mut more = vec![];
        self.of.retain(|id, words| {
            let Some(item) = conv.get(id).filter(&said) else { return false };
            let (text, open) = (item.str("text"), item.open());
            // Another text than it was is there as it is.
            if text.len() < words.heard() {
                *words = Words { shown: text.len(), ..Words::default() };
            }
            let rests = words.heard.is_empty();
            if text.len() > words.heard() {
                words.heard.push(Heard { from: words.heard(), to: text.len(), at: now });
            }
            // One at rest begins at once, and one that is written to its end
            // is there to its end.
            if (steps || rests || !open) && !words.heard.is_empty() && words.show(text, open, now) {
                more.push(id.clone());
            }
            words.comes.retain(|comes| now < comes.last + SOFT);
            goes_on |= !words.heard.is_empty() || !words.comes.is_empty();
            open || !words.comes.is_empty()
        });
        if steps {
            self.due = None;
        }
        let wakes = goes_on && self.due.is_none();
        if wakes {
            self.due = Some(now + STEP.as_secs_f64() * 1000.);
        }
        Stepped { draws: steps && goes_on || !more.is_empty(), more, wakes }
    }

    /// The words of an answer that are shown now.
    pub fn shown<'t>(&self, id: &str, text: &'t str) -> &'t str {
        self.of.get(id).and_then(|words| text.get(..words.shown)).unwrap_or(text)
    }

    /// Lays the ground over the words of an answer that still come in, `x`
    /// and `y` being where its text was drawn.
    pub fn veil(&self, id: &str, laid: &Laid, p: &mut Paint<'_, '_>, t: &Theme, (x, y): (i32, i32), clip: Rect) {
        let Some(words) = self.of.get(id) else { return };
        self.seen.set(true);
        let now = now();
        let Some(first) = words.comes.iter().map(|comes| comes.from).min() else { return };
        let scale = p.scale;
        let px = |v: f64| (v * scale).round() as i32;
        // Not over the head of a block of code that lies over its lines.
        let from = code::over(laid, f64::from(clip.y - y) / scale).map_or(clip.y, |(_, at)| y + px(at + code::HEAD));
        for line in laid.lines.iter().rev() {
            match line.runs.last() {
                Some(run) if run.src + run.text.len() <= first => break,
                None => continue,
                _ => {}
            }
            let (top, height) = (y + px(line.y), px(line.height));
            if top > clip.y + clip.height {
                continue;
            }
            if top + height <= from {
                break;
            }
            let (top, height) = (top.max(from), top + height - top.max(from));
            // A stretch of the line under as much of the ground, from its
            // left end to its right.
            let mut lies: Option<(f64, f64, u8, [u8; 3])> = None;
            let mut lay = |lies: &mut Option<(f64, f64, u8, [u8; 3])>| {
                if let Some((from, to, alpha, ground)) = lies.take().filter(|(_, _, alpha, _)| *alpha > 0) {
                    let from = x + px(from);
                    p.fill(Rect { x: from, y: top, width: x + px(to) - from, height }, 0., tint(ground, alpha));
                }
            };
            for (n, run) in line.runs.iter().enumerate() {
                // Code on lines of its own lies on a box.
                let ground = if run.style == Style::Diff && !run.code && run.drawn.is_none() { code::ground(t, laid.ground(t)) } else { laid.ground(t) };
                let mut at = line.x + run.x;
                let mut from = 0;
                while from < run.text.len() {
                    let piece = if run.drawn.is_some() { &run.text[..] } else { word(&run.text[from..]) };
                    let wide = if piece.len() == run.text.len() { run.width } else { wide(run.style, piece) };
                    let alpha = (words.veil(run.src + from, now) * 255.).round() as u8;
                    // The mark of a list comes in with the first word after it.
                    let left = if n == 0 && from == 0 { mark_of(laid, line).unwrap_or(at) } else if run.code && from == 0 { at - text::CODE_PAD } else { at };
                    let right = at + wide + if run.code && from + piece.len() == run.text.len() { text::CODE_PAD } else { 0. };
                    match &mut lies {
                        Some((_, to, same, on)) if *same == alpha && *on == ground => *to = right,
                        _ => {
                            lay(&mut lies);
                            lies = Some((left, right, alpha, ground));
                        }
                    }
                    at += wide;
                    from += piece.len();
                }
            }
            lay(&mut lies);
        }
    }
}

impl Talk {
    /// Shows more of what is being written where it is due, and has itself
    /// woken for the rest; whether anything is to be drawn anew.
    pub(super) fn writes_on(&mut self) -> bool {
        // Further up one reads, and nothing of it is in sight.
        let even = self.even && (self.follow || self.cache.pace.seen.get());
        let opened = &self.opened;
        let shows = |item: &Item| match &item.inside {
            _ if item.kind == "thought" => opened.thoughts.contains(&item.id),
            Some(step) => opened.steps.contains(step),
            None => true,
        };
        let stepped = self.cache.pace.step(&self.conv, even, now(), shows);
        for id in &stepped.more {
            self.conv.touch(id);
        }
        if stepped.wakes {
            self.waker.wake_after(STEP);
        }
        stepped.draws
    }
}

/// The first word of `text` and the space after it.
fn word(text: &str) -> &str {
    let mut chars = text.char_indices().peekable();
    while let Some((_, c)) = chars.next() {
        if let Some(&(next, after)) = chars.peek()
            && c.is_whitespace()
            && !after.is_whitespace()
        {
            return &text[..next];
        }
    }
    text
}

/// Where what stands before a line begins: a list's mark, its box to tick.
fn mark_of(laid: &Laid, line: &text::Line) -> Option<f64> {
    let marks = laid.decos.iter().rev().take_while(|deco| match deco {
        Deco::Word { y, .. } | Deco::Check { y, .. } => *y >= line.y - 4.,
        _ => true,
    });
    marks
        .filter_map(|deco| match deco {
            Deco::Word { x, y, .. } if (*y - line.y).abs() < 0.5 && *x < line.x => Some(*x),
            Deco::Check { x, y, .. } if (*y - 3. - line.y).abs() < 0.5 && *x < line.x => Some(*x),
            _ => None,
        })
        .reduce(f64::min)
}

#[cfg(test)]
mod tests {
    use super::super::drawing;
    use super::super::text::Ink;
    use super::*;
    use crate::app::{renderer::Mark, theme};
    use crate::chat::js::J;

    thread_local! {
        /// The time it is, where a test says so.
        pub(super) static AT: Cell<Option<f64>> = const { Cell::new(None) };
    }

    /// A chat that is read, with a turn that runs.
    fn chat() -> Conversation {
        let mut conv = Conversation::default();
        for line in [r#"{"hello":1,"epoch":"e","agent":"claude"}"#, r#"{"n":1,"set":[{"id":"u","kind":"user","at":1,"text":"Go on"},{"id":"t","kind":"turn","at":2}]}"#, r#"{"ready":true}"#] {
            conv.apply(&J::parse(line).unwrap());
        }
        conv
    }

    fn set(conv: &mut Conversation, id: &str, at: u32, text: &str, open: bool) {
        let item = J::obj().with("id", id).with("kind", "text").with("turn", "t").with("at", f64::from(at)).with("text", text);
        let item = if open { item.with("open", true) } else { item };
        conv.apply(&J::obj().with("set", J::Arr(vec![item])));
    }

    /// Steps from `from` to `to` as it asks to be woken, and tells what is
    /// shown of `id` after each.
    fn steps(pace: &mut Pace, conv: &Conversation, id: &str, (from, to): (f64, f64)) -> Vec<(f64, String)> {
        let mut at = from;
        let mut out = vec![];
        while at <= to {
            pace.step(conv, true, at, |_| true);
            out.push((at, pace.shown(id, conv.get(id).unwrap().str("text")).to_owned()));
            at = pace.due.unwrap_or(to + 1.);
        }
        out
    }

    #[test]
    fn what_comes_at_once_is_shown_word_by_word_and_none_of_it_waits_longer_than_a_moment() {
        let (mut conv, mut pace) = (chat(), Pace::default());
        pace.step(&conv, true, 0., |_| true);
        let words = "Each pane keeps a flag of its own, set as a cell changes and cleared once the frame is there, so that a window in which nothing happens draws nothing. ";
        set(&mut conv, "x", 3, words, true);
        let shown = steps(&mut pace, &conv, "x", (100., 1000.));
        assert_eq!(shown[0].1, "Each");
        assert!(shown.iter().all(|(_, text)| words[text.len()..].is_empty() || words[text.len()..].starts_with(' ')), "whole words: {shown:?}");
        let most = shown.windows(2).map(|two| two[1].1.len() - two[0].1.len()).max().unwrap();
        assert!((10..=30).contains(&most), "{most} letters in one step");
        let whole = shown.iter().find(|(_, text)| text == words).unwrap().0;
        assert!((250. ..=100. + SPREAD + 34.).contains(&whole), "{whole}");
        // Once all of it came in, nothing wakes the window any more.
        assert!(pace.due.is_none() && shown.last().unwrap().0 < 100. + SPREAD + SOFT + 100.);
    }

    #[test]
    fn one_that_is_told_before_its_first_word_comes_word_by_word_too() {
        let (mut conv, mut pace) = (chat(), Pace::default());
        pace.step(&conv, true, 0., |_| true);
        set(&mut conv, "x", 3, "", true);
        assert!(!pace.step(&conv, true, 10., |_| true).wakes);
        set(&mut conv, "x", 3, "All of it is heard at once", true);
        let shown = steps(&mut pace, &conv, "x", (20., 1000.));
        assert_eq!((shown[0].1.as_str(), shown.last().unwrap().1.as_str()), ("All", "All of it is heard at once"));
    }

    #[test]
    fn more_words_bring_those_before_them_on_and_never_hold_them_back() {
        let (mut conv, mut pace) = (chat(), Pace::default());
        pace.step(&conv, true, 0., |_| true);
        let mut text = String::new();
        let mut heard: Vec<(f64, usize)> = vec![];
        let mut before = 0;
        for k in 0..60 {
            let now = f64::from(k) * 33.;
            if k < 45 && k % 4 == 0 {
                text.push_str(["one more word of it ", "çalışma alanı artık boş ", "and then "][k as usize % 3]);
                set(&mut conv, "x", 3, &text, true);
                heard.push((now, text.len()));
            }
            pace.step(&conv, true, now, |_| true);
            let shown = pace.shown("x", &text).len();
            assert!(shown >= before);
            before = shown;
            let due = heard.iter().rev().find(|(at, _)| now - at >= SPREAD).map_or(0, |(_, to)| *to);
            assert!(shown >= due, "{shown} of {due} at {now}");
        }
        assert_eq!(before, text.len());
    }

    #[test]
    fn a_word_that_is_not_written_to_its_end_is_held_back_as_long_as_the_others_are() {
        let (mut conv, mut pace) = (chat(), Pace::default());
        pace.step(&conv, true, 0., |_| true);
        set(&mut conv, "x", 3, "Fir", true);
        assert_eq!(steps(&mut pace, &conv, "x", (10., 20.))[0].1, "Fir", "never nothing");
        set(&mut conv, "x", 3, "First of al", true);
        let shown = steps(&mut pace, &conv, "x", (50., 1000.));
        assert!(shown.iter().filter(|(at, _)| *at < 50. + SPREAD - 34.).all(|(_, text)| !text.ends_with("al")), "{shown:?}");
        assert_eq!(shown.last().unwrap().1, "First of al");
        // Scripts with no space between words come letter by letter.
        assert_eq!((word_end("现在的窗口", 3, true), word_end("现在的窗口", 4, true)), (3, 6));
        assert_eq!((word_end("one two", 5, true), word_end("one two", 5, false), word_end("one", 1, true)), (4, 7, 3));
    }

    #[test]
    fn what_is_written_to_its_end_is_there_at_once_and_comes_in_from_its_beginning() {
        let (mut conv, mut pace) = (chat(), Pace::default());
        pace.step(&conv, true, 0., |_| true);
        let words = "Nothing is drawn any more in a pane where nothing changes.";
        set(&mut conv, "x", 3, words, false);
        let stepped = pace.step(&conv, true, 50., |_| true);
        assert!(stepped.draws && stepped.wakes && pace.shown("x", words) == words);
        let veils = |pace: &Pace, now: f64| [0, words.len() / 2, words.len() - 1].map(|at| pace.of.get("x").map_or(0., |words| words.veil(at, now)));
        let [first, middle, last] = veils(&pace, 110.);
        assert!(first < middle && middle < last && last == 1., "{first} {middle} {last}");
        for at in (80..500).step_by(33) {
            pace.step(&conv, true, f64::from(at), |_| true);
        }
        assert_eq!((veils(&pace, 500.), pace.of.len(), pace.due), ([0.; 3], 0, None));
    }

    #[test]
    fn nothing_waits_where_nobody_looks_and_what_was_there_stays_as_it_is() {
        let (mut conv, mut pace) = (chat(), Pace::default());
        set(&mut conv, "x", 3, "It was being written before", true);
        set(&mut conv, "y", 4, "", true);
        pace.step(&conv, true, 0., |_| true);
        assert!(pace.shown("x", "It was being written before") == "It was being written before" && pace.due.is_none());
        let more = "It was being written before this window looked on, and goes on";
        set(&mut conv, "x", 3, more, true);
        pace.step(&conv, true, 10., |_| true);
        let shown = pace.shown("x", more).len();
        assert!((27..more.len()).contains(&shown));
        // Another window comes in front.
        let stepped = pace.step(&conv, false, 20., |_| true);
        assert_eq!(stepped, Stepped { more: vec!["x".into()], draws: true, wakes: false });
        assert_eq!(pace.shown("x", more), more);
        // Nor in what is folded away.
        set(&mut conv, "x", 3, &format!("{more} there"), true);
        assert_eq!(pace.step(&conv, true, 30., |_| false), Stepped::default());
    }

    #[test]
    fn however_often_it_is_heard_the_window_is_woken_for_one_step_at_a_time() {
        let (mut conv, mut pace) = (chat(), Pace::default());
        pace.step(&conv, true, 0., |_| true);
        let mut text = String::new();
        let (mut wakes, mut draws) = (0, 0);
        for ms in 0..1000 {
            if ms % 5 == 0 {
                text.push_str("one word ");
                set(&mut conv, "x", 3, &text, true);
            }
            let stepped = pace.step(&conv, true, f64::from(ms), |_| true);
            wakes += usize::from(stepped.wakes);
            draws += usize::from(stepped.draws);
        }
        assert!(wakes <= 32 && draws <= 33, "woken {wakes} times, drawn {draws} times in a second");
    }

    #[test]
    fn the_ground_lies_over_the_words_that_come_in_and_over_nothing_else() {
        let t = &theme::DARK;
        let text = "It was there before.\n\n- one `two` three\n\n```rust\nlet four = 4;\n```\n";
        let laid = drawing::markdown(text, true, 600., Ink::Label, &Default::default());
        let from = text.find("- one").unwrap();
        let mut pace = Pace::default();
        pace.of.insert("x".into(), Words { shown: text.len(), heard: vec![], comes: vec![Comes { from, to: text.len(), first: 0., last: 100. }] });
        // What is drawn at `at`: where it begins and ends, and its colour.
        let drawn = |at: f64, clip: Rect| {
            AT.set(Some(at));
            let mut marks = vec![];
            pace.veil("x", &laid, &mut Paint { marks: &mut marks, scale: 1. }, t, (10, 20), clip);
            let rects = marks.iter().map(|mark| match mark {
                Mark::Rect { x, y, width, color, .. } => (*y, *x, *x + i32::from(*width), *color),
                mark => panic!("{mark:?}"),
            });
            rects.collect::<Vec<_>>()
        };
        let all = Rect { x: 0, y: 0, width: 700, height: 900 };
        let lies = drawn(110., all);
        let line = |has: &str| laid.lines.iter().find(|line| line.runs.iter().any(|run| run.text.contains(has))).unwrap();
        let tops = |y: f64| 20 + y.round() as i32;
        let listed: Vec<_> = lies.iter().filter(|(y, ..)| *y == tops(line("one").y)).collect();
        let coded: Vec<_> = lies.iter().filter(|(y, ..)| *y == tops(line("four").y)).collect();
        assert_eq!(listed.len() + coded.len(), lies.len(), "nothing lies over what was there: {lies:?}");
        // From the list's mark on to the last word, each after the one before
        // it and under more of the ground; the code's on the colour of its box.
        assert!(listed[0].1 < 10 + line("one").x as i32, "{listed:?}");
        for line in [&listed, &coded] {
            assert!(line.len() > 2 && line.windows(2).all(|two| two[0].2 == two[1].1 && two[0].3[3] < two[1].3[3]), "{line:?}");
        }
        assert!(listed.iter().all(|(.., color)| color[..3] == t.background) && coded.iter().all(|(.., color)| color[..3] == code::ground(t, t.background)));
        assert_eq!((drawn(110., Rect { height: 15, ..all }), drawn(100. + SOFT, all)), (vec![], vec![]));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_chat_shows_what_it_hears_word_by_word_and_whole_once_it_is_written_or_begins_anew() {
        use super::super::asking::tests::heard::{chat, hears};
        let mut talk = chat();
        talk.even = true;
        let at = |talk: &mut Talk, ms: f64| {
            AT.set(Some(ms));
            talk.writes_on()
        };
        let said = |talk: &mut Talk, id: &str| talk.rows(700.).rows.iter().find(|row| row.id == id).map(super::super::feed::words).unwrap_or_default();
        at(&mut talk, 0.);
        hears(&mut talk, &[r#"{"set":[{"id":"u","kind":"user","at":1,"text":"Go on"},{"id":"t","kind":"turn","at":2},{"id":"x","kind":"text","turn":"t","at":3,"open":true,"text":""}]}"#.into()]);
        at(&mut talk, 10.);
        let words = "Nothing is drawn any more in a pane where nothing changes.";
        hears(&mut talk, &[format!(r#"{{"grow":{{"id":"x","from":0,"text":"{words}"}}}}"#)]);
        assert!(at(&mut talk, 20.));
        assert_eq!(said(&mut talk, "x"), "Nothing");
        assert!(at(&mut talk, 160.));
        let half = said(&mut talk, "x");
        assert!(words.starts_with(&half) && (15..45).contains(&half.len()), "{half}");
        // What is copied and read is all that was heard.
        assert_eq!(talk.conv.get("x").unwrap().str("text"), words);
        hears(&mut talk, &[format!(r#"{{"set":[{{"id":"x","kind":"text","turn":"t","at":3,"text":"{words}"}}]}}"#)]);
        assert!(at(&mut talk, 161.));
        assert_eq!(said(&mut talk, "x"), words);
        // Another conversation is there as it is.
        hears(&mut talk, &[r#"{"hello":1,"epoch":"e2","chat":"d"}"#.into(), format!(r#"{{"n":1,"set":[{{"id":"y","kind":"text","at":9,"open":true,"text":"{words}"}}]}}"#), r#"{"n":1,"ready":true}"#.into()]);
        assert!(!at(&mut talk, 200.));
        assert_eq!((said(&mut talk, "y").as_str(), talk.cache.pace.of["y"].comes.len()), (words, 0));
    }
}
