//! What stands in a field's words as more than its letters: a thing that has
//! a name, as a file or a conversation, drawn as one after its sign. The words
//! stay as they were written, for the draft, for what is copied and for whoever
//! reads the message; how they are drawn, gone through and taken away goes by
//! the whole of it.

use super::marks::{self, Shown};
use crate::app::{
    agents::limits,
    card::{Paint, tint},
    glyphs::Style,
    icons::Icon,
    renderer::Align,
    sidebar::Rect,
    theme::{self, Rgb, Theme},
};
use std::{collections::HashSet, ops::Range, rc::Rc};

/// What a thing in the words is. Its sign and its color go by that.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sort {
    File,
    Folder,
    /// A command or a skill of the agent's: its "/" is its sign.
    Skill,
    /// A conversation with an agent, by the agent's own mark.
    Talk(Icon),
    /// An agent that can be asked, by its mark.
    Agent(Icon),
    Computer,
    /// What goes with the message and has its place here: a picture, what was
    /// quoted, and lines of a Terminal.
    Picture,
    Quote,
    Terminal,
    /// A key that goes beside the message.
    Key,
}

/// A thing in the words.
#[derive(Debug, Clone, PartialEq)]
pub struct Piece {
    /// Where its words are among the others.
    pub at: Range<usize>,
    pub sort: Sort,
    /// What is drawn for them, and all of it for a pointer that rests on it.
    pub name: String,
    pub whole: String,
}

/// Tells which of a field's words are such things: each in their order, none
/// inside another and none across a line's end.
pub trait Names: std::fmt::Debug {
    fn pieces(&self, text: &str) -> Vec<Piece>;
}

/// Around a thing's sign and its name, the sign itself, and how much less
/// high than its line it is, in points.
const BEFORE: f64 = 5.;
const SIGN: f64 = 13.;
const BETWEEN: f64 = 4.;
const AFTER: f64 = 6.;
const LESS: f64 = 2.;
/// The widest it is, and how round.
const MOST: f64 = 280.;
const ROUND: f64 = 5.;

/// A thing as it is drawn: how wide it is, and what of its name has room.
#[derive(Debug, Clone, PartialEq)]
pub struct Laid {
    pub piece: Piece,
    pub wide: f64,
    name: String,
}

impl Sort {
    fn icon(self) -> Option<Icon> {
        Some(match self {
            Sort::File => Icon::File,
            Sort::Folder => Icon::Folder,
            Sort::Skill => return None,
            Sort::Talk(icon) | Sort::Agent(icon) => icon,
            Sort::Computer => Icon::Monitor,
            Sort::Picture => Icon::Picture,
            Sort::Quote => Icon::Reply,
            Sort::Terminal => Icon::Prompt,
            Sort::Key => Icon::Lock,
        })
    }

    fn color(self) -> Rgb {
        match self {
            Sort::File | Sort::Folder | Sort::Picture => [0x00, 0x96, 0xaf],
            Sort::Skill => [0xb2, 0x61, 0xbe],
            Sort::Talk(_) | Sort::Agent(_) => [0x00, 0x9c, 0x96],
            Sort::Computer => [0x3f, 0x9a, 0x4f],
            Sort::Quote => [0x8a, 0x70, 0xdd],
            Sort::Terminal => [0x00, 0x9f, 0x6e],
            Sort::Key => [0xb8, 0x7a, 0x1e],
        }
    }
}

/// The things of a text as they are drawn among words in `style`, in lines
/// `room` points wide.
pub fn laid(pieces: &[Piece], style: Style, room: f64) -> Vec<Laid> {
    let of = |piece: &Piece| {
        let sign = if piece.sort.icon().is_some() { SIGN + BETWEEN } else { 0. };
        let around = BEFORE + sign + AFTER;
        let name = limits::middle(&piece.name, style, (MOST.min(room) - around).max(8.));
        Laid { piece: piece.clone(), wide: (around + style.wide(&name)).min(room.max(1.)), name }
    };
    pieces.iter().map(of).collect()
}

/// A text with what stands in it as things, for its lines.
#[derive(Clone, Copy)]
pub struct Among<'a> {
    pub text: &'a str,
    pub laid: &'a [Laid],
    pub style: Style,
    /// What of its words looks otherwise than in that.
    pub marks: &'a [Shown],
}

/// A stretch of a line: letters, or a thing.
pub enum Stretch<'a> {
    Letters(Range<usize>),
    Thing(&'a Laid),
}

