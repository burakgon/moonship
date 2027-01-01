//! A block of code in a text: its head, with what one does with it, stays in
//! sight while the block goes by under it; its lines wrap where the block
//! ends, or stay whole and move sideways; Markdown given as code can show as
//! it reads, and a whole page of HTML as it looks; and a command goes to the
//! prompt of a new Terminal, where its person reads it and presses Return.

use super::in_place;
use super::markdown;
use super::parts::{Does, Press};
use super::text::{self, Deco, Ink, Laid, Line, Pan, Run, cut, wide};
use crate::app::{
    card::{Paint, tint},
    files::syntax::{self, Tone},
    glyphs::Style,
    renderer::Align,
    sidebar::Rect,
    theme::{Rgb, Theme},
};
use std::cell::Cell;
use std::ops::Range;

/// How high the head of a block is, and the room under its last line, in
/// points; that at each side of its lines; and how high a line of code is.
pub const HEAD: f64 = 30.;
const FOOT: f64 = 12.;
pub const SIDE: f64 = 14.;
const LINE: f64 = 19.;

fn row() -> f64 {
    text::high_code(LINE)
}

/// How wide a block is at least where it is as wide as its lines, for what
/// stands in its head; and the room in that beside the name of a file.
pub const NARROWEST: f64 = 240.;
pub const OFFERS: f64 = 230.;

/// How wide a press of the head is, its icon alone, and the room between
/// two.
const PRESS: f64 = 16.;
const APART: f64 = 14.;

/// How far beyond the words of a line that moves sideways its room goes, at
/// each side.
const BEYOND: f64 = 10.;

/// The most letters of a line that stays whole are drawn at once.
const PIECE: usize = 160;

/// The head of a block that is laid out: where the block is, and what of the
/// decos is its head's.
#[derive(Debug, Clone)]
pub struct Head {
    pub x: f64,
    pub width: f64,
    top: f64,
    bottom: f64,
    pub decos: Range<usize>,
}

impl Head {
    /// The same with room taken between the lines of its text: `down` is how far
    /// down goes what begins at a height, `more` how much higher what begins
    /// there gets.
    pub fn moved(&mut self, down: &dyn Fn(f64) -> f64, more: &dyn Fn(f64, f64) -> f64) {
        let high = self.bottom - self.top;
        (self.top, self.bottom) = (self.top + down(self.top), self.bottom + down(self.top) + more(self.top, high));
    }
}

/// The head that lies over the lines of its block, where the text is in sight
/// from `seen` on, and where in the text it is then: at the edge, and higher
/// where its block ends.
pub fn over(laid: &Laid, seen: f64) -> Option<(&Head, f64)> {
    let head = laid.heads.get(laid.heads.partition_point(|head| head.bottom <= seen))?;
    let at = seen.min(head.bottom - FOOT - HEAD);
    (at > head.top).then_some((head, at))
}

/// A height in a text whose head lies over its lines: that of the same place
/// in the head where it was laid out.
pub fn under(laid: &Laid, y: f64, seen: f64) -> f64 {
    match over(laid, seen) {
        Some((head, at)) if (at..at + HEAD).contains(&y) => y - at + head.top,
        _ => y,
    }
}

/// The colour of the box that a block of code lies on, on `under`.
pub fn ground(t: &Theme, under: Rgb) -> Rgb {
    super::view::blend(under, t.chrome.label, 0x0d)
}

/// Draws the head that lies over the lines of its block, on a ground of its
/// own, with a line under it. The text is at (`x`, `y`); of its code,
/// `copying` is as `text::paint` has it.
pub fn paint_over(laid: &Laid, p: &mut Paint<'_, '_>, t: &Theme, (x, y): (i32, i32), clip: Rect, copying: (Option<&str>, Option<&str>)) {
    let scale = p.scale;
    let px = |v: f64| (v * scale).round() as i32;
    let Some((head, at)) = over(laid, f64::from(clip.y - y) / scale) else { return };
    let r = Rect { x: x + px(head.x), y: y + px(at), width: px(head.width), height: px(HEAD) };
    p.fill(r, 0., tint(ground(t, laid.ground(t)), 0xff));
    p.fill(Rect { y: r.y + r.height - 1, height: 1, ..r }, 0., t.chrome.edge);
    let decos = laid.decos[head.decos.clone()].iter().filter(|deco| !matches!(deco, Deco::Fill { .. })).cloned().collect();
    let words = Laid { decos, ..Laid::default() };
    text::paint(&words, p, t, x, y + px(at) - px(head.top), clip, copying, &[]);
}

