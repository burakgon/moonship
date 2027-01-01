//! A field, and under it the rows it narrows: a branch to start from, a
//! folder of another computer. It knows how a list is moved in and drawn,
//! not what is in it.
use super::{
    card::{self, Paint, tint},
    glyphs::Style,
    icons::Icon,
    renderer::{Align, Mark},
    sidebar::Rect,
    text_field::{TextField, visible},
    theme::{Rgb, Theme, scale},
};
use desktop::window::{self, Event, KeyKind, MouseKind, Pointer, View, modifiers};
use std::borrow::Cow;

/// Sizes, in points.
pub const WIDTH: f64 = 620.;
const FIELD: f64 = 54.;
const ROW: f64 = 36.;
/// A row of two lines, what is beside a name under it.
const TALL: f64 = 46.;
const PAD: f64 = 8.;
pub const FOOT: f64 = 46.;
const ROWS: usize = 10;

/// How a card's parts lie, in points.
#[derive(Clone, Copy)]
struct Fit {
    /// The field's icon and what is typed after it, from the card's edge.
    icon: f64,
    words: f64,
    /// A row's face and the name after it, from the row's edge; and what is
    /// beside the name, from its end.
    face: f64,
    name: f64,
    beside: f64,
    /// The type of what is beside a name, and of what stands at a row's end.
    aside: Style,
    end: Style,
    /// The name of a group, how high it is and its type.
    head: f64,
    heading: Style,
}

/// As every list lies: the name of a group takes a row of its own.
const LIST: Fit = Fit { icon: 18., words: 46., face: 8., name: 38., beside: 8., aside: Style::Note, end: Style::Message, head: ROW, heading: Style::Section };

/// As a list with tabs under its field lies: the names of its groups are
/// low, so that they part the rows and are not taken for one.
const TABBED: Fit = Fit { icon: 20., words: 49., face: 10., name: 40., beside: 10., aside: Style::Entry, end: Style::Entry, head: 26., heading: Style::Helper };

/// How a row of a list with tabs under its field is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum High {
    /// It names the rows under it.
    Head,
    Row,
    /// Two lines: what is beside a row's name stands under it.
    Two,
}

/// How many rows a list with a band `band` points high under its field has
/// room for in a window `high` points high.
pub fn tabbed_rows(high: f64, band: f64) -> usize {
    ((high - 16. - FIELD - band - 2. * PAD) / ROW).max(0.) as usize
}

/// Where a card of `height` points goes in a window: in the middle, a little
/// below its top, and never over its edges.
pub fn place(size: (usize, usize), scale: f64, height: i32) -> Rect {
    let px = |n: f64| (n * scale).round() as i32;
    let (wide, high) = (size.0 as i32, size.1 as i32);
    let margin = px(if wide < px(460.) { 8. } else { 24. });
    let width = px(WIDTH).min(wide - 2 * margin).max(0);
    let height = height.min(high - 2 * px(8.));
    let y = px(120.).min((high - height) / 3).max(px(8.));
    Rect { x: (wide - width) / 2, y, width, height }
}

/// Where a card of `height` points goes under `under`, the button that
/// opened it: as a menu hangs, its left edge at the button's, moved left
/// only as far as the window's right edge makes it, and never over its
/// edges.
pub fn place_under(size: (usize, usize), scale: f64, height: i32, under: Rect) -> Rect {
    let px = |n: f64| (n * scale).round() as i32;
    let (wide, high) = (size.0 as i32, size.1 as i32);
    let margin = px(if wide < px(460.) { 8. } else { 12. });
    let width = px(WIDTH).min(wide - 2 * margin).max(0);
    let x = under.x.min(wide - margin - width).max(margin);
    let y = under.y + under.height + px(6.);
    Rect { x, y, width, height: height.min(high - y - px(8.)).max(0) }
}

/// What lies behind a card: the window, dimmed as under Settings and a
/// dialog, so that every card over it stands alike.
pub fn behind(size: (usize, usize), theme: &Theme, marks: &mut Vec<Mark<'_>>) {
    super::look::scrim(&mut Paint { marks, scale: 1. }, size, theme);
}

/// What stands before a row's name.
#[derive(Clone, PartialEq)]
pub enum Face {
    Icon(Icon),
    /// A project's letters, in its color.
    Tile(String, usize),
    /// Nothing, in a list of things that are only said.
    None,
}

pub struct Item<'a> {
    pub face: Face,
    pub name: Cow<'a, str>,
    /// Beside the name, and at the row's end.
    pub aside: Cow<'a, str>,
    pub end: Cow<'a, str>,
    /// The color of `end`, where it is not that of what is beside it.
    pub ink: Option<Rgb>,
    /// What goes on there, after everything else.
    pub state: Option<(Icon, Rgb)>,
}

/// What the user did with it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pick {
    /// Nothing that matters to anyone else.
    Stay,
    /// Another text: other rows are found.
    Typed,
    Take(usize),
    /// The button at its foot.
    Done,
    Back,
    Close,
}

#[derive(Default)]
pub struct Picker {
    pub text: TextField,
    at: usize,
    top: f64,
    hover: Option<usize>,
    over_button: bool,
    /// The button it opens under, where it is not in the middle.
    pub under: Option<Rect>,
}

