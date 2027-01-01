//! The menu over a field, for the "@" or the "/" that is being written in
//! it: what can stand there, nearest first. Ten rows are in sight and more
//! scroll; under them stands all that the lit one says of itself where its
//! row has no room for that, and the way to the file that says it. It is
//! drawn the same over a chat and over the words of new work.

use super::composer::{Naming, Press};
use super::mentions::Names;
use super::text;
use crate::app::{
    card::Paint,
    glyphs::Style,
    icons::Icon,
    multiline::wrap,
    renderer::{Align, Mark},
    sidebar::Rect,
    theme::Theme,
};

/// A row, what is over the first of them and under the last, and how many
/// are in sight at most and, however low its Pane is, at least.
const ROW: f64 = 30.;
const AIR: f64 = 6.;
const MOST: f64 = 10.;
const MOST_FILES: f64 = 12.;
const LEAST: f64 = 2.5;
/// How wide it is, and where its rows say what they do and whose they are.
const WIDTH: f64 = 430.;
const WIDE: f64 = 600.;
/// What the lit row says of itself, under the rows: its lines, how many
/// there are at most, and what is over and under them.
const LINE: f64 = 18.;
const LINES: usize = 5;
const APART: f64 = 8.;
/// The way to the file that says it, at the end of the first of them.
const OPENS: f64 = 24.;
/// The rows it is not worth it for.
const FEW: f64 = 4.;

/// What a row's sign is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Sign {
    /// A command: its "/" is that.
    #[default]
    None,
    File,
    Folder,
    /// Of what is no file: an agent's mark for a conversation with it.
    Mark(Icon),
}

/// What taking a row does.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Does {
    /// It is written, and the message goes on.
    #[default]
    Write,
    /// It is the whole message, and goes at once.
    Send,
    /// This command of Moonship's is done, and the message stays without
    /// its word.
    Run(&'static str),
    /// What its file says takes the place of its word, once that is read.
    Say,
}

/// One thing the menu offers.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Row {
    pub sign: Sign,
    pub name: String,
    /// What follows a command, shown after its name.
    pub hint: String,
    /// What is beside it: where a file is, what a command does.
    pub aside: String,
    /// All that it says of itself, where that is more than what is beside it.
    pub whole: String,
    /// Whose it is, in a word or two at the row's end.
    pub from: String,
    /// The file that says what it does.
    pub file: Option<String>,
    /// What goes in the field in place of what was written for it.
    pub puts: String,
    pub does: Does,
}

/// A menu over the field.
#[derive(Debug, Clone, PartialEq)]
pub struct Menu {
    pub naming: Naming,
    /// Where its "@" or "/" is in the field, and what was written after it.
    pub at: usize,
    pub query: String,
    pub items: Vec<Row>,
    pub chosen: usize,
    pub shows: Shows,
    /// How far the names of files are read.
    pub names: Names,
}

/// What a menu shows of its rows where its Pane has no room for all.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Shows {
    /// How far they are scrolled, and how far they can be, in points.
    pub scrolled: f64,
    pub most: f64,
    /// The row under the pointer.
    pub pointed: Option<usize>,
    /// Where the rows were drawn last, and which one was chosen then.
    place: Rect,
    chosen: Option<usize>,
    /// How many lines what a row says of itself takes at most, in a menu so
    /// wide: measured once for the rows there are.
    lines: Option<(i32, usize)>,
}

impl Shows {
    /// The same for rows that were read anew.
    pub fn anew(self) -> Shows {
        Shows { lines: None, ..self }
    }
}

impl Menu {
    /// Whether it has a row, or may have one still.
    pub fn offers(&self) -> bool {
        !self.items.is_empty() || self.names == Names::Coming
    }

    /// Whether Return is the menu's: it takes a row, or came before the
    /// names did and is no Send.
    pub fn takes_return(&self) -> bool {
        self.takes_row() || self.names == Names::Coming
    }