thread_local! {
    /// Whether lines of code stay whole where nothing was chosen for them: as
    /// was chosen last, in whichever chat and also before the window opened.
    static WHOLE: Cell<bool> = const { Cell::new(false) };
    /// Whether that is kept for the next time: not where the window is driven
    /// by the control channel, which leaves what its person chose alone.
    static KEPT: Cell<bool> = const { Cell::new(false) };
}
const KEY: &str = "ChatCodeStaysWhole";

pub fn stays_whole() -> bool {
    WHOLE.get()
}

pub fn keep_whole(whole: bool) {
    WHOLE.set(whole);
    if KEPT.get() {
        desktop::window::remember(KEY, whole);
    }
}

/// Reads what was chosen last, as the first window opens.
pub fn recall(control: bool) {
    if !control && !KEPT.replace(true) {
        WHOLE.set(desktop::window::remembered(KEY));
    }
}

/// A fence as it was read: the word after it, the file it names, its lines,
/// where each begins in the text, and whether it was closed.
pub struct Fence<'a> {
    pub lang: &'a str,
    pub name: &'a str,
    pub text: &'a str,
    pub starts: &'a [usize],
    pub closed: bool,
}

type Says<'a> = &'a dyn Fn(&mut f64, &mut Laid);

/// What else a block has than its own: room in its head before its Copy, and
/// what is said between its head and its lines.
#[derive(Default, Clone, Copy)]
pub struct Beside<'a> {
    pub width: f64,
    pub says: Option<Says<'a>>,
}