pub struct Layout {
    pub card: Rect,
    field: Rect,
    /// Room under the field for what the list's owner draws there itself,
    /// as Search's tabs: none in most lists.
    band: Rect,
    list: Rect,
    rows: Vec<(usize, Rect)>,
    /// The rows that only say what the ones under them are.
    heads: Vec<usize>,
    /// How its parts lie; and where each row begins in the whole list, and
    /// the last ends, where the names of its groups are lower than its rows.
    fit: Fit,
    tops: Option<Vec<i32>>,
    button: Option<Rect>,
    /// Its button cannot be pressed now, as what the card says tells why.
    button_off: bool,
    /// What an empty list shows, where that is more than a line; and how
    /// many rows the card has room for.
    empty: Option<Nothing>,
    tallest: usize,
    /// How many rows there are, and fit.
    count: usize,
    room: usize,
    /// Where the card ends with the longest list it usually has.
    deepest: i32,
    scale: f64,
}

/// What an empty list shows.
enum Nothing {
    /// The window's one empty state, with this icon.
    State(Icon),
    /// That there is nothing, and under it what more is said of that: where
    /// that goes, as it is broken into lines.
    Told(super::look::Told),
}

impl Picker {
    /// Starts on one of its rows: what holds now.
    pub fn on(at: usize) -> Self {
        Self { at, top: at.saturating_sub(2) as f64, ..Self::default() }
    }

    /// The row under the pointer.
    pub fn hovered(&self) -> Option<usize> {
        self.hover
    }

    /// The pointer went off it, to what its owner shows beside it.
    pub fn left(&mut self) {
        (self.hover, self.over_button) = (None, false);
    }

    /// The row Return takes of `count`: `names` tells one that only names
    /// those under it, which is passed over.
    pub fn taken(&self, count: usize, names: impl Fn(usize) -> bool) -> Option<usize> {
        let at = self.at.min(count.checked_sub(1)?);
        (at..count).find(|at| !names(*at)).or_else(|| (0..at).rev().find(|at| !names(*at)))
    }

    /// The row the user went to: none while the first is chosen as it came.
    pub fn went_to(&self) -> Option<usize> {
        (self.at > 0).then_some(self.at)
    }

    /// Chooses the same row where it is now.
    pub fn follow(&mut self, at: usize) {
        self.top = (self.top + at as f64 - self.at as f64).max(0.);
        self.at = at;
    }

    /// Shows other rows: the first is chosen.
    pub fn reset(&mut self) {
        (self.at, self.top, self.hover) = (0, 0., None);
    }

    /// Where everything goes for the `count` rows found of `all` there are:
    /// as many as there are, up to as many of all as fit.
    pub fn lay_out(&self, size: (usize, usize), scale: f64, (count, all): (usize, usize), button: Option<&str>) -> Layout {
        let px = |n: f64| (n * scale).round() as i32;
        let foot = if button.is_some() { px(FOOT) } else { 0 };
        let full = px(FIELD) + 2 * px(PAD) + foot;
        let high = match self.under {
            Some(under) => size.1 as i32 - (under.y + under.height + px(6.)) - px(8.),
            None => size.1 as i32 - 2 * px(8.),
        };
        let room = ((high - full) / px(ROW)).clamp(1, ROWS as i32) as usize;
        let tallest = crate::between(all, room.min(4), room);
        let tall = match self.under {
            Some(under) => place_under(size, scale, full + px(ROW) * tallest as i32, under),
            None => place(size, scale, full + px(ROW) * tallest as i32),
        };
        // As tall as the rows found, up to all of them that fit, and with
        // none the line that says so: its top stays where the tallest has
        // it, as something is typed, and only its foot moves. No half rows.
        let most = crate::between(count, 1, tallest);
        let card = Rect { height: (full + px(ROW) * most as i32).min(tall.height), ..tall };
        let field = Rect { height: px(FIELD), ..card };
        let band = Rect { y: field.y + field.height, height: 0, ..card };
        let list = Rect { x: card.x + px(PAD), y: field.y + field.height + px(PAD), width: card.width - 2 * px(PAD), height: px(ROW) * most as i32 };
        let top = (crate::between(self.top, 0., count.saturating_sub(most) as f64)).round() as usize;
        let rows = (top..count.min(top + most))
            .map(|at| (at, Rect { y: list.y + (at - top) as i32 * px(ROW), height: px(ROW), ..list }))
            .collect();
        let button = button.map(|label| {
            let width = (Style::Heading.wide(label) * scale) as i32 + px(32.);
            Rect { x: card.x + card.width - px(12.) - width, y: card.y + card.height - px(12.) - px(30.), width, height: px(30.) }
        });
        Layout { card, field, band, list, rows, heads: vec![], fit: LIST, tops: None, button, button_off: false, empty: None, tallest, count, room: most, deepest: tall.y + tall.height, scale }
    }

