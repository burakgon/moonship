//! Where everything in a diff goes. One pass draws it, tells where a press
//! lands and says it in words, so that the three never differ.
use super::{Action, Changes, Kind, diff::{Diff, Row}, find::Hit, notes::Editor, rows::{Band, Room}, visible};
use crate::app::{
    card::{self, Paint, tint},
    files::syntax,
    glyphs::Style,
    icons::Icon,
    renderer::{Align, Mark},
    sidebar::Rect,
    text_field::measure,
    theme::{Rgba, Theme},
};
use std::fmt::Write as _;

/// Sizes, in points, as the design has them.
const BAR: f64 = 32.;
const TOP: f64 = 2.;
pub(super) const LINE: f64 = 21.;
const SQUARE: f64 = 28.;
/// From this width on there is room for two columns.
const WIDE: f64 = 680.;
/// The card's own corners: what is drawn at its foot keeps off them.
const ROUND: f64 = 12.;
/// Where line numbers end, unless they are long, and how far from there the
/// code begins: the sign is between them.
const NUMBER: f64 = 28.;
const SIGN: f64 = 24.;

fn bottom(r: Rect) -> i32 {
    r.y + r.height
}

fn end(r: Rect) -> i32 {
    r.x + r.width
}

#[derive(Clone, Copy)]
pub(super) struct Geometry {
    pub area: Rect,
    pub bar: Rect,
    pub code: Rect,
    pub scale: f64,
    /// There is room for two columns.
    wide: bool,
    /// From the left of a column: where its line numbers end and its code
    /// begins.
    number: i32,
    gutter: i32,
    pub room: Room,
}

impl Geometry {
    fn px(&self, points: f64) -> i32 {
        (points * self.scale).round() as i32
    }

    pub fn page(&self) -> f64 {
        f64::from(self.code.height) / f64::from(self.px(LINE).max(1))
    }
}

#[derive(Default)]
pub(super) struct Scene {
    pub hits: Vec<(Action, Rect)>,
    pub marks: Vec<Mark<'static>>,
    /// Everything in words, when they are asked for.
    pub words: Option<String>,
    pub caret: Option<Rect>,
}

impl Scene {
    pub fn at(&self, x: f64, y: f64) -> Option<Action> {
        self.hits.iter().rev().find(|(_, rect)| rect.contains(x, y)).map(|&(action, _)| action)
    }
}

struct Canvas<'a> {
    p: Paint<'a, 'static>,
    theme: &'a Theme,
    hits: &'a mut Vec<(Action, Rect)>,
    words: &'a mut Option<String>,
    hover: Option<Action>,
    /// The card under the strip, whose foot is round.
    area: Rect,
}

impl Canvas<'_> {
    fn px(&self, points: f64) -> i32 {
        self.p.px(points)
    }

    fn wide(&self, style: Style, text: &str) -> i32 {
        (style.wide(text) * self.p.scale).ceil() as i32 + 1
    }

    fn hit(&mut self, action: Action, rect: Rect) {
        if rect.width > 0 && rect.height > 0 {
            self.hits.push((action, rect));
        }
    }

    fn say(&mut self, what: std::fmt::Arguments<'_>, rect: Rect, words: &str) {
        if let Some(out) = self.words {
            let _ = writeln!(out, "{what} {rect} {words}");
        }
    }

    /// Fills a row over the whole card, or a part of it, as far as the
    /// card's round corners let it.
    fn row(&mut self, r: Rect, color: Rgba) {
        let round = bottom(self.area) - self.px(ROUND);
        let straight = (round - r.y).clamp(0, r.height);
        self.p.fill(Rect { height: straight, ..r }, 0., color);
        let radius = f64::from(self.px(ROUND));
        for y in r.y + straight..bottom(r).min(bottom(self.area)) {
            let down = f64::from(y - round) + 0.5;
            let inset = (radius - (radius * radius - down * down).max(0.).sqrt()).round() as i32;
            let x = r.x.max(self.area.x + inset);
            let width = end(r).min(end(self.area) - inset) - x;
            self.p.fill(Rect { x, y, width, height: 1 }, 0., color);
        }
    }

    fn square(&mut self, action: Action, what: &str, rect: Rect, icon: Icon, size: f64, lit: bool) {
        let c = &self.theme.chrome;
        let over = self.hover == Some(action);
        if over {
            self.p.fill(rect, 8., tint(c.label, 0x12));
        }
        self.p.sized(rect, icon, size, if over || lit { c.label } else { c.secondary });
        self.say(format_args!("change {what}"), rect, "");
        self.hit(action, rect);
    }

    /// A button with a word on it, and the key that does the same.
    fn button(&mut self, action: Action, what: &str, rect: Rect, label: &str, key: &str, main: bool) {
        let c = self.theme.chrome;
        let over = self.hover == Some(action);
        let (face, ink) = if main { (tint(c.label, if over { 0xdd } else { 0xff }), self.theme.background) } else { (tint(c.label, if over { 0x20 } else { 0x12 }), c.label) };
        self.p.fill(rect, 8., face);
        let style = if main { Style::Heading } else { Style::Tab };
        let (width, beside) = (self.wide(style, label), if key.is_empty() { 0 } else { self.wide(Style::Message, key) + self.px(7.) });
        let x = rect.x + (rect.width - width - beside) / 2;
        self.p.text(Rect { x, width, ..rect }, label, style, Align::Start, ink);
        if beside > 0 {
            let quiet = std::array::from_fn(|i| ((u16::from(c.card[i]) + 2 * u16::from(c.secondary[i])) / 3) as u8);
            self.p.text(Rect { x: x + width + self.px(7.), width: beside, ..rect }, key, Style::Message, Align::Start, if main { quiet } else { c.tertiary });
        }
        self.say(format_args!("change {what}"), rect, label);
        self.hit(action, rect);
    }
}