/// Lays a block out: its language and Copy over its lines. Where the text is
/// one whose parts are pressed, there is more in the head.
pub fn block(fence: &Fence<'_>, beside: Beside<'_>, (room, x, ink): (f64, f64, Ink), y: &mut f64, laid: &mut Laid) {
    let Fence { lang, name, text, starts, closed } = *fence;
    let top = *y;
    let inner = room - 2. * SIDE;
    let at = starts.first().copied().unwrap_or(0);
    // A file named by the fence: its name opens it, and its kind is that
    // of its name where the fence says no other.
    let lang = if name.is_empty() || (!lang.is_empty() && !lang.contains([':', '/', '.', '='])) { lang } else { name.rsplit_once('.').map_or("", |(_, ext)| ext) };
    let parts = laid.drawings.parts().cloned();
    let first = laid.decos.len();
    let mut presses = vec![];
    let command = parts.as_ref().filter(|_| closed).and_then(|_| command(lang, text));
    presses.extend(command.map(|command| Press::new(Does::Run, at, &command)));
    let page = closed && is_page(lang, text) && in_place::here();
    let reads = page || is_markdown(lang) && !text.trim().is_empty();
    let read = reads && parts.as_ref().is_some_and(|parts| parts.reads.contains(&at));
    if reads && parts.is_some() {
        presses.push(Press::new(if read { Does::Source } else { Does::Preview }, at, ""));
    }
    let lines = if read { vec![] } else { lexed(lang, text, starts) };
    let longest = lines.iter().map(|line| line.width).fold(0., f64::max);
    // One line wider than the block, and one may keep them all whole.
    let mut whole = false;
    if let Some(parts) = parts.as_ref().filter(|_| longest > inner && laid.pans.len() < usize::from(u8::MAX)) {
        whole = parts.wraps.get(&at).map_or(parts.whole, |wraps| !wraps);
        presses.push(Press::new(if whole { Does::Wrap } else { Does::Whole }, at, ""));
    }
    // From its Copy to the left.
    let copy = x + room - 70.;
    let mut right = copy - beside.width;
    for press in presses.into_iter().rev() {
        right -= APART + PRESS;
        laid.decos.push(Deco::Part { x: right, y: top, width: PRESS, height: HEAD, press });
    }
    let left = x + SIDE;
    let free = (right - 4. - left).max(0.);
    let language = text::language_name(lang);
    if name.is_empty() {
        laid.decos.push(Deco::Word { x: left, y: top, width: free, height: HEAD, text: language, style: Style::Note, ink: Ink::Secondary, align: Align::Start });
    } else {
        let wide = (wide(Style::Note, name) + 2.).min((free - 30.).max(0.));
        laid.decos.push(Deco::Named { x: left, y: top, width: wide, height: HEAD, path: name.to_owned() });
        if !lang.is_empty() {
            laid.decos.push(Deco::Word { x: left + wide + 8., y: top, width: (free - wide - 8.).max(0.), height: HEAD, text: language, style: Style::Note, ink: Ink::Tertiary, align: Align::Start });
        }
    }
    laid.decos.push(Deco::Copy { x: copy, y: top, width: 62., height: HEAD, text: text.to_owned() });
    let head = Head { x, width: room, top, bottom: 0., decos: first..laid.decos.len() };
    let within = laid.heads.len();
    *y += HEAD;
    if let Some(says) = beside.says {
        says(y, laid);
    }
    if read && page {
        in_place::lay_written(text, at, (inner, left), y, laid);
    } else if read {
        *y += 2.;
        text::put(&markdown::within(text, starts), inner, left, y, ink, laid);
        // The heads of what it has in it do not stay in sight under its own.
        laid.heads.truncate(within);
        *y += 2.;
    } else if whole {
        laid.pans.push(Pan { x: left - BEYOND, y: *y, height: row() * lines.len() as f64, width: longest + 2. * BEYOND, room: inner + 2. * BEYOND, boxed: true });
        let pan = laid.pans.len() as u8;
        for line in &lines {
            laid.lines.push(line.whole(left, *y, pan));
            *y += row();
        }
    } else {
        // It counts among those that move, so that the others keep how far
        // they were moved as this one is wrapped.
        if longest > inner && parts.is_some() && laid.pans.len() < usize::from(u8::MAX) {
            laid.pans.push(Pan { x: left, y: *y, height: 0., width: inner, room: inner, boxed: true });
        }
        for line in &lines {
            line.wrapped(left, inner, y, &mut laid.lines);
        }
    }
    *y += FOOT;
    laid.decos.push(Deco::Fill { x, y: top, width: room, height: *y - top, radius: 12., alpha: 0x0d, ink: Ink::Label, pan: 0 });
    laid.heads.push(Head { bottom: *y, ..head });
}

/// A line of code: as it is shown, its tabs as blanks, its words in the
/// colours the whole line gives them, and where each was written.
struct Coded {
    shown: String,
    words: Vec<(Range<usize>, Tone)>,
    /// Where it begins in the text, and where in what is shown the blanks of
    /// each of its tabs do.
    start: usize,
    tabs: Vec<usize>,
    width: f64,
    /// How wide each letter is, where all are as wide.
    cell: Option<f64>,
}

fn lexed(lang: &str, text: &str, starts: &[usize]) -> Vec<Coded> {
    let lexer = syntax::language(&format!("x.{}", text::extension(lang)));
    let cell = wide(Style::Diff, "0000000000") / 10.;
    let line = |(k, source): (usize, &str)| {
        let shown = source.replace('\t', "    ");
        let tabs = source.match_indices('\t').enumerate().map(|(n, (at, _))| at + 3 * n).collect();
        let cell = shown.is_ascii().then_some(cell);
        let width = cell.map_or_else(|| wide(Style::Diff, &shown), |cell| cell * shown.len() as f64);
        let words = syntax::lex(lexer, &shown).into_iter().collect();
        Coded { words, start: starts.get(k).copied().unwrap_or(0), tabs, width, cell, shown }
    };
    text.split('\n').enumerate().map(line).collect()
}