    /// Where everything goes for the rows found, as high as each is, where a
    /// band `band` points high lies under the field, which the list's owner
    /// draws, as Search its tabs. As many rows as in any list, with the
    /// names over them where the window has room; the top stays where it is,
    /// and the list as tall as it began while it is gone through. No half
    /// rows. `spare` pixels under it stay free, for what its owner shows there.
    pub fn lay_out_tabbed(&self, size: (usize, usize), scale: f64, rows: &[High], band: f64, spare: i32) -> Layout {
        let px = |n: f64| (n * scale).round() as i32;
        let (row, low, margin) = (px(ROW), px(TABBED.head), px(8.));
        let count = rows.len();
        let heads: Vec<usize> = (0..count).filter(|&at| rows[at] == High::Head).collect();
        let full = px(FIELD) + px(band) + 2 * px(PAD);
        let tallest = ((size.1 as i32 - 2 * margin - full - spare) / row).clamp(1, ROWS as i32) as usize;
        let tall = place(size, scale, full + row * tallest as i32 + spare);
        let mut tops = Vec::with_capacity(count + 1);
        tops.push(0);
        for (at, high) in rows.iter().enumerate() {
            tops.push(tops[at] + match high {
                High::Head => low,
                High::Row => row,
                High::Two => px(TALL),
            });
        }
        // The first rows and the names over them, down to the window's edge:
        // the name of a group with none of it in sight is left for later.
        let least = if rows.contains(&High::Two) { px(TALL) } else { row };
        let deepest = (size.1 as i32 - margin - tall.y - full - spare).max(low + least);
        let mut first = 0;
        let mut taken = 0;
        while first < count && tops[first + 1] <= deepest && (heads.contains(&first) || taken < tallest) {
            taken += usize::from(!heads.contains(&first));
            first += 1;
        }
        while first > 1 && first < count && heads.contains(&(first - 1)) {
            first -= 1;
        }
        let high = if count == 0 { row } else { tops[first] };
        let card = Rect { height: (full + high).min(size.1 as i32 - 2 * margin), ..tall };
        let field = Rect { height: px(FIELD), ..card };
        let band = Rect { y: field.y + field.height, height: px(band), ..card };
        let list = Rect { x: card.x + px(PAD), y: band.y + band.height + px(PAD), width: card.width - 2 * px(PAD), height: high };
        let longest = tall.y + full + row * tallest as i32;
        let mut layout = Layout { card, field, band, list, rows: vec![], heads, fit: TABBED, tops: Some(tops), button: None, button_off: false, empty: None, tallest, count, room: 1, deepest: longest, scale };
        let top = crate::between(self.top, 0., layout.last_top() as f64).round() as usize;
        if let Some(tops) = &layout.tops {
            layout.rows = (top..count)
                .take_while(|&at| tops[at + 1] - tops[top] <= high)
                .map(|at| (at, Rect { y: list.y + tops[at] - tops[top], height: tops[at + 1] - tops[at], ..list }))
                .collect();
        }
        layout.room = layout.rows.len().max(1);
        layout
    }

    fn go(&mut self, to: usize, layout: &Layout) {
        let to = to.min(layout.count.saturating_sub(1));
        self.at = if to < self.at { layout.settle(to, false) } else { layout.settle(to, true) };
        // The heading over the first of its rows comes into view with it,
        // where there is room for both.
        let first = if self.at > 0 && layout.heads.contains(&(self.at - 1)) { self.at - 1 } else { self.at };
        let least = layout.least_top(self.at);
        self.top = crate::between(self.top, least as f64, first.max(least) as f64);
        self.hover = None;
    }

    /// The row Return takes.
    fn current(&self, layout: &Layout) -> usize {
        layout.settle(self.at.min(layout.count.saturating_sub(1)), true)
    }

    fn step(&mut self, by: isize, layout: &Layout) -> Pick {
        self.go(self.current(layout).saturating_add_signed(by), layout);
        Pick::Stay
    }

    pub fn chosen(&self, layout: &Layout) -> Option<usize> {
        (layout.count > 0).then(|| self.current(layout))
    }

    pub fn input(&mut self, view: View, event: &Event, layout: &Layout) -> Pick {
        // All of the field's row is the field: beside the first letter, too.
        let text = Rect { x: layout.card.x, width: layout.card.width, ..layout.field };
        match event {
            Event::Key(key) if key.kind == Some(KeyKind::Down) => {
                let page = layout.room as isize;
                let primary = key.modifiers & modifiers::COMMAND != 0
                    || cfg!(target_os = "linux") && key.modifiers & modifiers::CONTROL != 0;
                if !key.composing {
                    // Home and End are the text's while there is any. These
                    // lead to the first row and the last whatever is typed.
                    let held = key.modifiers & (modifiers::SHIFT | modifiers::CONTROL | modifiers::OPTION | modifiers::COMMAND);
                    let (first, last) = if cfg!(target_os = "linux") {
                        ((0x73, modifiers::CONTROL), (0x77, modifiers::CONTROL))
                    } else {
                        ((0x7e, modifiers::COMMAND), (0x7d, modifiers::COMMAND))
                    };
                    let pressed = (key.code, held);
                    let empty = self.text.value.is_empty();
                    if pressed == first || empty && pressed == (0x73, 0) {
                        self.go(0, layout);
                        return Pick::Stay;
                    }
                    if pressed == last || empty && pressed == (0x77, 0) {
                        self.go(usize::MAX, layout);
                        return Pick::Stay;
                    }
                    match key.code {
                        0x35 if key.repeat => return Pick::Stay,
                        0x35 if self.text.value.is_empty() => return Pick::Back,
                        0x35 => {
                            self.text = TextField::default();
                            self.reset();
                            return Pick::Typed;
                        }
                        0x24 | 0x4c if key.repeat => return Pick::Stay,
                        0x24 | 0x4c if primary && layout.button.is_some() => return Pick::Done,
                        0x24 | 0x4c => return self.chosen(layout).map_or(Pick::Stay, Pick::Take),
                        0x7e if !primary => return self.step(-1, layout),
                        0x7d if !primary => return self.step(1, layout),
                        0x74 => return self.step(-page, layout),
                        0x79 => return self.step(page, layout),
                        // There is one field: Tab goes on in the list.
                        0x30 => return self.step(if key.modifiers & modifiers::SHIFT != 0 { -1 } else { 1 }, layout),
                        // Held to clear the text, it stops there: what is
                        // behind this list may be text as well.
                        0x33 | 0x7b if self.text.value.is_empty() => return if key.repeat { Pick::Stay } else { Pick::Back },
                        _ => {}
                    }
                }
                if self.text.edit_key(view, key) {
                    self.reset();
                    return Pick::Typed;
                }
                return Pick::Stay;
            }
            Event::Text(words) | Event::Paste(words) => {
                self.text.clear_composing();
                if self.text.insert(words, matches!(event, Event::Paste(_))) {
                    self.reset();
                    return Pick::Typed;
                }
            }
            Event::Marked { text, selected } => {
                self.text.composing.clone_from(text);
                self.text.composing_cursor = *selected;
            }
            Event::Copy => {
                if let Some(words) = self.text.selected_text() {
                    let _ = view.set_pasteboard_text(words);
                }
            }
            Event::Scroll(scroll) if layout.card.contains(scroll.x, scroll.y) => {
                let rows = if scroll.precise { scroll.dy / ROW } else { scroll.dy };
                self.top = crate::between(self.top - rows, 0., layout.last_top() as f64);
                self.hover = None;
            }
            Event::Left => (self.hover, self.over_button) = (None, false),
            Event::Mouse(mouse) => {
                let row = layout.rows.iter().find(|(_, rect)| rect.contains(mouse.x, mouse.y)).map(|&(at, _)| at);
                let row = row.filter(|at| !layout.heads.contains(at));
                let button = layout.button.is_some_and(|rect| rect.contains(mouse.x, mouse.y));
                match mouse.kind {
                    MouseKind::Moved => {
                        window::set_pointer(if text.contains(mouse.x, mouse.y) {
                            Pointer::Text
                        } else if row.is_some() || button {
                            Pointer::Link
                        } else {
                            Pointer::Arrow
                        });
                        (self.hover, self.over_button) = (row, button);
                    }
                    MouseKind::Down if mouse.button == 0 => {
                        if !layout.card.contains(mouse.x, mouse.y) {
                            return Pick::Close;
                        }
                        if button {
                            return Pick::Done;
                        }
                        if let Some(at) = row {
                            return Pick::Take(at);
                        }
                        if text.contains(mouse.x, mouse.y) {
                            let shift = mouse.modifiers & modifiers::SHIFT != 0;
                            self.text.locate_in(Style::Task, mouse.x, layout.text(), layout.scale, shift, mouse.clicks);
                            self.text.dragging = true;
                        }
                    }
                    MouseKind::Dragged if self.text.dragging => {
                        self.text.locate_in(Style::Task, mouse.x, layout.text(), layout.scale, true, 1);
                    }
                    MouseKind::Up => self.text.dragging = false,
                    _ => {}
                }
            }
            _ => {}
        }
        Pick::Stay
    }