    pub fn lit(&self) -> Option<&Row> {
        self.items.get(self.chosen)
    }

    /// Whether Return takes the lit row. A name that stands whole within a
    /// message already is the message's, and Return sends that.
    pub fn takes_row(&self) -> bool {
        // Two signs are a face as well as the beginning of a skill's name.
        if self.naming == Naming::Skill && self.query.chars().count() < 2 && self.chosen == 0 {
            return false;
        }
        self.lit().is_some_and(|row| self.naming != Naming::Within || row.does != Does::Write || row.puts.trim_end().strip_prefix('/') != Some(self.query.as_str()))
    }

    /// Moves its rows by `dy` points, down where that is more than nothing,
    /// where it shows only some of them and the point is on them: whether
    /// they moved, or none where the wheel is not the menu's.
    pub fn scroll(&mut self, x: f64, y: f64, dy: f64) -> Option<bool> {
        let shows = &mut self.shows;
        if shows.most <= 0. || !shows.place.contains(x, y) {
            return None;
        }
        let was = shows.scrolled;
        shows.scrolled = crate::between(was - dy, 0., shows.most);
        Some(shows.scrolled != was)
    }

    /// Its rows stand in `r` now, all of them `whole` pixels high. A row
    /// chosen since it was drawn last comes in sight, with half of the one
    /// after it.
    fn stands(&mut self, r: Rect, whole: i32, scale: f64) {
        let shows = &mut self.shows;
        if shows.chosen.replace(self.chosen) != Some(self.chosen) {
            let (row, high) = (AIR + ROW * self.chosen as f64, f64::from(r.height) / scale);
            shows.scrolled = shows.scrolled.max(row + 1.5 * ROW - high).min(row - 0.5 * ROW);
        }
        shows.most = f64::from((whole - r.height).max(0)) / scale;
        shows.scrolled = crate::between(shows.scrolled, 0., shows.most);
        shows.place = r;
    }

    /// How many lines what the rows say of themselves takes under them in a
    /// menu `width` points wide: none where each has room for its own and no
    /// file says more. The same for all of them, so that no row moves as
    /// another is lit.
    fn lines(&mut self, width: f64) -> usize {
        let of = width.round() as i32;
        if let Some((_, lines)) = self.shows.lines.filter(|(was, _)| *was == of) {
            return lines;
        }
        let stands = self.items.iter().any(|row| row.file.is_some() || row.cut(width));
        let lines = if stands { self.items.iter().map(|row| about(row.says(), width).len()).max().unwrap_or(0).clamp(1, LINES) } else { 0 };
        self.shows.lines = Some((of, lines));
        lines
    }

    /// Lays it out at the foot of the `room` there is for it and draws it;
    /// where it is, and where its rows are. `none` is said where it has none.
    pub fn paint(&mut self, p: &mut Paint<'_, '_>, t: &Theme, room: Rect, hover: Option<&Press>, none: &str) -> (Rect, Vec<(Press, Rect)>) {
        self.shows.pointed = if let Some(Press::Menu(n)) = hover { Some(*n) } else { None };
        let (width, whole) = self.size(room.width, p.scale);
        let lines = self.lines(f64::from(width) / p.scale);
        let mut said = if lines == 0 { 0 } else { p.px(2. * APART + LINE * lines as f64) };
        if f64::from(room.height - said) / p.scale < AIR + FEW * ROW {
            said = 0;
        }
        let most = if self.naming == Naming::File { MOST_FILES } else { MOST };
        let high = height(whole, room.height - said, most, p.scale);
        let r = Rect { x: room.x, y: room.y + room.height - high - said, width, height: high + said };
        let rows = Rect { height: high, ..r };
        self.stands(rows, whole, p.scale);
        let mut hits = self.draw(p, t, r, rows, none);
        if said > 0
            && let Some(lit) = self.lit()
        {
            let c = &t.chrome;
            let line = Rect { y: rows.y + rows.height, height: p.px(1.), ..r };
            p.fill(line, 0., c.rule);
            let inner = Rect { x: r.x + p.px(14.), y: line.y + p.px(APART), width: r.width - p.px(28.), height: p.px(LINE) };
            for (n, words) in about(lit.says(), f64::from(width) / p.scale).into_iter().enumerate() {
                p.text(Rect { y: inner.y + p.px(LINE * n as f64), ..inner }, &words, Style::Message, Align::Start, c.secondary);
            }
            // A press there is none on what lies under it.
            let place = Rect { y: line.y, height: r.y + r.height - line.y, ..r };
            if lit.file.is_some() {
                let over = hover == Some(&Press::Said);
                p.sized(Rect { x: inner.x + inner.width - p.px(OPENS - 8.), width: p.px(OPENS - 8.), ..inner }, Icon::OpenOut, 13., if over { c.label } else { c.tertiary });
            }
            hits.push((Press::Said, place));
        }
        (r, hits)
    }