impl Coded {
    fn wide(&self, piece: &str) -> f64 {
        self.cell.map_or_else(|| wide(Style::Diff, piece), |cell| cell * piece.len() as f64)
    }

    /// The same, or more than the room where it does not fit.
    fn wide_in(&self, piece: &str, room: f64) -> f64 {
        self.wide(if self.cell.is_some() { piece } else { text::beginning(piece, Style::Diff, room) })
    }

    /// Where in the text what is shown from byte `at` on was written.
    fn written(&self, at: usize) -> usize {
        let past = self.tabs.partition_point(|&tab| tab < at);
        self.start + if past > 0 { at.max(self.tabs[past - 1] + 4) - 3 * past } else { at }
    }

    fn run(&self, x: f64, piece: Range<usize>, tone: Tone) -> Run {
        let text = &self.shown[piece.clone()];
        Run { x, width: self.wide(text), text: text.to_owned(), style: Style::Diff, ink: Ink::Tone(tone), code: false, strike: false, looks: 0, link: None, src: self.written(piece.start), drawn: None }
    }

    /// The line as it is, which moves sideways with the others of its block.
    fn whole(&self, x: f64, y: f64, pan: u8) -> Line {
        let mut line = Line { x, y, height: row(), pan, ..Line::default() };
        let mut at = 0.;
        for (range, tone) in &self.words {
            let mut from = range.start;
            while from < range.end {
                let to = self.shown[from..range.end].char_indices().nth(PIECE).map_or(range.end, |(at, _)| from + at);
                let run = self.run(at, from..to, *tone);
                at += run.width;
                line.runs.push(run);
                from = to;
            }
        }
        line
    }

    /// The line broken where its room ends. What is broken off goes on two
    /// letters in.
    fn wrapped(&self, x: f64, inner: f64, y: &mut f64, out: &mut Vec<Line>) {
        let indent = 2. * wide(Style::Diff, "0000000000") / 10.;
        let new = |y: f64| Line { x, y, height: row(), ..Line::default() };
        let mut line = new(*y);
        let mut at = 0.;
        for (range, tone) in &self.words {
            let Range { mut start, end } = range.clone();
            while start < end {
                let word = &self.shown[start..end];
                let (room, width) = (inner - at, self.wide_in(word, inner));
                if width <= room {
                    line.runs.push(self.run(at, start..end, *tone));
                    at += width;
                    break;
                }
                let fresh = at <= indent;
                // The whole word goes on the next line, where it fits there.
                if fresh || width > inner - indent {
                    let fits = self.cell.map_or_else(|| cut(word, Style::Diff, room), |cell| (room / cell).floor().max(0.) as usize).min(word.len());
                    // A line has one letter at least.
                    let first = word.chars().next().map_or(0, char::len_utf8);
                    let fits = if fresh { fits.max(first) } else if self.wide(&word[..fits]) > room { 0 } else { fits };
                    if fits > 0 {
                        line.runs.push(self.run(at, start..start + fits, *tone));
                        start += fits;
                    }
                }
                *y += row();
                out.push(std::mem::replace(&mut line, Line { goes_on: Some(0), ..new(*y) }));
                at = indent;
            }
        }
        out.push(line);
        *y += row();
    }
}

fn is_markdown(lang: &str) -> bool {
    ["md", "markdown", "mdx"].iter().any(|one| lang.eq_ignore_ascii_case(one))
}

/// Whether code is a page of its own, from its first word on: a part of one
/// is nothing to look at by itself.
fn is_page(lang: &str, text: &str) -> bool {
    let begins = |word: &str| text.trim_start().get(..word.len()).is_some_and(|said| said.eq_ignore_ascii_case(word));
    ["html", "htm", "xhtml"].iter().any(|one| lang.eq_ignore_ascii_case(one)) && (begins("<!doctype html") || begins("<html"))
}

/// The longest command that is put at a prompt, in bytes.
const LONGEST: usize = 16 << 10;