    /// Draws it, and tells where the caret is. `note` stands at its foot, or
    /// in place of the rows while there are none.
    #[allow(clippy::too_many_arguments)]
    pub fn draw<'a>(
        &self, layout: &Layout, theme: &Theme, hint: &str, note: &str, button: Option<&str>,
        item: impl Fn(usize) -> Item<'a>, marks: &mut Vec<Mark<'_>>,
    ) -> Rect {
        let c = &theme.chrome;
        let (fit, tabbed) = (layout.fit, layout.tops.is_some());
        if !tabbed {
            card::frame(layout.card, layout.scale, theme, marks);
        }
        let mut p = Paint { marks, scale: layout.scale };
        if tabbed {
            // The ground of a page's list, on which its lines and the chosen
            // row stand out; white in light, as all that floats.
            super::look::surface(&mut p, layout.card, scale::DIALOG, theme.plane(if theme.is_dark() { 1 } else { 2 }), true, theme);
        }
        let lead = Rect { x: layout.card.x + p.px(fit.icon), width: p.px(18.), ..layout.field };
        p.sized(lead, Icon::Search, 16., c.secondary);
        let caret = self.text.paint_in(Style::Task, &mut p, theme, layout.text(), true, hint).unwrap_or(layout.field);
        let rule = p.px(1.).max(1);
        // Between the card's edges, which it would double where they meet.
        let side = if tabbed { rule } else { 0 };
        p.fill(Rect { x: layout.field.x + side, y: layout.field.y + layout.field.height - rule, width: layout.field.width - 2 * side, height: rule }, 0., theme.edge());
        let chosen = self.current(layout);
        for &(at, r) in &layout.rows {
            if layout.heads.contains(&at) {
                // Nearer the rows it names than those before it.
                let (down, ink) = if tabbed { (p.px(2.), c.secondary) } else { (p.px(10.), c.tertiary) };
                let low = Rect { x: r.x + p.px(10.), y: r.y + down, height: r.height - down, width: r.width - p.px(20.) };
                p.text(low, &item(at).name, fit.heading, Align::Start, ink);
                continue;
            }
            // The chosen row as a menu's: the highlight of its rows. Under
            // tabs it is told from the one under the pointer.
            if at == chosen && tabbed {
                p.fill(r, 8., tint(c.label, if theme.is_dark() { 0x1c } else { 0x14 }));
            } else if at == chosen || self.hover == Some(at) {
                p.fill(r, if tabbed { 8. } else { scale::HIGHLIGHT }, theme.over());
            }
            let item = item(at);
            let lead = Rect { x: r.x + p.px(fit.face), width: p.px(20.), ..r };
            match &item.face {
                Face::Icon(icon) => p.icon(lead, *icon, if at == chosen && !tabbed { c.label } else { c.secondary }),
                Face::Tile(letters, hue) => {
                    let (ink, under) = theme.hue(*hue);
                    let tile = Rect { y: r.y + (r.height - lead.width) / 2, height: lead.width, ..lead };
                    p.fill(tile, 6., under);
                    p.text(tile, letters, Style::Chip, Align::Center, ink);
                }
                Face::None => {}
            }
            let at = layout.words(r, &item);
            if let (Some((icon, ink)), Some(state)) = (item.state, at.state) {
                p.sized(state, icon, 15., ink);
            }
            if let Some(end) = at.end {
                p.text(end, &item.end, fit.end, Align::End, item.ink.unwrap_or(c.secondary));
            }
            p.text(at.name, &visible(&item.name), Style::Title, Align::Start, c.label);
            if let Some(aside) = at.aside {
                p.text(aside, &item.aside, layout.aside(r), Align::Start, c.secondary);
            }
        }
        let last = layout.last_top();
        if last > 0 {
            let track = layout.list;
            let height = (track.height * layout.room as i32 / layout.count as i32).max(p.px(24.));
            let y = track.y + ((track.height - height) as f64 * (self.top / last as f64).clamp(0., 1.)) as i32;
            p.fill(Rect { x: layout.card.x + layout.card.width - p.px(6.), y, width: p.px(3.), height }, 1.5, tint(c.secondary, 0x6e));
        }
        if layout.rows.is_empty() {
            match &layout.empty {
                Some(Nothing::State(icon)) => {
                    super::look::empty(&mut p, layout.list, *icon, note, false, None, theme);
                }
                Some(Nothing::Told(told)) => super::look::told(&mut p, told, theme),
                None => {
                    let row = Rect { height: p.px(ROW), ..layout.list };
                    p.text(row, note, Style::Title, Align::Center, c.secondary);
                }
            }
        }
        if let (Some(r), Some(label)) = (layout.button, button) {
            let x = layout.card.x + p.px(18.);
            if !layout.rows.is_empty() {
                p.text(Rect { x, width: r.x - x - p.px(10.), ..r }, note, Style::Note, Align::Start, c.secondary);
            }
            super::look::button(&mut p, r, label, None, super::look::Kind::Main, super::look::State::hover(self.over_button).off(layout.button_off), theme);
        }
        caret
    }

    /// The rows in sight, as the window's tests read them.
    pub fn describe<'a>(&self, layout: &Layout, item: impl Fn(usize) -> Item<'a>) -> String {
        let mut out = format!("picker card {}{} text {}\n", layout.card, self.text.describe(), self.text.value);
        let chosen = self.current(layout);
        for &(at, rect) in &layout.rows {
            let item = item(at);
            if layout.heads.contains(&at) {
                out.push_str(&format!("pick-head {at} {rect} {}\n", item.name));
                continue;
            }
            let mark = if at == chosen { " chosen" } else { "" };
            let aside = [&item.aside, &item.end].into_iter().filter(|text| !text.is_empty()).map(|text| format!(" | {text}")).collect::<String>();
            out.push_str(&format!("pick {at} {rect}{mark} {}{aside}\n", visible(&item.name)));
        }
        if let Some(rect) = layout.button {
            out.push_str(&format!("button pick-done {rect}{}\n", if layout.button_off { " off" } else { "" }));
        }
        out
    }
}