/// Text of several lines on one.
fn flat(text: &str) -> String {
    visible(&text.replace('\n', "⏎"))
}

/// A key as it is written on this computer.
fn primary(key: &'static str) -> &'static str {
    match key {
        "⌘⏎" if cfg!(target_os = "linux") => "Ctrl ⏎",
        key => key,
    }
}

/// A name cut where it says least, in the middle.
fn cut(style: Style, text: &str, room: f64) -> String {
    if style.wide(text) <= room {
        return text.into();
    }
    let parts: Vec<&str> = vt::graphemes(text).collect();
    let keep = |count: usize| format!("{}…{}", parts[..count.div_ceil(2)].concat(), parts[parts.len() - count / 2..].concat());
    let most = (0..parts.len()).collect::<Vec<_>>().partition_point(|&count| style.wide(&keep(count)) <= room);
    if most == 0 { String::new() } else { keep(most - 1) }
}

/// Where a file is, as far as there is room: what comes first goes first.
fn lead(parts: &[String], room: f64) -> String {
    const BETWEEN: &str = "  /  ";
    let whole = |from: usize| format!("{}{}{BETWEEN}", if from > 0 { "…  /  " } else { "" }, parts[from..].join(BETWEEN));
    (0..parts.len()).map(whole).find(|text| Style::Message.wide(text) <= room).unwrap_or_default()
}

impl Changes {
    pub(super) fn geometry(&self, area: Rect, scale: f64) -> Geometry {
        let px = |points: f64| (points * scale).round() as i32;
        let bar = Rect { height: px(BAR).min(area.height), ..area };
        let top = bottom(bar) + px(TOP);
        let code = Rect { y: top, height: (bottom(area) - top).max(0), ..area };
        let wide = area.width >= px(WIDE);
        let paired = wide && self.split;
        let cell = Style::Diff.wide("0000000000") / 10.;
        let digits = self.diff.as_ref().map_or(1, |diff| diff.digits()) as f64;
        let number = (5. + digits * cell).max(NUMBER);
        let side = if paired { code.width / 2 } else { code.width };
        let columns = ((f64::from(side) / scale - number - SIGN - 12.) / cell).floor().max(4.) as usize;
        let room = Room { columns, paired, notes: f64::from(area.width) / scale - number - SIGN - 48., edition: self.review.edition };
        Geometry { area, bar, code, scale, wide, number: px(number), gutter: px(number + SIGN), room }
    }

    /// Lays out what is to be drawn, and keeps the place.
    pub(super) fn fit(&mut self, g: &Geometry) {
        self.prepare(g.room);
        if std::mem::take(&mut self.find.reveal)
            && let Some(Hit { line, span, .. }) = self.find.current().cloned()
        {
            let at = self.rows.partition_point(|row| row.line < line || row.line == line && row.to <= span.start);
            let (at, page) = (self.display.at(at) as f64, g.page().max(1.));
            if at < self.scroll || at + 1. > self.scroll + page {
                self.scroll = (at - (page * 0.35).floor()).max(0.);
            }
        }
        // The last rows can be brought up from the card's round foot.
        let most = self.display.bands.len() as f64 + 1. - g.page();
        self.scroll = self.scroll.clamp(0., most.max(0.));
    }

    pub(super) fn scene(&self, g: &Geometry, theme: &Theme, keys: bool, words: bool) -> Scene {
        let mut scene = Scene { words: words.then(String::new), ..Scene::default() };
        let mut c = Canvas {
            p: Paint { marks: &mut scene.marks, scale: g.scale },
            theme,
            hits: &mut scene.hits,
            words: &mut scene.words,
            hover: self.hovering,
            area: g.area,
        };
        c.row(g.area, tint(theme.background, 255));
        c.say(format_args!("changes {}", self.home.terminal), g.area, "");
        let late = self.late();
        match &self.diff {
            Some(diff) if !late => {
                if (0..diff.lines.len()).all(|at| diff.silent(at)) {
                    self.middle(&mut c, g, "Only its name or its place changed.");
                } else {
                    self.code(&mut c, g, diff);
                }
            }
            _ if late => self.middle(&mut c, g, "Reading…"),
            _ => self.middle(&mut c, g, &self.trouble),
        }
        scene.caret = self.bar(&mut c, g, keys);
        if self.scroll > 0. {
            c.p.fill(Rect { y: bottom(g.bar), height: c.px(0.5).max(1), ..g.area }, 0., theme.chrome.rule);
        }
        if late {
            return scene;
        }
        if let Some(editor) = self.writing() {
            scene.caret = self.note(&mut c, g, editor, keys);
        } else if let Some(span) = self.span().filter(|_| !self.dragging && !self.find.open) {
            self.pill(&mut c, g, span);
        }
        scene
    }

    fn middle(&self, c: &mut Canvas<'_>, g: &Geometry, words: &str) {
        if words.is_empty() {
            return;
        }
        let height = g.code.height - c.px(60.).min(g.code.height / 3);
        let rect = Rect { x: g.code.x + c.px(16.), width: g.code.width - c.px(32.), height, ..g.code };
        c.p.text(rect, words, Style::Quiet, Align::Center, c.theme.chrome.tertiary);
        c.say(format_args!("change empty"), rect, words);
    }

    /// The line at the top: where the file is and how much changed in it,
    /// and what can be done with it. Where the caret of a search is.
    fn bar(&self, c: &mut Canvas<'_>, g: &Geometry, keys: bool) -> Option<Rect> {
        let chrome = c.theme.chrome;
        let bar = g.bar;
        let side = c.px(SQUARE);
        let square = |x: i32| Rect { x, y: bar.y + (bar.height - side) / 2, width: side, height: side };
        let mut right = end(bar) - c.px(10.);
        if self.find.open {
            return self.search(c, g, square, right, keys);
        }
        right -= side;
        c.square(Action::More, "more", square(right), Icon::More, 16., false);
        if self.list.as_ref().is_some_and(|list| !list.files.is_empty()) {
            right -= side + c.px(4.);
            c.square(Action::Find, "find", square(right), Icon::Search, 15., false);
        }
        if g.wide && self.diff.is_some() {
            right -= side + c.px(4.);
            let (action, what) = if self.split { (Action::Unified, "unified") } else { (Action::Split, "split") };
            c.square(action, what, square(right), Icon::Columns, 16., self.split);
        }
        let narrow = bar.width < c.px(440.);
        if let Some((at, count)) = self.position().filter(|(_, count)| *count > 1) {
            let (small, gap) = (c.px(22.), if narrow { c.px(4.) } else { c.px(12.) });
            right -= small + gap;
            c.square(Action::Next, "next", Rect { width: small, ..square(right) }, Icon::Right, 14., false);
            if !narrow {
                let words = format!("{} of {count}", at + 1);
                let width = c.wide(Style::Message, &words);
                right -= width;
                let rect = Rect { x: right, width, ..bar };
                c.p.text(rect, &words, Style::Message, Align::Start, chrome.tertiary);
                c.say(format_args!("change place"), rect, &words);
            }
            right -= small;
            c.square(Action::Previous, "previous", Rect { width: small, ..square(right) }, Icon::Left, 14., false);
        }
        let notes = self.notes_waiting();
        if notes > 0 {
            let words = if notes == 1 { "Send 1 note…".into() } else { format!("Send {notes} notes…") };
            let width = c.wide(Style::Branch, &words) + c.px(20.);
            right -= width + c.px(10.);
            let rect = Rect { x: right, width, height: c.px(24.), y: bar.y + (bar.height - c.px(24.)) / 2 };
            c.p.fill(rect, 7., tint(chrome.label, if c.hover == Some(Action::Send) { 0x20 } else { 0x12 }));
            c.p.text(rect, &words, Style::Branch, Align::Center, chrome.label);
            c.say(format_args!("change ask"), rect, &words);
            c.hit(Action::Send, rect);
        }
        // Notes kept here that could not be read: said where they would be
        // sent from, as long as the room lets it, the name keeping its own.
        if let Some(why) = &self.unread {
            let long = format!("The notes kept here could not be read ({why}): none is kept until they can be.");
            let room = right - bar.x - c.px(240.);
            let words = [long.as_str(), "Notes kept here could not be read"].into_iter().find(|w| c.wide(Style::Message, w) <= room);
            if let Some(words) = words {
                let width = c.wide(Style::Message, words);
                right -= width + c.px(10.);
                let rect = Rect { x: right, width, ..bar };
                c.p.text(rect, words, Style::Message, Align::Start, chrome.status[2]);
                c.say(format_args!("change notes-unread"), rect, &long);
            }
        }
        // What the diff is of, in a chip that opens the others there are.
        let title = visible(&self.source_title());
        let most = ((right - bar.x) / 3).max(c.px(80.));
        let label = cut(Style::Message, &title, f64::from(most - c.px(34.)).max(20.) / c.p.scale);
        let chip = Rect { x: bar.x + c.px(10.), y: bar.y + (bar.height - c.px(24.)) / 2, width: c.wide(Style::Message, &label) + c.px(32.), height: c.px(24.) };
        c.p.fill(chip, 7., tint(chrome.label, if c.hover == Some(Action::Sources) { 0x20 } else { 0x10 }));
        c.p.text(Rect { x: chip.x + c.px(10.), width: chip.width - c.px(30.), ..chip }, &label, Style::Message, Align::Start, chrome.label);
        c.p.sized(Rect { x: chip.x + chip.width - c.px(22.), width: c.px(14.), ..chip }, Icon::Down, 12., chrome.secondary);
        c.say(format_args!("change source"), chip, &title);
        c.hit(Action::Sources, chip);
        let x = chip.x + chip.width + c.px(10.);
        self.name(c, Rect { x, width: right - c.px(12.) - x, ..bar });
        None
    }

    fn name(&self, c: &mut Canvas<'_>, room: Rect) {
        let chrome = c.theme.chrome;
        let late = self.late();
        let path = match self.reading.as_ref().map(|reading| &reading.want) {
            Some(super::Want::File(path, _)) if late => path.clone(),
            _ => self.file.as_ref().map(|file| file.path.clone()).unwrap_or_default(),
        };
        let path = visible(&path);
        let (folder, name) = path.rsplit_once('/').unwrap_or(("", &path));
        let points = |pixels: i32| f64::from(pixels.max(0)) / c.p.scale;
        let name = cut(Style::Message, name, points(room.width));
        let width = c.wide(Style::Message, &name);
        // Then how much changed, then where it is.
        let mut counts = Vec::new();
        if let Some(diff) = self.diff.as_ref().filter(|_| !late) {
            for (sign, count, ink) in [('+', diff.plus, chrome.status[3]), ('−', diff.minus, chrome.status[4])] {
                if count > 0 {
                    counts.push((format!("{sign}{count}"), ink));
                }
            }
        }
        let lines: i32 = counts.iter().map(|(text, _)| c.wide(Style::Count, text) + c.px(4.)).sum::<i32>() + c.px(6.);
        let told = width + lines <= room.width;
        let mut left = room.width - width - if told { lines } else { 0 };
        // The chip before it says what the diff is of.
        let mut parts: Vec<String> = if self.connection.remote() { vec![visible(self.connection.name()), visible(&self.home.project)] } else { vec![visible(&self.home.project)] };
        parts.extend(folder.split('/').filter(|part| !part.is_empty()).map(str::to_owned));
        let lead = if name.is_empty() { String::new() } else { lead(&parts, points(left) - 1.) };
        let before = if lead.is_empty() { 0 } else { c.wide(Style::Message, &lead) };
        left -= before;
        c.p.text(Rect { width: before, ..room }, &lead, Style::Message, Align::Start, chrome.tertiary);
        let mut x = room.x + before;
        c.p.text(Rect { x, width, ..room }, &name, Style::Message, Align::Start, chrome.label);
        x += width + c.px(6.);
        let mut words = format!("{path}{}", counts.iter().map(|(text, _)| format!(" {text}")).collect::<String>());
        if told {
            for (text, ink) in counts {
                let width = c.wide(Style::Count, &text);
                c.p.text(Rect { x: x + c.px(4.), width, ..room }, &text, Style::Count, Align::Start, ink);
                x += width + c.px(4.);
            }
        }
        let beside = match (&self.notice, &self.file) {
            (Some((notice, _)), _) => Some((*notice).to_owned()),
            (None, Some(file)) if !late => match &file.from {
                Some(from) if file.status == 'R' => Some(format!("was {}", visible(from))),
                // An older computer tells apart what is staged of a file.
                _ => file.staged.then(|| "Staged".to_owned()),
            },
            _ => None,
        };
        if let Some(beside) = beside {
            let rect = Rect { x: x + c.px(8.), width: left - c.px(8.), ..room };
            if c.wide(Style::Message, &beside) <= rect.width {
                c.p.text(rect, &beside, Style::Message, Align::Start, chrome.secondary);
            }
            words += &format!(" | {beside}");
        }
        c.say(format_args!("change name"), room, words.trim());
    }

    fn search(&self, c: &mut Canvas<'_>, g: &Geometry, square: impl Fn(i32) -> Rect, mut right: i32, keys: bool) -> Option<Rect> {
        let chrome = c.theme.chrome;
        let side = c.px(SQUARE);
        right -= side;
        c.square(Action::EndFind, "endfind", square(right), Icon::Close, 14., false);
        for (action, what, icon) in [(Action::NextMatch, "nextmatch", Icon::Down), (Action::PrevMatch, "prevmatch", Icon::Up)] {
            right -= side;
            c.square(action, what, square(right), icon, 14., false);
        }
        let left = g.bar.x + c.px(10.);
        let height = c.px(24.);
        let field = Rect { x: left, y: g.bar.y + (g.bar.height - height) / 2, width: right - c.px(6.) - left, height };
        c.p.fill(field, 7., tint(chrome.label, 0x12));
        c.p.sized(Rect { width: c.px(26.), ..field }, Icon::Search, 13., chrome.secondary);
        let status = self.find.status();
        let width = if status.is_empty() { 0 } else { c.wide(Style::Message, &status) };
        c.p.text(Rect { x: end(field) - width - c.px(8.), width, ..field }, &status, Style::Message, Align::Start, chrome.tertiary);
        let text = Rect { x: field.x + c.px(26.), width: field.width - c.px(26. + 16.) - width, ..field };
        let typing = keys && self.find.typing;
        let caret = self.find.field.paint_in(Style::Entry, &mut c.p, c.theme, text, typing, "Find in what changed");
        c.say(format_args!("change search"), field, &format!("{} | {status}", visible(&self.find.field.value)));
        c.hit(Action::Find, field);
        caret
    }

    fn code(&self, c: &mut Canvas<'_>, g: &Geometry, diff: &Diff) {
        let step = c.px(LINE);
        let code = g.code;
        let mut y = code.y - (self.scroll.fract() * f64::from(step)).round() as i32;
        c.p.marks.push(Mark::Clip(Some(code)));
        for &band in self.display.bands.iter().skip(self.scroll as usize) {
            if y >= bottom(code) {
                break;
            }
            let row = Rect { y, height: step, ..code };
            match band {
                Band::Full(i) => self.line(c, g, diff, &self.rows[i], row, None),
                Band::Pair(before, after) => {
                    let half = row.width / 2;
                    for (old, part, i) in [(true, Rect { width: half, ..row }, before), (false, Rect { x: row.x + half, width: row.width - half, ..row }, after)] {
                        match i {
                            Some(i) => self.line(c, g, diff, &self.rows[i], part, Some(old)),
                            None => c.row(part, tint(c.theme.chrome.label, 0x08)),
                        }
                    }
                    c.row(Rect { x: row.x + half, width: c.px(0.5).max(1), ..row }, c.theme.chrome.rule);
                }
                Band::Note(note, at) => self.noted_row(c, g, row, note, at),
            }
            y += step;
        }
        c.p.marks.push(Mark::Clip(None));
        let (page, all) = (g.page(), self.display.bands.len() as f64 + 1.);
        if all > page {
            let room = code.height - c.px(ROUND);
            let height = (f64::from(room) * page / all).max(f64::from(c.px(24.))) as i32;
            let at = code.y + (f64::from(room - height) * (self.scroll / (all - page)).clamp(0., 1.)) as i32;
            let bar = Rect { x: end(code) - c.px(6.), y: at, width: c.px(3.), height };
            c.p.fill(bar, 1.5, tint(c.theme.chrome.secondary, 0x6e));
        }
    }

    /// A piece of a line: in one column, or in the left or the right of two.
    fn line(&self, c: &mut Canvas<'_>, g: &Geometry, diff: &Diff, row: &Row, band: Rect, before: Option<bool>) {
        let chrome = c.theme.chrome;
        let dark = c.theme.is_dark();
        let line = &diff.lines[row.line];
        let (sign, ink) = match line.kind {
            Kind::Add => ("+", chrome.status[3]),
            Kind::Remove => ("−", chrome.status[4]),
            _ => ("", chrome.tertiary),
        };
        if !sign.is_empty() {
            c.row(band, tint(ink, if dark { 0x26 } else { 0x1c }));
        } else if line.kind == Kind::Hunk {
            c.row(band, tint(chrome.label, 0x08));
        }
        let first = row.from == 0;
        let chosen = self.span().is_some_and(|(from, to)| from <= row.line && row.line <= to);
        let over = matches!(c.hover, Some(Action::Line(i) | Action::Add(i)) if i == row.line);
        if chosen {
            c.row(band, tint(c.theme.accent(), 0x42));
        }
        let body = Rect { x: band.x + g.gutter, width: band.width - g.gutter - c.px(8.), ..band };
        let number = Rect { width: g.number, ..band };
        // Under the pointer a line has a plus, for a note on it.
        let chip = Rect { x: band.x + g.number - c.px(20.), y: band.y + c.px(1.), width: c.px(22.), height: band.height - c.px(2.) };
        let adds = over && first && !chosen && !self.dragging && !self.find.open && line.kind != Kind::Hunk && self.writing().is_none();
        if first && !adds {
            let n = match before {
                Some(true) => line.old,
                Some(false) => line.new,
                None => line.new.or(line.old),
            };
            let words = match line.kind {
                Kind::Hunk => "⋯".into(),
                _ => n.map(|n| n.to_string()).unwrap_or_default(),
            };
            c.p.text(number, &words, Style::Diff, Align::End, chrome.tertiary);
        }
        if first {
            c.p.text(Rect { x: number.x + number.width, width: g.gutter - g.number, ..band }, sign, Style::Diff, Align::Center, ink);
        }
        if let Some(range) = &self.display.emphasis[row.line] {
            let (from, to) = (row.from.max(range.start), row.to.min(range.end));
            if from < to {
                let x = body.x + measure(&line.text[row.from..from], g.scale);
                let width = measure(&line.text[from..to], g.scale).min(end(body) - x).max(0);
                c.p.fill(Rect { x, width, ..body }, 2., tint(ink, if dark { 0x4d } else { 0x3a }));
            }
        }
        if self.find.open {
            self.matches(c, diff, row, body, &line.text);
        }
        let text = &line.text[row.from..row.to];
        match line.kind {
            Kind::Hunk => {
                if first {
                    c.p.text(body, line.heading(), Style::Message, Align::Start, chrome.tertiary);
                }
            }
            Kind::Info => c.p.text(body, text.trim_start_matches("\\ "), Style::Message, Align::Start, chrome.tertiary),
            _ => {
                // A letter of another font can be wider than its cell: it
                // never reaches into the other column.
                let half = (before == Some(true)).then_some(Rect { width: band.width, ..g.code });
                if half.is_some() {
                    c.p.marks.push(Mark::Clip(half));
                }
                syntax::draw(&mut c.p, c.theme, body, text, syntax::language(&diff.patch.file.path));
                if half.is_some() {
                    c.p.marks.push(Mark::Clip(Some(g.code)));
                }
            }
        }
        let top = band.y.max(g.code.y);
        let seen = Rect { y: top, height: bottom(band).min(bottom(g.code)) - top, ..band };
        if first {
            let words = if line.kind == Kind::Hunk { line.heading() } else { &line.text };
            c.say(format_args!("change-line {}", row.line), seen, &format!("{sign}{words}{}", if chosen { " | chosen" } else { "" }));
        }
        c.hit(Action::Line(row.line), seen);
        if adds {
            let lit = c.hover == Some(Action::Add(row.line));
            c.p.fill(chip, 6., tint(c.theme.accent(), if lit { 255 } else { 0xd0 }));
            c.p.sized(chip, Icon::Plus, 13., [255; 3]);
            c.hit(Action::Add(row.line), Rect { x: chip.x, width: chip.width, ..seen });
        }
    }

    fn matches(&self, c: &mut Canvas<'_>, diff: &Diff, row: &Row, body: Rect, text: &str) {
        let gold = if c.theme.is_dark() { [0xff, 0xc3, 0x47] } else { [0xfc, 0xac, 0] };
        let hits = self.find.row(&diff.patch.file, row.line);
        let first = hits.partition_point(|hit| hit.span.end <= row.from);
        for hit in hits[first..].iter().take_while(|hit| hit.span.start < row.to) {
            let place = |at: usize| body.x + measure(&text[row.from..at.clamp(row.from, row.to)], c.p.scale);
            let (x, to) = (place(hit.span.start), place(hit.span.end));
            let alpha = if self.find.current() == Some(hit) { 0xa0 } else { 0x40 };
            c.p.fill(Rect { x, y: body.y + c.px(1.), width: (to - x).max(1), height: body.height - c.px(2.) }, 3., tint(gold, alpha));
        }
    }

    /// A row of a note, under its lines.
    fn noted_row(&self, c: &mut Canvas<'_>, g: &Geometry, row: Rect, note: usize, at: usize) {
        let (Some(told), Some(lines)) = (self.review.notes.get(note), self.display.notes.get(note)) else { return };
        let chrome = c.theme.chrome;
        let over = matches!(c.hover, Some(Action::Note(i) | Action::Remove(i)) if i == note);
        let accent = c.theme.accent();
        c.row(row, tint(accent, if over { 0x30 } else { 0x1f }));
        if at == 0 {
            c.p.sized(Rect { x: row.x + g.number - c.px(14.), width: c.px(14.), ..row }, Icon::Pencil, 13., accent);
        }
        let text = Rect { x: row.x + g.gutter, width: row.width - g.gutter - c.px(44.), ..row };
        c.p.text(text, &visible(&lines[at]), Style::Message, Align::Start, chrome.label);
        let top = row.y.max(g.code.y);
        let seen = Rect { y: top, height: bottom(row).min(bottom(g.code)) - top, ..row };
        c.hit(Action::Note(note), seen);
        if at > 0 {
            return;
        }
        let gone = if told.lost { " | its lines changed" } else { "" };
        c.say(format_args!("change-note {note}"), seen, &format!("{}{gone}", flat(&told.body)));
        if told.lost {
            let words = "Its lines changed";
            let width = c.wide(Style::Message, words);
            let rect = Rect { x: end(row) - width - c.px(44.), width, ..row };
            if rect.x > text.x + c.wide(Style::Message, &lines[0]) + c.px(12.) {
                c.p.text(rect, words, Style::Message, Align::Start, chrome.tertiary);
            }
        }
        if over {
            let cross = Rect { x: end(row) - c.px(34.), width: c.px(22.), ..seen };
            c.p.sized(Rect { y: row.y, height: row.height, ..cross }, Icon::Close, 13., if c.hover == Some(Action::Remove(note)) { chrome.label } else { chrome.secondary });
            c.say(format_args!("change-remove {note}"), cross, "");
            c.hit(Action::Remove(note), cross);
        }
    }

    /// A place over the code for what is about these lines: under them, or
    /// above them if there is no room. Nothing if they are out of sight and
    /// it can go without them.
    fn beside(&self, g: &Geometry, (first, last): (usize, usize), size: (i32, i32), x: i32, always: bool) -> Option<Rect> {
        let step = f64::from(g.px(LINE));
        let at = |row: usize| g.code.y + ((row as f64 - self.scroll) * step).round() as i32;
        let (from, to) = self.rows_of(first, last);
        let (top, under) = (at(from), at(to + 1));
        if !always && (under <= g.code.y || top >= bottom(g.code)) {
            return None;
        }
        let gap = g.px(6.);
        let lowest = bottom(g.code) - g.px(10.) - size.1;
        let y = if under + gap <= lowest {
            under + gap
        } else if top - gap - size.1 >= g.code.y {
            (top - gap - size.1).min(lowest)
        } else {
            lowest
        };
        Some(Rect { x, y: y.max(g.code.y), width: size.0, height: size.1 })
    }

    /// What can be done with the chosen lines.
    fn pill(&self, c: &mut Canvas<'_>, g: &Geometry, span: (usize, usize)) {
        let chrome = c.theme.chrome;
        let tight = g.area.width < c.px(380.);
        let ask = match &self.agent {
            Some(name) if !tight => format!("Ask {}", cut(Style::Tab, name, 160.)),
            _ if tight => "Ask".into(),
            _ => "Ask an agent".into(),
        };
        let parts = [(Action::Comment, "comment", "Add Note", "⏎"), (Action::Quote, "quote", ask.as_str(), primary("⌘⏎"))];
        let (pad, gap) = (c.px(12.), c.px(8.));
        let wide = |label: &str, key: &str| c.wide(Style::Tab, label) + gap + c.wide(Style::Message, key) + 2 * pad;
        let widths = parts.map(|(_, _, label, key)| wide(label, key));
        let size = (widths.iter().sum::<i32>(), c.px(32.));
        let x = (end(g.area) - c.px(14.) - size.0).max(g.area.x + c.px(6.));
        let Some(card) = self.beside(g, span, size, x, false) else { return };
        card::small(card, 10., g.scale, c.theme, c.p.marks);
        let mut x = card.x;
        for ((action, what, label, key), width) in parts.into_iter().zip(widths) {
            let part = Rect { x, width, ..card };
            if c.hover == Some(action) {
                c.p.fill(c.p.inset(part, 3., 3.), 7., tint(chrome.label, 0x14));
            }
            let words = c.wide(Style::Tab, label);
            c.p.text(Rect { x: x + pad, width: words, ..part }, label, Style::Tab, Align::Start, chrome.label);
            c.p.text(Rect { x: x + pad + words + gap, width: width - pad - words - gap, ..part }, key, Style::Message, Align::Start, chrome.tertiary);
            if x > card.x {
                c.p.fill(Rect { x, width: c.px(0.5).max(1), y: card.y + c.px(8.), height: card.height - c.px(16.) }, 0., chrome.edge);
            }
            c.say(format_args!("change {what}"), part, label);
            c.hit(action, part);
            x += width;
        }
    }

    /// Where the note that is written is, and its text in it.
    pub(super) fn sheet(&self, g: &Geometry, editor: &Editor) -> (Rect, Rect) {
        let px = |points: f64| g.px(points);
        let width = (g.area.width - px(28.)).min(px(520.)).max(px(120.));
        let x = (g.area.x + g.gutter).min(end(g.area) - px(14.) - width).max(g.area.x + px(6.));
        let text = editor.body.height(width, g.scale).clamp(px(39.), px(186.));
        let height = (text + px(42.)).min(g.code.height);
        let lines = if editor.note.lost { (0, 0) } else { (editor.note.start, editor.note.end) };
        let sheet = self.beside(g, lines, (width, height), x, true).unwrap_or(Rect { x, y: g.code.y, width, height });
        (sheet, Rect { height: height - px(42.), ..sheet })
    }

    fn note(&self, c: &mut Canvas<'_>, g: &Geometry, editor: &Editor, keys: bool) -> Option<Rect> {
        let chrome = c.theme.chrome;
        let (sheet, field) = self.sheet(g, editor);
        card::small(sheet, 12., g.scale, c.theme, c.p.marks);
        let caret = editor.body.draw_focused(&mut c.p, field, c.theme, "What should the agent know about this?", keys);
        c.say(format_args!("change body"), field, &flat(&editor.body.field.value));
        c.hit(Action::Body, sheet);
        let row = Rect { x: sheet.x + c.px(8.), y: bottom(sheet) - c.px(36.), width: sheet.width - c.px(16.), height: c.px(28.) };
        let save = if editor.index.is_some() { "Save" } else { "Add Note" };
        let ready = !editor.body.field.value.trim().is_empty();
        let width = c.wide(Style::Heading, save) + c.wide(Style::Message, "⏎") + c.px(7. + 24.);
        let main = Rect { x: end(row) - width, width, ..row };
        if ready {
            c.button(Action::Save, "save", main, save, "⏎", true);
        } else {
            c.p.fill(main, 8., tint(chrome.label, 0x12));
            c.p.text(main, save, Style::Heading, Align::Center, chrome.tertiary);
            c.say(format_args!("change save-off"), main, save);
        }
        let width = c.wide(Style::Tab, "Cancel") + c.px(24.);
        let cancel = Rect { x: main.x - c.px(6.) - width, width, ..row };
        c.button(Action::Cancel, "cancel", cancel, "Cancel", "", false);
        let mut left = row.x + c.px(4.);
        if editor.index.is_some() {
            let width = c.wide(Style::Tab, "Delete") + c.px(24.);
            c.button(Action::Delete, "delete", Rect { x: row.x, width, ..row }, "Delete", "", false);
            left = row.x + width + c.px(10.);
        }
        if let Some(problem) = editor.problem {
            c.p.text(Rect { x: left, width: cancel.x - c.px(8.) - left, ..row }, problem, Style::Note, Align::Start, c.theme.status_label("error"));
            c.say(format_args!("change problem"), row, problem);
        }
        keys.then_some(caret)
    }
}