/// What of a block of `lang` is typed at a prompt, if it is one of a shell:
/// what stands after each `$ ` where the first line that is no comment begins
/// with one, for the rest is what was printed then; else all of it, without the
/// lines that are comments alone, which not every shell takes at its prompt.
/// None where it is not finished, or has signs that one does not see.
pub fn command(lang: &str, text: &str) -> Option<String> {
    let shell = ["sh", "bash", "zsh", "fish", "shell", "powershell", "pwsh"].iter().any(|one| lang.eq_ignore_ascii_case(one));
    let text = &text.replace("\r\n", "\n");
    if !shell || text.len() > LONGEST || text.chars().any(|c| c != '\n' && c != '\t' && (c.is_control() || unseen(c))) {
        return None;
    }
    let typed = |line: &str| line.trim_start().strip_prefix("$ ").map(str::to_owned);
    let says = |line: &&str| !line.trim().is_empty() && !line.trim_start().starts_with('#');
    let prompts = text.lines().find(says).is_some_and(|line| typed(line).is_some());
    let words = if prompts {
        let mut lines: Vec<String> = vec![];
        for line in text.lines() {
            match typed(line) {
                Some(line) => lines.push(line),
                None if lines.last().is_some_and(|line| line.ends_with('\\')) => lines.push(line.to_owned()),
                None => {}
            }
        }
        lines.join("\n")
    } else {
        without_comments(text)
    };
    let words = words.trim_matches(['\n', ' ', '\t']).to_owned();
    (!words.is_empty() && !words.ends_with('\\')).then_some(words)
}

/// Whether a sign is one that one does not see, or that turns the words
/// around it.
fn unseen(c: char) -> bool {
    matches!(c, '\u{ad}' | '\u{34f}' | '\u{61c}' | '\u{115f}' | '\u{1160}' | '\u{17b4}' | '\u{17b5}' | '\u{180e}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{3164}' | '\u{feff}' | '\u{ffa0}' | '\u{fff0}'..='\u{fffb}' | '\u{1d173}'..='\u{1d17a}' | '\u{e0000}'..='\u{e0fff}')
}

/// `text` without the lines that are a comment alone. Those in quotes are
/// none, and where a part of it is handed to a command as it stands (`<<`) all
/// of it stays.
fn without_comments(text: &str) -> String {
    if text.contains("<<") {
        return text.to_owned();
    }
    let mut quote = None;
    let mut kept = vec![];
    for line in text.lines() {
        if quote.is_none() && line.trim_start().starts_with('#') {
            continue;
        }
        kept.push(line);
        let mut chars = line.chars().peekable();
        let mut before = ' ';
        while let Some(c) = chars.next() {
            match (quote, c) {
                (None | Some('"'), '\\') => _ = chars.next(),
                (None, '\'' | '"' | '`') => quote = Some(c),
                (None, '#') if before.is_whitespace() => break,
                (Some(open), c) if open == c => quote = None,
                _ => {}
            }
            before = c;
        }
    }
    kept.join("\n")
}

#[cfg(test)]
mod tests {
    use super::super::drawing;
    use super::super::parts::Parts;
    use super::*;
    use crate::app::{renderer::Mark, theme};
    use std::collections::{HashMap, HashSet};

    fn laid(text: &str, room: f64, parts: &Parts) -> Laid {
        drawing::laid(&markdown::parse(text, false), room, Ink::Label, parts)
    }

    /// What the heads offer, with where the block of each begins.
    fn offered(laid: &Laid) -> Vec<(Does, usize)> {
        laid.decos.iter().filter_map(|deco| if let Deco::Part { press, .. } = deco { Some((press.does, press.at)) } else { None }).collect()
    }

    fn lines(laid: &Laid) -> Vec<String> {
        laid.lines.iter().map(|line| line.runs.iter().map(|run| run.text.as_str()).collect()).collect()
    }

    /// Each run that begins with a letter says where that was written.
    fn is_where_it_was_written(laid: &Laid, source: &str) {
        for run in laid.lines.iter().flat_map(|line| &line.runs).filter(|run| !run.text.starts_with(' ')) {
            assert_eq!(source.get(run.src..run.src + run.text.len()), Some(run.text.as_str()), "{run:?}");
        }
    }