/// Where a row's words go: what goes on there and what stands at its end
/// from the right, then its name, and beside it, or under it in a row of
/// two lines, what there is room for.
struct Words {
    state: Option<Rect>,
    end: Option<Rect>,
    name: Rect,
    aside: Option<Rect>,
    /// Whether the name, or what is beside it, is not there whole.
    cut: bool,
}

impl Layout {
    fn words(&self, r: Rect, item: &Item<'_>) -> Words {
        let px = |n: f64| (n * self.scale).round() as i32;
        let wide = |style: Style, text: &str| (style.wide(text) * self.scale).ceil() as i32 + 1;
        let start = if matches!(item.face, Face::None) { 10. } else { self.fit.name };
        let (x, mut right) = (r.x + px(start), r.x + r.width - px(10.));
        let state = item.state.map(|_| Rect { x: right - px(15.), width: px(15.), ..r });
        if state.is_some() {
            right -= px(23.);
        }
        let end = (!item.end.is_empty()).then(|| {
            let width = wide(self.fit.end, &item.end).min((right - x) / 2);
            Rect { x: right - width, width, ..r }
        });
        if let Some(end) = end {
            right = end.x - px(12.);
        }
        let whole = wide(Style::Title, &visible(&item.name));
        if self.two(r) {
            let line = |from: f64| Rect { x, y: r.y + r.height / 2 + px(from), width: right - x, height: px(18.) };
            let (name, aside) = (line(-16.5), line(0.));
            let cut = whole > name.width || wide(self.aside(r), &item.aside) > aside.width;
            return Words { state, end, name, aside: Some(aside), cut };
        }
        let name = Rect { x, width: whole.min(right - x), ..r };
        let beside = name.x + name.width + px(self.fit.beside);
        let aside = (right - beside > px(30.)).then(|| Rect { x: beside, width: right - beside, ..r });
        let cut = whole > name.width || !item.aside.is_empty() && aside.is_none_or(|at| wide(self.fit.aside, &item.aside) > at.width);
        Words { state, end, name, aside, cut }
    }