impl Stretch<'_> {
    /// Where it begins.
    pub fn start(&self) -> usize {
        match self {
            Stretch::Letters(at) => at.start,
            Stretch::Thing(laid) => laid.piece.at.start,
        }
    }
}

impl<'a> Among<'a> {
    /// The things that lie in `of`, which begins and ends in none.
    fn things(&self, of: &Range<usize>) -> &'a [Laid] {
        let from = self.laid.partition_point(|laid| laid.piece.at.end <= of.start);
        let to = self.laid.partition_point(|laid| laid.piece.at.start < of.end);
        &self.laid[from..to.max(from)]
    }

    /// The stretches of a line, or of a part of one.
    pub fn stretches(self, of: Range<usize>) -> Vec<Stretch<'a>> {
        let (mut all, mut at) = (Vec::new(), of.start);
        for laid in self.things(&of) {
            if laid.piece.at.start > at {
                all.push(Stretch::Letters(at..laid.piece.at.start));
            }
            all.push(Stretch::Thing(laid));
            at = laid.piece.at.end;
        }
        if at < of.end {
            all.push(Stretch::Letters(at..of.end));
        }
        all
    }

    /// How wide a part of a line is, in points.
    pub fn wide(&self, of: Range<usize>) -> f64 {
        let (mut wide, mut at) = (0., of.start);
        for laid in self.things(&of) {
            let thing = &laid.piece.at;
            wide += self.letters(at..thing.start.max(at)) + if thing.end <= of.end { laid.wide } else { 0. };
            at = thing.end.min(of.end);
        }
        wide + self.letters(at..of.end)
    }

    /// The same of letters alone.
    fn letters(&self, of: Range<usize>) -> f64 {
        if self.marks.is_empty() {
            return self.style.wide(&self.text[of]);
        }
        marks::within(self.marks, of).map(|(at, shown)| shown.map_or(self.style, |shown| shown.style).wide(&self.text[at])).sum()
    }

    /// Where one step to the right from `at` leads: over a letter with all
    /// that belongs to it, or over a whole thing.
    pub fn next(&self, at: usize) -> usize {
        let thing = self.laid.partition_point(|laid| laid.piece.at.end <= at);
        match self.laid.get(thing).filter(|laid| laid.piece.at.start <= at) {
            Some(laid) => laid.piece.at.end,
            None => at + vt::graphemes(&self.text[at..]).next().map_or(0, str::len),
        }
    }

    /// The lines of the text where each has `room` points.
    pub fn lines(&self, room: f64) -> Vec<Range<usize>> {
        lines(self.text, room, |at| self.next(at), |of| self.wide(of))
    }
}

/// The lines of `text` where each has `room`: where a step to the right leads,
/// and how wide a part of a line is, is told by whoever draws it. A line
/// breaks behind its last blank, unless that left most of it empty.
pub fn lines(text: &str, room: f64, next: impl Fn(usize) -> usize, wide: impl Fn(Range<usize>) -> f64) -> Vec<Range<usize>> {
    let mut rows = Vec::new();
    let mut start = 0;
    for part in text.split('\n') {
        let end = start + part.len();
        while start < end {
            // Only as much is looked at as has room, of the longest paste too.
            let (mut bounds, mut stop) = (vec![start], start);
            while stop < end && bounds.len() <= (room.ceil() as usize + 4).max(16) {
                stop = crate::between(next(stop), stop + 1, end);
                bounds.push(stop);
            }
            let mut ends = stop;
            if wide(start..stop) > room {
                let count = bounds.partition_point(|&at| wide(start..at) <= room);
                let fits = count.saturating_sub(1).max(1);
                let blank = |step: &usize| text[bounds[step - 1]..bounds[*step]].chars().all(char::is_whitespace);
                ends = bounds[(1..=fits).rev().find(blank).filter(|step| *step > fits / 3).unwrap_or(fits)];
            }
            rows.push(start..ends);
            start = ends;
        }
        if part.is_empty() {
            rows.push(start..start);
        }
        start = end + 1;
    }
    rows
}

/// `at`, or where the thing that it is inside of begins, or with `end` ends.
pub fn outside(pieces: &[Piece], at: usize, end: bool) -> usize {
    let thing = pieces.partition_point(|piece| piece.at.end <= at);
    match pieces.get(thing).filter(|piece| piece.at.start < at) {
        Some(piece) if end => piece.at.end,
        Some(piece) => piece.at.start,
        None => at,
    }
}