    #[test]
    fn the_lines_of_a_block_wrap_or_stay_whole_and_move_sideways_as_is_chosen_for_it() {
        let long = "let every_pane = self.panes.iter().filter(|pane| pane.dirty).map(|pane| pane.number).collect::<Vec<_>>();";
        let text = format!("```rust\nlet a = 1;\n{long}\n```\n\n```rust\nlet b = 2;\n```\n\n```rust\n{long}\n```\n");
        let [first, last] = [text.find("let a").unwrap(), text.rfind(long).unwrap()];
        let usual = laid(&text, 400., &Parts::default());
        // Only of those with a line wider than their room one can choose.
        assert_eq!(offered(&usual), [(Does::Whole, first), (Does::Whole, last)]);
        assert!(lines(&usual).len() > 6 && usual.lines.iter().all(|line| line.pan == 0) && usual.pans.iter().all(|pan| pan.most() <= 0.));
        is_where_it_was_written(&usual, &text);
        let one = laid(&text, 400., &Parts { wraps: HashMap::from([(first, false)]), ..Parts::default() });
        assert_eq!(offered(&one), [(Does::Wrap, first), (Does::Whole, last)]);
        assert_eq!(lines(&one)[..3], ["let a = 1;", long, "let b = 2;"]);
        assert!(one.lines[..2].iter().all(|line| line.pan == 1) && one.pans[0].most() > 100. && one.pans[0].boxed);
        assert!(one.pans[0].height == 2. * LINE && one.height < usual.height);
        is_where_it_was_written(&one, &text);
        // Where they stay whole unless something else was chosen.
        let whole = laid(&text, 400., &Parts { wraps: HashMap::from([(first, true)]), whole: true, ..Parts::default() });
        assert_eq!(offered(&whole), [(Does::Whole, first), (Does::Wrap, last)]);
        // How far one was moved counts by its place among them, whichever of
        // them wraps.
        assert_eq!([&usual, &one, &whole].map(|laid| laid.pans.len()), [2; 3]);
        // A text whose parts are not pressed has none of it.
        let plain = text::markdown(&text, false, 400., Ink::Label);
        assert!(offered(&plain).is_empty() && plain.pans.is_empty() && lines(&plain) == lines(&usual));
    }

    #[test]
    fn a_tab_is_four_blanks_and_the_words_after_it_are_where_they_were_written() {
        let text = "```go\n\tif ready {\n\t\treturn\tnil // çünkü hazır\n\t}\n```\n";
        for wraps in [true, false] {
            let laid = laid(text, 160., &Parts { whole: !wraps, ..Parts::default() });
            assert!(lines(&laid)[0].starts_with("    if"));
            is_where_it_was_written(&laid, text);
        }
    }

    #[test]
    fn of_a_very_long_line_that_stays_whole_only_what_is_in_sight_is_drawn() {
        let text = format!("```text\n{}\n```\n", "0123456789".repeat(10_000));
        let laid = laid(&text, 600., &Parts { whole: true, ..Parts::default() });
        assert_eq!((laid.lines.len(), laid.lines[0].runs.iter().map(|run| run.text.len()).sum::<usize>()), (1, 100_000));
        let drawn = |pan: f64| {
            let mut marks = vec![];
            text::paint(&laid, &mut Paint { marks: &mut marks, scale: 1. }, &theme::DARK, 0, 0, Rect { x: 0, y: 0, width: 700, height: 400 }, (None, None), &[pan]);
            marks.iter().filter_map(|mark| if let Mark::Label { text, style: Style::Diff, .. } = mark { Some(text.len()) } else { None }).sum::<usize>()
        };
        for pan in [0., 5000., laid.pans[0].most()] {
            assert!((60..1000).contains(&drawn(pan)), "{} at {pan}", drawn(pan));
        }
    }