    /// The whole of what the row under a pixel is about, where the row has
    /// no room for it: its name, and under it what is beside it.
    pub fn whole<'a>(&self, x: f64, y: f64, item: impl Fn(usize) -> Item<'a>) -> Option<String> {
        let (at, r) = *self.rows.iter().find(|(at, r)| r.contains(x, y) && !self.heads.contains(at))?;
        let item = item(at);
        self.words(r, &item).cut.then(|| match (visible(&item.name), &item.aside) {
            (name, aside) if aside.is_empty() => name,
            (name, aside) => format!("{name}\n{aside}"),
        })
    }

    pub fn with_heads(mut self, heads: Vec<usize>) -> Self {
        self.heads = heads;
        self
    }

    /// Whether the row in `r` has two lines.
    fn two(&self, r: Rect) -> bool {
        r.height > (ROW * self.scale).round() as i32
    }

    /// The type of what is beside the name of the row in `r`, or under it.
    fn aside(&self, r: Rect) -> Style {
        if self.two(r) { Style::Message } else { self.fit.aside }
    }

    /// With no row found, the window's one empty state with `icon` in
    /// place of the line that says so: the list three rows high for it,
    /// where the card has room for them.
    pub fn with_empty(mut self, icon: Icon) -> Self {
        if self.rows.is_empty() && self.tallest >= 3 {
            let grow = (ROW * 2. * self.scale).round() as i32;
            self.list.height += grow;
            self.card.height += grow;
            if let Some(button) = &mut self.button {
                button.y += grow;
            }
            self.empty = Some(Nothing::State(icon));
        }
        self
    }

    /// With no row found, `sentences` under the one that says so: the list
    /// as high as they are, down to the edge of a window `high` pixels high.
    pub fn with_told(mut self, says: &str, sentences: &[String], high: usize) -> Self {
        let px = |n: f64| (n * self.scale).round() as i32;
        let room = Rect { height: high as i32 - px(8.) - px(PAD) - self.list.y, ..self.list };
        if self.rows.is_empty() && let Some(told) = super::look::told_at(room, says, sentences, self.scale) {
            self.card.height += told.high - self.list.height;
            self.list.height = told.high;
            self.empty = Some(Nothing::Told(told));
        }
        self
    }

    /// Its button drawn as one that cannot be pressed, where `off`.
    pub fn with_button_off(mut self, off: bool) -> Self {
        self.button_off = off;
        self
    }

    /// Where the card ends with the longest list it usually has.
    pub fn deepest(&self) -> i32 {
        self.deepest
    }

    /// The room under the field its owner draws in: none unless it was laid
    /// out with a band.
    pub fn band(&self) -> Rect {
        self.band
    }

    /// Where the name of the row that lies in `row` is, after its face.
    pub fn name(&self, row: Rect, item: &Item<'_>) -> Rect {
        self.words(row, item).name
    }

    /// The least row at the list's top that has row `at` in sight, whole.
    fn least_top(&self, at: usize) -> usize {
        match &self.tops {
            Some(tops) => {
                let end = tops[(at + 1).min(self.count)];
                tops.partition_point(|&top| end - top > self.list.height).min(at)
            }
            None => (at + 1).saturating_sub(self.room),
        }
    }

    /// The row at the top once the list is scrolled to its end.
    fn last_top(&self) -> usize {
        self.count.checked_sub(1).map_or(0, |last| self.least_top(last))
    }

    pub fn row_at(&self, x: f64, y: f64) -> Option<usize> {
        self.rows.iter().find(|(_, rect)| rect.contains(x, y)).map(|&(at, _)| at)
    }

    pub fn rect(&self, at: usize) -> Option<Rect> {
        self.rows.iter().find(|(row, _)| *row == at).map(|&(_, rect)| rect)
    }

    /// The nearest row that can be chosen, onward or back, or the other way
    /// at an end.
    fn settle(&self, at: usize, onward: bool) -> usize {
        let free = |at: &usize| !self.heads.contains(at);
        let (mut after, mut before) = (at..self.count, (0..=at).rev());
        let found = if onward { after.find(free).or_else(|| before.find(free)) } else { before.find(free).or_else(|| after.find(free)) };
        found.unwrap_or(at)
    }

    fn text(&self) -> Rect {
        let px = |n: f64| (n * self.scale).round() as i32;
        Rect { x: self.card.x + px(self.fit.words), width: self.card.width - px(self.fit.words + 18.), ..self.field }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_card_hangs_from_its_button_as_a_menu_does_and_stays_in_the_window() {
        let plus = Rect { x: 775, y: 24, width: 56, height: 56 };
        // Its left edge at the button's, just under it.
        let card = place_under((2560, 1600), 2., 600, plus);
        assert_eq!((card.x, card.y, card.width, card.height), (775, 92, 1240, 600));
        // Moved left only as far as the right edge makes it.
        let right = place_under((1800, 1600), 2., 600, plus);
        assert_eq!(right.x + right.width, 1800 - 24);
        // Never over an edge, nor below the window.
        let narrow = place_under((900, 500), 2., 2000, plus);
        assert!(narrow.x >= 16 && narrow.x + narrow.width <= 900 - 16 && narrow.y + narrow.height <= 500, "{narrow:?}");
    }

    #[test]
    fn a_list_stays_in_the_window_and_keeps_the_chosen_row_in_sight() {
        for scale in [1., 1.5, 2.] {
            for (w, h) in [(320., 220.), (560., 380.), (1280., 800.)] {
                let size = ((w * scale) as usize, (h * scale) as usize);
                let mut picker = Picker::default();
                for to in [0, 7, 39, 12, 0] {
                    let layout = picker.lay_out(size, scale, (40, 40), Some("Open"));
                    picker.go(to, &layout);
                    let layout = picker.lay_out(size, scale, (40, 40), Some("Open"));
                    let card = layout.card;
                    assert!(card.x >= 0 && card.x + card.width <= size.0 as i32, "{w}x{h}");
                    assert!(card.y >= 0 && card.y + card.height <= size.1 as i32, "{w}x{h}");
                    assert!(layout.rows.iter().any(|&(at, _)| at == to), "{to} at {w}x{h}");
                    let button = layout.button.unwrap();
                    assert!(layout.rows.iter().all(|(_, row)| row.y + row.height <= button.y), "{w}x{h}");
                }
            }
        }
    }

    #[test]
    fn headings_are_passed_over_in_both_directions() {
        let mut picker = Picker::default();
        let lay = |picker: &Picker| picker.lay_out((1280, 800), 1., (12, 12), None).with_heads(vec![0, 4, 9]);
        assert_eq!(picker.chosen(&lay(&picker)), Some(1));
        picker.step(2, &lay(&picker));
        assert_eq!(picker.chosen(&lay(&picker)), Some(3));
        picker.step(1, &lay(&picker));
        assert_eq!(picker.chosen(&lay(&picker)), Some(5));
        picker.step(-1, &lay(&picker));
        assert_eq!(picker.chosen(&lay(&picker)), Some(3));
        picker.step(100, &lay(&picker));
        assert_eq!(picker.chosen(&lay(&picker)), Some(11));
        picker.step(-100, &lay(&picker));
        assert_eq!(picker.chosen(&lay(&picker)), Some(1), "never the heading above it");
    }

    #[test]
    fn a_card_is_as_tall_as_its_rows_and_its_top_stays_where_it_is() {
        for scale in [1., 2.] {
            for (w, h) in [(560., 380.), (1280., 800.)] {
                let size = ((w * scale) as usize, (h * scale) as usize);
                let px = |n: f64| (n * scale).round() as i32;
                let picker = Picker::default();
                let card = |found: usize, all: usize, button: Option<&str>| picker.lay_out(size, scale, (found, all), button).card;
                let (none, two, many) = (card(0, usize::MAX, None), card(2, usize::MAX, None), card(40, usize::MAX, None));
                // The field and the one line that says there is nothing.
                assert_eq!(none.height, px(FIELD) + 2 * px(PAD) + px(ROW), "{w}x{h}");
                assert_eq!(two.height, px(FIELD) + 2 * px(PAD) + 2 * px(ROW), "{w}x{h}");
                // Never taller than all that fit, as it was.
                let room = ((size.1 as i32 - 2 * px(8.) - px(FIELD) - 2 * px(PAD)) / px(ROW)).clamp(1, ROWS as i32);
                assert_eq!(many.height, px(FIELD) + 2 * px(PAD) + room * px(ROW), "{w}x{h}");
                assert!(none.y == many.y && two.y == many.y, "{w}x{h}: {none} {two} {many}");
                // A foot goes with it; a list of a few is never as tall as
                // more of them.
                let (one, five) = (card(1, 5, Some("Open")), card(5, 5, Some("Open")));
                assert_eq!((one.y, one.height), (five.y, five.height - 4 * px(ROW)), "{w}x{h}");
                assert_eq!(card(9, 5, None).height, card(5, 5, None).height, "{w}x{h}");
            }
        }
        // Hung from a button, its top is under the button whatever its rows.
        let picker = Picker { under: Some(Rect { x: 775, y: 24, width: 56, height: 56 }), ..Picker::default() };
        let (none, many) = (picker.lay_out((2560, 1600), 2., (0, 40), None).card, picker.lay_out((2560, 1600), 2., (40, 40), None).card);
        assert!(none.y == many.y && none.height < many.height, "{none} {many}");
    }

    #[test]
    fn a_band_under_the_field_lowers_the_rows_by_its_height_and_the_top_stays() {
        for scale in [1., 2.] {
            let px = |n: f64| (n * scale).round() as i32;
            let size = ((1280. * scale) as usize, (800. * scale) as usize);
            let picker = Picker::default();
            let (plain, banded) = (picker.lay_out(size, scale, (3, usize::MAX), None), picker.lay_out_tabbed(size, scale, &[High::Row; 3], 40., 0));
            assert_eq!(plain.band().height, 0);
            let band = banded.band();
            // Right under the field, as wide as the card.
            assert_eq!((band.x, band.y, band.width, band.height), (banded.card.x, banded.card.y + px(FIELD), banded.card.width, px(40.)));
            assert_eq!(banded.rows[0].1.y - banded.card.y, plain.rows[0].1.y - plain.card.y + px(40.));
            assert_eq!(banded.card.height, plain.card.height + px(40.));
            // Fewer rows found: the top stays where it was.
            assert_eq!(picker.lay_out_tabbed(size, scale, &[], 40., 0).card.y, banded.card.y);
        }
    }

    #[test]
    fn under_tabs_the_names_of_groups_are_low_and_every_row_can_be_gone_to_whole() {
        let (count, heads) = (60, [0, 3, 9, 10, 31, 58]);
        // Those under the last but one have two lines.
        let rows: Vec<High> = (0..count).map(|at| if heads.contains(&at) { High::Head } else if (31..58).contains(&at) { High::Two } else { High::Row }).collect();
        for scale in [1., 1.5, 2.] {
            for (w, h) in [(320., 200.), (560., 380.), (1280., 800.), (2560., 1400.)] {
                let size = ((w * scale) as usize, (h * scale) as usize);
                let px = |n: f64| (n * scale).round() as i32;
                let mut picker = Picker::default();
                let first = picker.lay_out_tabbed(size, scale, &rows, 40., 0);
                // As many rows as any list has, the names over them besides
                // where the window has room; never a name with none of its
                // rows in sight.
                let shown = first.rows.iter().filter(|(at, _)| !heads.contains(at)).count();
                assert!((1..=ROWS).contains(&shown) && (h < 800. || shown == ROWS), "{shown} at {w}x{h}");
                assert!(!heads.contains(&first.rows.last().unwrap().0), "{w}x{h}");
                assert!(first.card.y + first.card.height <= size.1 as i32, "{w}x{h}: {}", first.card);
                // Down to the end a row at a time, then back up.
                for by in std::iter::repeat_n(1, count).chain(std::iter::repeat_n(-1, count)) {
                    let layout = picker.lay_out_tabbed(size, scale, &rows, 40., 0);
                    picker.step(by, &layout);
                    let layout = picker.lay_out_tabbed(size, scale, &rows, 40., 0);
                    // The card stays as it is while its rows go by.
                    assert_eq!((layout.card.y, layout.card.height), (first.card.y, first.card.height), "{w}x{h}");
                    let at = picker.chosen(&layout).unwrap();
                    let row = layout.rect(at).unwrap_or_else(|| panic!("{at} at {w}x{h}"));
                    assert!(row.y >= layout.list.y && row.y + row.height <= layout.list.y + layout.list.height, "{at} at {w}x{h}");
                    // What a row belongs to comes into view with it.
                    if heads.contains(&(at - 1)) && layout.rows.len() > 1 {
                        assert!(layout.rect(at - 1).is_some(), "the name over {at} at {w}x{h}");
                    }
                    for pair in layout.rows.windows(2) {
                        assert_eq!(pair[0].1.y + pair[0].1.height, pair[1].1.y);
                    }
                    for (at, rect) in &layout.rows {
                        assert_eq!(rect.height, px(match rows[*at] { High::Head => 26., High::Row => ROW, High::Two => 46. }), "{at} at {w}x{h}");
                    }
                }
                assert_eq!(picker.chosen(&picker.lay_out_tabbed(size, scale, &rows, 40., 0)), Some(1), "back at the first");
                // Scrolled past its end, the last row is the last in sight.
                picker.top = 1000.;
                let layout = picker.lay_out_tabbed(size, scale, &rows, 40., 0);
                assert_eq!(layout.rows.last().unwrap().0, count - 1, "{w}x{h}");
            }
        }
    }

    #[test]
    fn a_row_of_two_lines_has_what_is_beside_a_name_under_it() {
        let long = "One that goes on and on, about how the clients come back at once and what is to be done about it, in the end, by all of them";
        let item = |_: usize| Item { face: Face::Icon(Icon::Search), name: long.into(), aside: "You · Fix the flaky retry test".into(), end: "Running".into(), ink: None, state: None };
        for scale in [1., 1.5, 2.] {
            let px = |n: f64| (n * scale).round() as i32;
            let layout = Picker::default().lay_out_tabbed(((560. * scale) as usize, (800. * scale) as usize), scale, &[High::Row, High::Two], 40., 0);
            let r = layout.rect(1).unwrap();
            let words = layout.words(r, &item(1));
            let (name, aside, end) = (words.name, words.aside.unwrap(), words.end.unwrap());
            // One under the other, within the row and beside what stands at
            // its end, which is in its middle.
            assert_eq!((name.x, name.width), (aside.x, aside.width));
            assert!(r.y < name.y && name.y + name.height <= aside.y + px(2.) && aside.y + aside.height < r.y + r.height, "{name} {aside} in {r}");
            assert!(name.x + name.width < end.x && (end.y, end.height) == (r.y, r.height));
            assert_eq!(layout.whole(f64::from(r.x + 40), f64::from(r.y + 4), item), Some(format!("{long}\nYou · Fix the flaky retry test")));
            // In a row of one line it stands beside it, where it fits.
            assert!(layout.words(layout.rect(0).unwrap(), &item(0)).aside.is_none());
        }
    }

    #[test]
    fn a_row_with_no_room_for_its_words_says_them_whole_in_its_tip() {
        let long = "AbstractSingletonTelescopeCalibrationProxyFactoryBeanConfigurationTest.java";
        let folder = "packages/observatory-telescope-tracking-service/src/main/java/com/example/observatory/telescope/tracking/calibration/internal";
        let rows = [("Files", ""), ("idle.rs", "src/render"), (long, ""), ("idle.rs", folder), (long, folder)];
        let item = |at: usize| Item { face: Face::None, name: rows[at].0.into(), aside: rows[at].1.into(), end: "2h".into(), ink: None, state: None };
        for scale in [1., 2.] {
            let picker = Picker::default();
            let told = |width: f64| {
                let layout = picker.lay_out_tabbed(((width * scale) as usize, (800. * scale) as usize), scale, &[High::Head, High::Row, High::Row, High::Row, High::Row], 40., 0);
                let tips: Vec<Option<String>> = layout.rows.iter().map(|(_, r)| layout.whole(f64::from(r.x + 40), f64::from(r.y + 4), item)).collect();
                tips
            };
            // The name of a group has none; what fits says no more.
            assert_eq!(told(1280.), [None, None, None, Some(format!("idle.rs\n{folder}")), Some(format!("{long}\n{folder}"))]);
            assert_eq!(told(420.)[1..3], [None, Some(long.to_owned())]);
        }
    }

    #[test]
    fn the_first_row_under_its_name_is_gone_to_where_only_one_row_fits() {
        let mut picker = Picker::default();
        let lay = |picker: &Picker| picker.lay_out((320, 120), 1., (12, 12), None).with_heads(vec![0, 4, 9]);
        assert_eq!(lay(&picker).room, 1);
        for wanted in [2, 3, 5, 6] {
            picker.step(1, &lay(&picker));
            let layout = lay(&picker);
            assert_eq!(picker.chosen(&layout), Some(wanted));
            assert!(layout.rect(wanted).is_some(), "{wanted}");
        }
    }

    #[test]
    fn fewer_rows_than_before_never_leave_the_list_empty() {
        let mut picker = Picker::on(39);
        let layout = picker.lay_out((1280, 800), 1., (40, 40), None);
        assert!(layout.rows.iter().any(|&(at, _)| at == 39));
        let layout = picker.lay_out((1280, 800), 1., (2, 40), None);
        assert_eq!(layout.rows.iter().map(|&(at, _)| at).collect::<Vec<_>>(), [0, 1]);
        picker.reset();
        assert_eq!(picker.lay_out((1280, 800), 1., (40, 40), None).rows[0].0, 0);
    }
}
