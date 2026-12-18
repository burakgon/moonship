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
    theme::{Rgb, Theme},
};
use desktop::window::{self, Event, KeyKind, MouseKind, Pointer, View, modifiers};
use std::borrow::Cow;

/// Sizes, in points.
pub const WIDTH: f64 = 620.;
const FIELD: f64 = 54.;
const ROW: f64 = 36.;
const PAD: f64 = 8.;
pub const FOOT: f64 = 46.;
const ROWS: usize = 10;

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

/// What lies behind a card: the window, a little out of reach.
pub fn behind(size: (usize, usize), theme: &Theme, marks: &mut Vec<Mark<'_>>) {
    let color = if theme.is_dark() { [0, 0, 0, 0x4d] } else { [0x1a, 0x26, 0x40, 0x22] };
    marks.push(card::filled(Rect { x: 0, y: 0, width: size.0 as i32, height: size.1 as i32 }, 0., 1., color));
}

/// What stands before a row's name.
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
    list: Rect,
    rows: Vec<(usize, Rect)>,
    /// The rows that only say what the ones under them are.
    heads: Vec<usize>,
    button: Option<Rect>,
    /// How many rows there are, and fit.
    count: usize,
    room: usize,
    /// Where a line under the rows goes that cannot be chosen.
    line: Option<Rect>,
    scale: f64,
}

impl Picker {
    /// Starts on one of its rows: what holds now.
    pub fn on(at: usize) -> Self {
        Self { at, top: at.saturating_sub(2) as f64, ..Self::default() }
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
        let tallest = all.clamp(room.min(4), room);
        let tall = match self.under {
            Some(under) => place_under(size, scale, full + px(ROW) * tallest as i32, under),
            None => place(size, scale, full + px(ROW) * tallest as i32),
        };
        // As tall as the rows found, up to all of them that fit, and with
        // none the line that says so: its top stays where the tallest has
        // it, as something is typed, and only its foot moves. No half rows.
        let most = count.clamp(1, tallest);
        let card = Rect { height: (full + px(ROW) * most as i32).min(tall.height), ..tall };
        let field = Rect { height: px(FIELD), ..card };
        let list = Rect { x: card.x + px(PAD), y: field.y + field.height + px(PAD), width: card.width - 2 * px(PAD), height: px(ROW) * most as i32 };
        let top = (self.top.clamp(0., count.saturating_sub(most) as f64)).round() as usize;
        let rows = (top..count.min(top + most))
            .map(|at| (at, Rect { y: list.y + (at - top) as i32 * px(ROW), height: px(ROW), ..list }))
            .collect();
        let button = button.map(|label| {
            let width = (Style::Heading.wide(label) * scale) as i32 + px(32.);
            Rect { x: card.x + card.width - px(12.) - width, y: card.y + card.height - px(12.) - px(30.), width, height: px(30.) }
        });
        Layout { card, field, list, rows, heads: vec![], button, count, room: most, line: None, scale }
    }