    /// How wide it is and how high with all its rows, in pixels, in a column
    /// so wide.
    pub fn size(&self, column: i32, scale: f64) -> (i32, i32) {
        let px = |v: f64| (v * scale).round() as i32;
        let wide = if self.naming == Naming::File || self.items.iter().any(|row| !row.from.is_empty()) { WIDE } else { WIDTH };
        (px(wide).min(column), px(2. * AIR + ROW * self.items.len().max(1) as f64))
    }

    /// Draws it where it stands in `r`, its rows in `rows` of that; where
    /// each is.
    pub fn draw(&self, p: &mut Paint<'_, '_>, t: &Theme, r: Rect, rows: Rect, none: &str) -> Vec<(Press, Rect)> {
        let scale = p.scale;
        let px = |v: f64| (v * scale).round() as i32;
        let c = &t.chrome;
        let mut hits: Vec<(Press, Rect)> = vec![];
        // The window's one menu: its float, its rows' highlight.
        crate::app::look::float(p, r, crate::app::look::Float::Menu, t);
        // Rows that are scrolled stay inside it.
        let (page, cut) = (p.clip(), self.shows.most > 0.);
        let inside = if cut { p.inset(rows, 1., 1.) } else { rows };
        if cut {
            p.marks.push(Mark::Clip(Some(page.map_or(inside, |page| inside.within(page)))));
        }
        let up = px(self.shows.scrolled);
        if self.items.is_empty() {
            p.text(Rect { x: r.x + px(14.), y: r.y + px(6.), width: r.width - px(28.), height: px(ROW) }, none, Style::Entry, Align::Start, c.tertiary);
        }
        for (n, item) in self.items.iter().enumerate() {
            let row = Rect { x: r.x + px(6.), y: r.y + px(AIR + ROW * n as f64) - up, width: r.width - px(12.), height: px(ROW) };
            let seen = row.within(inside);
            if seen.height == 0 {
                continue;
            }
            let chosen = n == self.chosen;
            if chosen {
                p.fill(row, crate::app::theme::scale::HIGHLIGHT, t.over());
            } else if self.shows.pointed == Some(n) {
                p.fill(row, crate::app::theme::scale::HIGHLIGHT, c.hover);
            }
            let mut at = row.x + px(8.);
            let sign = match item.sign {
                Sign::None => None,
                Sign::File => Some(Icon::File),
                Sign::Folder => Some(Icon::Folder),
                Sign::Mark(icon) => Some(icon),
            };
            if let Some(sign) = sign {
                p.sized(Rect { x: at, width: px(15.), ..row }, sign, 15., c.secondary);
                at += px(15. + 10.);
            }
            // Whose it is stands at its end, and what it does goes as far as
            // that.
            let mut end = row.x + row.width - px(8.);
            if !item.from.is_empty() {
                let wide = px(text::wide(Style::Note, &item.from));
                p.text(Rect { x: end - wide, width: wide + 1, ..row }, &item.from, Style::Note, Align::Start, c.tertiary);
                end -= wide + px(12.);
            }
            // The name of a conversation may be a whole sentence: where it is
            // from keeps its room beside it.
            let beside = if matches!(item.sign, Sign::Mark(_)) && !item.aside.is_empty() { (px(text::wide(Style::Message, &item.aside)) + px(10.)).min((end - at) * 2 / 5) } else { 0 };
            let nw = px(text::wide(Style::Title, &item.name)).min(end - at - beside);
            p.text(Rect { x: at, width: nw + 2, ..row }, &item.name, Style::Title, Align::Start, c.label);
            at += nw + px(10.);
            // What may follow a command, as its own field shows it.
            if !item.hint.is_empty() {
                let hw = px(text::wide(Style::Mono, &item.hint)).min(end - at - px(60.)).max(0);
                p.text(Rect { x: at, width: hw + 1, ..row }, &item.hint, Style::Mono, Align::Start, c.tertiary);
                at += hw + px(10.);
            }
            p.text(Rect { x: at, width: (end - at).max(0), ..row }, &item.aside, Style::Message, Align::Start, if chosen { c.secondary } else { c.tertiary });
            hits.push((Press::Menu(n), seen));
        }
        if cut {
            p.marks.push(Mark::Clip(page));
        }
        hits
    }
}