/// Draws a thing in its line, `r` from where it stands on; `lit` while the
/// pointer is over it.
pub fn paint(p: &mut Paint<'_, '_>, r: Rect, laid: &Laid, style: Style, lit: bool, theme: &Theme) {
    let color = laid.piece.sort.color();
    let ground = theme::between(theme.background, color, if lit { 0.3 } else { 0.16 });
    let ink = theme::readable(color, ground, theme.chrome.label, 4.5);
    let less = p.px(LESS);
    let face = Rect { width: p.px(laid.wide), y: r.y + less / 2, height: r.height - less, ..r };
    p.fill(face, ROUND, tint(ground, 0xff));
    let mut x = face.x + p.px(BEFORE);
    if let Some(icon) = laid.piece.sort.icon() {
        p.sized(Rect { x, width: p.px(SIGN), ..face }, icon, SIGN, ink);
        x += p.px(SIGN + BETWEEN);
    }
    p.text(Rect { x, width: face.x + face.width - x, ..r }, &laid.name, style, Align::Start, ink);
}

/// The things of a text as they were last told. A word that is being written
/// is none before a blank stands behind it: it may go on. What was one stays
/// one with the caret right behind it.
#[derive(Debug, Default)]
pub struct Told {
    asked: bool,
    text: String,
    caret: usize,
    /// All there are in the text, and those of them that are drawn.
    all: Vec<Piece>,
    pub pieces: Rc<Vec<Piece>>,
    /// The words that ever were one, for a step back.
    were: HashSet<String>,
}

/// So many of them are remembered.
const WERE: usize = 2000;

impl Told {
    /// Others tell them from here on.
    pub fn anew(&mut self) {
        self.asked = false;
    }

    /// Those of `text`, with the caret at `caret`. The same ones where nothing
    /// became of the change.
    pub fn of(&mut self, names: &dyn Names, text: &str, caret: usize) -> Rc<Vec<Piece>> {
        let same = self.asked && self.text == text;
        if !same || self.caret != caret {
            if !same {
                self.all = names.pieces(text);
            }
            // What is in brackets was put there whole.
            let written = |piece: &Piece| {
                let ends = text[piece.at.end..].find(char::is_whitespace).map_or(text.len(), |blank| piece.at.end + blank);
                piece.at.start < caret && caret <= ends && !text[piece.at.start..].starts_with('[') && !self.was(piece, text)
            };
            let pieces: Vec<Piece> = self.all.iter().filter(|piece| !written(piece)).cloned().collect();
            self.tell(pieces, text);
            (self.asked, self.caret) = (true, caret);
        }
        Rc::clone(&self.pieces)
    }

    /// Every one there is in `text` is whole, wherever the caret is: it was
    /// pasted, or put there.
    pub fn settle(&mut self, names: &dyn Names, text: &str) {
        self.tell(names.pieces(text), text);
        self.asked = false;
    }

    /// After a step back, or forth, what was one is one again.
    pub fn again(&mut self, names: &dyn Names, text: &str) {
        let mut pieces = names.pieces(text);
        pieces.retain(|piece| self.were.contains(&text[piece.at.clone()]));
        self.tell(pieces, text);
        self.asked = false;
    }

    /// Whether it was one in the words before, at the same place.
    fn was(&self, piece: &Piece, text: &str) -> bool {
        self.pieces.iter().any(|before| before.at.start == piece.at.start && self.text.get(before.at.clone()) == text.get(piece.at.clone()))
    }