    #[test]
    fn the_head_of_a_long_block_stays_at_the_edge_until_the_block_ends() {
        let text = format!("Before it.\n\n```rust\n{}```\n\nAfter it.\n", "let a = 1;\n".repeat(40));
        let laid = laid(&text, 600., &Parts::default());
        let head = &laid.heads[0];
        let (top, bottom) = (head.top, head.bottom);
        let at = |seen: f64| over(&laid, seen).map(|(_, at)| at);
        assert_eq!([at(0.), at(top - 1.), at(top)], [None; 3]);
        assert_eq!([at(top + 1.), at(top + 300.)], [Some(top + 1.), Some(top + 300.)]);
        // With the block's end it goes, and does not hang over its last line.
        assert_eq!([at(bottom - 20.), at(bottom)], [Some(bottom - FOOT - HEAD), None]);
        // A press finds in it what it has where it was laid out, and beside
        // it what is there.
        assert_eq!([under(&laid, top + 310., top + 300.), under(&laid, top + 331., top + 300.), under(&laid, top + 10., 0.)], [top + 10., top + 331., top + 10.]);
        // What is drawn: its words where the text begins to be in sight, over
        // the lines.
        let drawn = |seen: f64| {
            let mut marks = vec![];
            let clip = Rect { x: 0, y: 100, width: 700, height: 400 };
            text::paint(&laid, &mut Paint { marks: &mut marks, scale: 1. }, &theme::DARK, 0, clip.y - seen as i32, clip, (None, None), &[]);
            let words: Vec<(String, i32)> = marks.iter().filter_map(|mark| if let Mark::Label { text, y, style: Style::Note, .. } = mark { Some((text.to_string(), *y)) } else { None }).collect();
            let ground = marks.iter().rposition(|mark| matches!(mark, Mark::Rect { y: 100, height: 30, color, .. } if color[..3] == ground(&theme::DARK, theme::DARK.background)));
            let last = marks.iter().rposition(|mark| matches!(mark, Mark::Label { text, .. } if text.contains("let")));
            (words, ground.is_some() && ground > last)
        };
        let (first, over_it) = drawn(top.floor());
        assert!(first.len() == 2 && !over_it, "{first:?}");
        let (then, over_it) = drawn(top.floor() + 300.);
        assert!(over_it && then == first, "{then:?} {first:?}");
        // The next word of the text has nothing of it over it any more.
        assert_eq!(drawn(bottom.ceil() + 1.), (vec![], false));
    }

    #[test]
    fn markdown_given_as_code_shows_as_it_reads_where_one_asks_for_it() {
        let text = "1. As written:\n\n   ```md\n   # Notes\n\n   Some **bold** words\n\n   ```rust\n   let a = 1;\n   ```\n   ```\n\nAfter it.\n".replace("```md", "````md").replace("   ```\n\nAfter", "   ````\n\nAfter");
        let at = text.find("# Notes").unwrap();
        let written = laid(&text, 600., &Parts::default());
        assert_eq!(offered(&written), [(Does::Preview, at)]);
        assert!(lines(&written).contains(&"Some **bold** words".to_owned()));
        let read = laid(&text, 600., &Parts { reads: HashSet::from([at]), ..Parts::default() });
        assert_eq!(offered(&read), [(Does::Source, at)]);
        assert_eq!(lines(&read), ["As written:", "Notes", "Some bold words", "let a = 1;", "After it."]);
        is_where_it_was_written(&read, &text);
        assert!(read.lines[2].runs.iter().any(|run| run.style == Style::Strong && run.text == "bold"));
        // One head stays in sight, that of the block itself: what it is, how
        // it shows and its Copy.
        assert_eq!((read.heads.len(), read.heads[0].decos.len()), (1, 3));
        // One that is still being written can be read too; a text whose parts
        // are not pressed, and one with nothing in it, offer nothing.
        let growing = drawing::laid(&markdown::parse("```markdown\n# No", true), 600., Ink::Label, &Parts::default());
        assert_eq!(offered(&growing), [(Does::Preview, 12)]);
        assert!(offered(&text::markdown(&text, false, 600., Ink::Label)).is_empty() && offered(&laid("```md\n\n```\n", 600., &Parts::default())).is_empty());
    }