impl Row {
    /// It in words: its name, what is beside it, and whose it is.
    pub fn describe(&self) -> String {
        [&self.name, &self.aside, &self.from].into_iter().filter(|words| !words.is_empty()).map(String::as_str).collect::<Vec<_>>().join(" | ")
    }

    /// What it takes from the left of its row, in points, and what the words
    /// at its end take from the right.
    fn beside(&self) -> (f64, f64) {
        let wide = |style: Style, words: &str, air: f64| if words.is_empty() { 0. } else { text::wide(style, words) + air };
        (if self.sign == Sign::None { 0. } else { 25. } + wide(Style::Title, &self.name, 10.) + wide(Style::Mono, &self.hint, 10.), wide(Style::Note, &self.from, 12.))
    }

    /// All that it says of itself.
    pub fn says(&self) -> &str {
        if self.whole.is_empty() { &self.aside } else { &self.whole }
    }

    /// Whether what it says of itself has no room in its row.
    fn cut(&self, width: f64) -> bool {
        let (left, right) = self.beside();
        self.sign == Sign::None && !self.aside.is_empty() && (!self.whole.is_empty() || text::wide(Style::Message, &self.aside) > width - 28. - left - right)
    }
}

/// What a row says of itself, in the lines it takes under the rows of a menu
/// `width` points wide, beside the way to its file; what is more than those
/// ends in "…".
fn about(words: &str, width: f64) -> Vec<String> {
    let room = width - 28. - OPENS;
    let mut lines: Vec<String> = wrap(words, room, |piece| Style::Message.wide(piece)).into_iter().map(|line| words[line].trim_end().to_owned()).collect();
    if lines.len() > LINES {
        lines.truncate(LINES);
        if let Some(last) = lines.last_mut() {
            while !last.is_empty() && Style::Message.wide(&format!("{last}…")) > room {
                last.pop();
            }
            last.push('…');
        }
    }
    lines
}

/// How high the rows, `whole` pixels high, stand where there is `room`. Where
/// not all are in sight, half a row at the edge says that there are more.
fn height(whole: i32, room: i32, most: f64, scale: f64) -> i32 {
    let room = room.min(((AIR + ROW * (most + 0.5)) * scale).round() as i32);
    if whole <= room {
        return whole;
    }
    let rows = ((f64::from(room) / scale - AIR) / ROW - 0.5).floor() + 0.5;
    whole.min(((AIR + ROW * rows.max(LEAST)) * scale).round() as i32)
}