    fn go(&mut self, to: usize, layout: &Layout) {
        let to = to.min(layout.count.saturating_sub(1));
        self.at = if to < self.at { layout.settle(to, false) } else { layout.settle(to, true) };
        // The heading over the first of its rows comes into view with it.
        let first = if self.at > 0 && layout.heads.contains(&(self.at - 1)) { self.at - 1 } else { self.at };
        self.top = self.top.clamp((self.at + 1).saturating_sub(layout.room) as f64, first as f64);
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
        let text = Rect { x: layout.text().x, width: layout.text().width, ..layout.field };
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
                self.top = (self.top - rows).clamp(0., layout.count.saturating_sub(layout.room) as f64);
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
        card::frame(layout.card, layout.scale, theme, marks);
        let mut p = Paint { marks, scale: layout.scale };
        let lead = Rect { x: layout.card.x + p.px(18.), width: p.px(18.), ..layout.field };
        p.sized(lead, Icon::Search, 16., c.secondary);
        let caret = self.text.paint_in(Style::Task, &mut p, theme, layout.text(), true, hint).unwrap_or(layout.field);
        let rule = p.px(0.5).max(1);
        p.fill(Rect { y: layout.field.y + layout.field.height - rule, height: rule, ..layout.field }, 0., c.rule);
        let chosen = self.current(layout);
        for &(at, r) in &layout.rows {
            if layout.heads.contains(&at) {
                let low = Rect { x: r.x + p.px(10.), y: r.y + p.px(10.), height: r.height - p.px(10.), width: r.width - p.px(20.) };
                p.text(low, &item(at).name, Style::Section, Align::Start, c.tertiary);
                continue;
            }
            if at == chosen {
                p.fill(r, 9., c.focus_on_card());
            } else if self.hover == Some(at) {
                p.fill(r, 9., c.hover);
            }
            let item = item(at);
            let lead = Rect { x: r.x + p.px(8.), width: p.px(20.), ..r };
            match &item.face {
                Face::Icon(icon) => p.icon(lead, *icon, if at == chosen { c.label } else { c.secondary }),
                Face::Tile(letters, hue) => {
                    let (ink, under) = theme.hue(*hue);
                    let tile = Rect { y: r.y + (r.height - lead.width) / 2, height: lead.width, ..lead };
                    p.fill(tile, 6., under);
                    p.text(tile, letters, Style::Chip, Align::Center, ink);
                }
                Face::None => {}
            }
            let x = if matches!(item.face, Face::None) { 10. } else { 38. };
            let (mut x, mut end) = (r.x + p.px(x), r.x + r.width - p.px(10.));
            if let Some((icon, ink)) = item.state {
                p.sized(Rect { x: end - p.px(15.), width: p.px(15.), ..r }, icon, 15., ink);
                end -= p.px(23.);
            }
            let wide = |style: Style, text: &str| (style.wide(text) * layout.scale).ceil() as i32 + 1;
            if !item.end.is_empty() {
                let width = wide(Style::Message, &item.end).min((end - x) / 2);
                p.text(Rect { x: end - width, width, ..r }, &item.end, Style::Message, Align::End, item.ink.unwrap_or(c.secondary));
                end -= width + p.px(12.);
            }
            let name = visible(&item.name);
            let width = wide(Style::Title, &name).min(end - x);
            p.text(Rect { x, width, ..r }, &name, Style::Title, Align::Start, c.label);
            x += width + p.px(8.);
            if end - x > p.px(30.) {
                p.text(Rect { x, width: end - x, ..r }, &item.aside, Style::Note, Align::Start, c.secondary);
            }
        }
        if layout.count > layout.room {
            let track = layout.list;
            let height = (track.height * layout.room as i32 / layout.count as i32).max(p.px(24.));
            let most = layout.count.saturating_sub(layout.room) as f64;
            let y = track.y + ((track.height - height) as f64 * (self.top / most).clamp(0., 1.)) as i32;
            p.fill(Rect { x: layout.card.x + layout.card.width - p.px(6.), y, width: p.px(3.), height }, 1.5, tint(c.secondary, 0x6e));
        }
        if layout.rows.is_empty() {
            let row = Rect { height: p.px(ROW), ..layout.list };
            p.text(row, note, Style::Title, Align::Center, c.secondary);
        }
        if let (Some(r), Some(label)) = (layout.button, button) {
            let x = layout.card.x + p.px(18.);
            if !layout.rows.is_empty() {
                p.text(Rect { x, width: r.x - x - p.px(10.), ..r }, note, Style::Note, Align::Start, c.secondary);
            }
            p.fill(r, 9., tint(c.label, if self.over_button { 0xdd } else { 0xff }));
            p.text(r, label, Style::Heading, Align::Center, c.card);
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
            out.push_str(&format!("button pick-done {rect}\n"));
        }
        out
    }
}

impl Layout {
    /// The same, with the room at its foot kept and no button there: the
    /// card draws its own foot.
    pub fn without_button(mut self) -> Self {
        self.button = None;
        self
    }

    /// The same, laid out for one row more than there are, with that last
    /// row's place given to a line that cannot be chosen; none where not
    /// every row is in sight with it.
    pub fn with_line(mut self) -> Option<Self> {
        if self.rows.len() != self.count {
            return None;
        }
        let (_, line) = self.rows.pop()?;
        self.count -= 1;
        self.room -= 1;
        self.list.height -= line.height;
        self.line = Some(line);
        Some(self)
    }

    pub fn line(&self) -> Option<Rect> {
        self.line
    }

    pub fn with_heads(mut self, heads: Vec<usize>) -> Self {
        self.heads = heads;
        self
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
        Rect { x: self.card.x + px(46.), width: self.card.width - px(64.), ..self.field }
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
    fn a_line_under_the_rows_takes_the_place_of_one_more_and_cannot_be_chosen() {
        let picker = Picker::default();
        let layout = picker.lay_out((1280, 800), 1., (3, 3), None).with_line().unwrap();
        let (last, line) = (layout.rect(1).unwrap(), layout.line().unwrap());
        assert_eq!((layout.count, layout.rows.len()), (2, 2));
        assert_eq!(line, Rect { y: last.y + last.height, ..last });
        assert_eq!(layout.row_at(f64::from(line.x + 4), f64::from(line.y + 4)), None);
        assert_eq!(picker.chosen(&layout), Some(0));
        // Where not every row is in sight with it, there is none.
        assert!(picker.lay_out((1280, 160), 1., (3, 3), None).with_line().is_none());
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