    #[test]
    fn a_page_is_code_that_is_one_from_its_first_word_on() {
        for (lang, text, is) in [
            ("html", "<!DOCTYPE html>\n<p>1", true),
            ("HTML", "\n  <html lang=en>", true),
            ("html", "<p>1</p>", false),
            ("html", "", false),
            ("html", "ü", false),
            ("jsx", "<html>", false),
        ] {
            assert_eq!(is_page(lang, text), is, "{lang} {text:?}");
        }
        // Where nothing draws one there is nothing to press.
        assert!(offered(&laid("```html\n<!doctype html>\n<p>1\n```\n", 600., &Parts::default())).is_empty());
    }

    #[test]
    fn a_shells_block_goes_to_a_prompt_once_it_is_written_to_its_end() {
        let runs = |text: &str, open: bool| {
            let laid = drawing::laid(&markdown::parse(text, open), 600., Ink::Label, &Parts::default());
            laid.decos.iter().filter_map(|deco| if let Deco::Part { press, .. } = deco { Some(press.words.to_string()) } else { None }).collect::<Vec<_>>()
        };
        for (text, open, wanted) in [
            ("```sh\ncargo test\n```", false, vec!["cargo test"]),
            // While the answer goes on after it.
            ("```sh\ncargo test\n```\n\nThen", true, vec!["cargo test"]),
            ("```sh\ncargo te", true, vec![]),
            ("```sh\ncargo test\n``", true, vec![]),
            // An answer that was cut off in it.
            ("```sh\ncargo te", false, vec![]),
            ("> ```bash\n> make\n> ```\n", false, vec!["make"]),
            ("> ```bash\n> make\n\nAfter the quote", false, vec![]),
            ("- Once:\n  ```zsh\n  make\n  ```\n- Twice", false, vec!["make"]),
            ("~~~~shell\nmake\n~~~\n", false, vec![]),
            ("~~~~shell\nmake\n~~~~\n", false, vec!["make"]),
            ("```rust\nfn main() {}\n```", false, vec![]),
        ] {
            assert_eq!(runs(text, open), wanted, "{text:?}");
        }
    }

    #[test]
    fn at_a_prompt_stands_what_is_typed_there_and_nothing_one_does_not_see() {
        let said = |text: &str| command("sh", text).unwrap_or_default();
        for (text, wanted) in [
            ("cargo test\n", "cargo test"),
            ("cd web\r\nnpm test\r\n", "cd web\nnpm test"),
            // What was printed is not typed, nor is the sign before it.
            ("$ git status\nOn branch main\n$ git push\n", "git status\ngit push"),
            ("$ docker run \\\n    --rm orbit\nready\n", "docker run \\\n    --rm orbit"),
            ("# In the project's folder\n\n$ touch notes.md\n", "touch notes.md"),
            ("echo $HOME", "echo $HOME"),
            // Comments alone on a line are for who reads them.
            ("# Build it first\nmake\n\n  # and then\nmake test # all of it\n", "make\n\nmake test # all of it"),
            ("echo 'one\n# two\nthree'\n", "echo 'one\n# two\nthree'"),
            ("echo \"it\\\"s\n# in it\"\n# not in it\nls", "echo \"it\\\"s\n# in it\"\nls"),
            ("cat <<END > notes.md\n# Notes\nEND\n", "cat <<END > notes.md\n# Notes\nEND"),
            ("echo done ✔️ çalıştı", "echo done ✔️ çalıştı"),
            // One that goes on where the block ends, and nothing at all.
            ("make \\\n", ""),
            ("# only a word\n", ""),
            (" \n", ""),
            // What one would not see, or see otherwise.
            ("echo a\u{202e}b", ""),
            ("echo a\u{200b}b", ""),
            ("echo \u{1b}[31ma", ""),
            ("rm -rf\u{3164}x", ""),
        ] {
            assert_eq!(said(text), wanted, "{text:?}");
        }
        assert_eq!((said(&"a".repeat(LONGEST + 1)), command("PowerShell", "ls").as_deref(), command("text", "ls"), command("", "ls")), (String::new(), Some("ls"), None, None));
    }
}