    fn tell(&mut self, pieces: Vec<Piece>, text: &str) {
        if self.were.len() > WERE {
            self.were.clear();
        }
        self.were.extend(pieces.iter().map(|piece| text[piece.at.clone()].to_owned()));
        if *self.pieces != pieces {
            self.pieces = Rc::new(pieces);
        }
        if self.text != text {
            text.clone_into(&mut self.text);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn thing(text: &str, words: &str, name: &str) -> Piece {
        let at = text.find(words).unwrap();
        Piece { at: at..at + words.len(), sort: Sort::File, name: name.into(), whole: words.into() }
    }

    /// A thing takes the room of its name, wherever its line ends: it is
    /// never cut in two, and a line breaks before it though no blank is there.
    #[test]
    fn a_line_has_a_thing_whole_or_not_at_all() {
        let text = "Look at (@src/app/multiline/pieces.rs) and at @a/very/long/way/of/folders/to/it.rs too";
        let pieces = [thing(text, "@src/app/multiline/pieces.rs", "pieces.rs"), thing(text, "@a/very/long/way/of/folders/to/it.rs", "it.rs")];
        for room in [40., 90., 140., 260., 900.] {
            let laid = laid(&pieces, Style::Body, room);
            let among = Among { text, laid: &laid, style: Style::Body, marks: &[] };
            let rows = among.lines(room);
            assert_eq!(rows.iter().map(|row| &text[row.clone()]).collect::<String>(), text);
            for row in &rows {
                assert!(among.wide(row.clone()) <= room + 0.5 || row.len() == 1, "{room}: {:?}", &text[row.clone()]);
                for edge in [row.start, row.end] {
                    assert_eq!(outside(&pieces, edge, true), edge, "{room}: {:?}", &text[row.clone()]);
                }
            }
        }
        let laid = laid(&pieces, Style::Body, 900.);
        let among = Among { text, laid: &laid, style: Style::Body, marks: &[] };
        assert!(among.wide(0..text.len()) < Style::Body.wide(text));
        assert_eq!(among.lines(900.).len(), 1);
    }

    /// The lines of words alone are what they were.
    #[test]
    fn words_alone_break_behind_their_blanks() {
        let among = |text: &'static str| Among { text, laid: &[], style: Style::Body, marks: &[] };
        let shown = |text: &'static str, room: f64| among(text).lines(room).into_iter().map(|row| &text[row]).collect::<Vec<_>>();
        assert_eq!(shown("one\n\ntwo\n", 400.), ["one", "", "two", ""]);
        let wide = Style::Body.wide("Skip the frames ");
        assert_eq!(shown("Skip the frames nothing changed in", wide + 6.), ["Skip the frames ", "nothing ", "changed in"]);
    }

    /// Each step goes over a letter or over the whole thing, and what lands
    /// inside one goes to the end asked for.
    #[test]
    fn a_step_goes_over_a_thing_as_over_one_letter() {
        let text = "See @src/a.rs é!";
        let pieces = [thing(text, "@src/a.rs", "a.rs")];
        let laid = laid(&pieces, Style::Body, 300.);
        let among = Among { text, laid: &laid, style: Style::Body, marks: &[] };
        let mut at = 0;
        let steps: Vec<usize> = std::iter::from_fn(|| (at < text.len()).then(|| { at = among.next(at); at })).collect();
        assert_eq!(steps, [1, 2, 3, 4, 13, 14, 16, 17]);
        assert_eq!([4, 5, 13].map(|at| outside(&pieces, at, true)), [4, 13, 13]);
        assert_eq!([4, 12, 13].map(|at| outside(&pieces, at, false)), [4, 4, 13]);
    }

    /// Every word that begins with an "@" is one here.
    #[derive(Debug)]
    struct Ats;

    impl Names for Ats {
        fn pieces(&self, text: &str) -> Vec<Piece> {
            let ats = text.match_indices('@').map(|(at, _)| at..at + text[at..].find(char::is_whitespace).unwrap_or(text.len() - at));
            ats.map(|at| Piece { name: text[at.clone()].into(), whole: String::new(), sort: Sort::File, at }).collect()
        }
    }

    /// A word that is being written stays letters until a blank is behind it;
    /// what was a thing stays one with the caret behind it, and is one again
    /// after a step back. What is pasted is one at once.
    #[test]
    fn a_word_is_a_thing_once_it_is_whole_and_stays_one() {
        let mut told = Told::default();
        let names = |told: &mut Told, text: &str, caret: usize| told.of(&Ats, text, caret).iter().map(|piece| piece.name.clone()).collect::<Vec<_>>();
        for text in ["@", "@a", "@a.rs"] {
            assert!(names(&mut told, text, text.len()).is_empty(), "{text}");
        }
        assert_eq!(names(&mut told, "@a.rs ", 6), ["@a.rs"]);
        // The blank is taken away: it is one still, and no more once more is
        // written behind it.
        assert_eq!(names(&mut told, "@a.rs", 5), ["@a.rs"]);
        assert!(names(&mut told, "@a.rsx", 6).is_empty());
        // Away from it with the caret it is one, and back too.
        assert_eq!(names(&mut told, "See @b.rs", 0), ["@b.rs"]);
        assert_eq!(names(&mut told, "See @b.rs", 9), ["@b.rs"]);
        // Taken away and back: as it was; what never was one is none.
        assert!(names(&mut told, "See ", 4).is_empty());
        told.again(&Ats, "See @b.rs");
        assert_eq!(names(&mut told, "See @b.rs", 9), ["@b.rs"]);
        assert!(names(&mut told, "See @c", 6).is_empty());
        told.again(&Ats, "See @c");
        assert!(names(&mut told, "See @c", 6).is_empty());
        told.settle(&Ats, "See @c");
        assert_eq!(names(&mut told, "See @c", 6), ["@c"]);
    }
}
