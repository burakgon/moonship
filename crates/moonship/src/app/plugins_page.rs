//! Plugins, a section of Settings (ADR-0081): a Plugin added by its address
//! once the person read what it offers and allowed it, and every Plugin of
//! this computer with its switch, Update and Remove. The page shows and says
//! what is pressed; the window does it.
use super::{
    card::Paint,
    glyphs::Style,
    look::{self, Kind as Face, State as Now},
    page,
    renderer::{Align, Mark},
    settings_screen::Place,
    sidebar::Rect,
    text_field::{TextField, visible},
    theme::Theme,
};
use crate::plugins::{Here, Shown};
use desktop::window::{self, Event, Key, KeyKind, MouseKind, Pointer, View, modifiers};
use std::fmt::Write as _;

/// Sizes, in points, as on the page Updates.
const COLUMN: f64 = 720.;
const TOP: f64 = 18.;
const CAPTION: f64 = 24.;
const UNDER_CAPTION: f64 = 4.;
const BETWEEN: f64 = 18.;
const ENTRY: f64 = 48.;
const LINE: f64 = 17.;
const PAD: f64 = 12.;
const BUTTON: f64 = 26.;
const FIELD: f64 = 28.;

/// What can be pressed, or typed in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Spot {
    Source,
    Look,
    Allow,
    Cancel,
    Switch(String),
    Update(String),
    Remove(String),
}

impl Spot {
    /// As the seam names it, after `button plugins-`.
    fn word(&self) -> String {
        match self {
            Spot::Source => "source".into(),
            Spot::Look => "look".into(),
            Spot::Allow => "allow".into(),
            Spot::Cancel => "cancel".into(),
            Spot::Switch(id) => format!("switch {id}"),
            Spot::Update(id) => format!("update {id}"),
            Spot::Remove(id) => format!("remove {id}"),
        }
    }
}

/// What the window does after an event.
#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Stay,
    Close,
    /// What the address typed offers is fetched.
    Look(String),
    Allow(Shown),
    Turn(String, bool),
    Update(String),
    Remove(String),
}

struct Layout {
    head: page::HeadLaid,
    view: Rect,
    full: i32,
    captions: Vec<(&'static str, Rect)>,
    boxes: Vec<Rect>,
    field: Rect,
    says: Option<Rect>,
    offer: Vec<(String, Rect)>,
    rows: Vec<(usize, Rect)>,
    buttons: Vec<(Spot, &'static str, Face, Rect)>,
}

impl Layout {
    fn spots(&self) -> Vec<(Spot, Rect)> {
        std::iter::once((Spot::Source, self.field)).chain(self.buttons.iter().map(|(spot, _, _, r)| (spot.clone(), *r))).collect()
    }

    fn at(&self, x: f64, y: f64) -> Option<Spot> {
        if !self.view.contains(x, y) {
            return None;
        }
        self.spots().into_iter().find(|(_, r)| r.contains(x, y)).map(|(spot, _)| spot)
    }

    fn room(&self) -> i32 {
        (self.full - self.view.height).max(0)
    }
}

#[derive(Default)]
pub struct PluginsPage {
    /// Where Settings shows it.
    pub inside: Option<Place>,
    plugins: Vec<Here>,
    source: TextField,
    offered: Option<Shown>,
    /// What came of the last thing pressed, and whether it was refused.
    says: Option<(String, bool)>,
    /// Something pressed is not answered yet.
    waits: bool,
    top: f64,
    focus: Option<Spot>,
    hover: Option<Spot>,
    held: Option<Spot>,
}

impl PluginsPage {
    /// Takes the Plugins of this computer: whether that is news.
    pub fn take(&mut self, plugins: Vec<Here>) -> bool {
        if self.plugins == plugins {
            return false;
        }
        self.plugins = plugins;
        true
    }

    /// What a Plugin offers, to be allowed or not.
    pub fn offered(&mut self, shown: Shown) {
        (self.offered, self.says, self.waits) = (Some(shown), None, false);
    }

    /// What came of what was pressed.
    pub fn told(&mut self, words: String, refused: bool) {
        if !refused {
            self.offered = None;
        }
        (self.says, self.waits) = (Some((words, refused)), false);
    }

    /// Whether the address field has the keys.
    pub fn typing(&self) -> bool {
        self.focus == Some(Spot::Source)
    }

    fn state(&self) -> String {
        match self.plugins.len() {
            0 => "No plugins".into(),
            1 => "1 plugin".into(),
            n => format!("{n} plugins"),
        }
    }

    fn off(&self, spot: &Spot) -> bool {
        self.waits && *spot != Spot::Source && *spot != Spot::Cancel || *spot == Spot::Look && self.source.value.trim().is_empty()
    }

    fn lay_out(&self, size: (usize, usize), scale_: f64) -> Layout {
        let px = |n: f64| (n * scale_).round() as i32;
        let area = self.inside.map_or(Rect { x: 0, y: 0, width: size.0 as i32, height: size.1 as i32 }, |place| place.area);
        let state = self.state();
        let bits = [page::Bit::new(&state)];
        let head = page::head_at(self.inside.map_or(Rect { height: px(46.), ..area }, |place| place.head_rect(scale_)), &page::Head { state: &bits, ..page::Head::default() }, scale_);
        let top = area.y + self.inside.map_or(px(46.), |place| place.head) + px(1.).max(1);
        let view = Rect { y: top, height: (area.y + area.height - top).max(0), ..area };
        let column = (view.width - px(if view.width < px(480.) { 24. } else { 44. })).min(px(COLUMN)).max(0);
        let cx = view.x + (view.width - column) / 2;
        let from = view.y - px(self.top);
        let mut y = from + px(TOP);
        let mut laid = Layout { head, view, full: 0, captions: Vec::new(), boxes: Vec::new(), field: Rect::default(), says: None, offer: Vec::new(), rows: Vec::new(), buttons: Vec::new() };
        let right = cx + column - px(PAD);
        // Adding one: its address, and what it offers once looked at.
        laid.captions.push(("Add a Plugin", Rect { x: cx + px(2.), y, width: column - px(2.), height: px(CAPTION) }));
        y += px(CAPTION + UNDER_CAPTION);
        let begins = y;
        y += px(PAD);
        let look = look::button_wide("Look", false, scale_);
        laid.field = Rect { x: cx + px(PAD), y, width: (right - look - px(8.) - cx - px(PAD)).max(0), height: px(FIELD) };
        laid.buttons.push((Spot::Look, "Look", Face::Plain, Rect { x: right - look, y: y + (px(FIELD) - px(BUTTON)) / 2, width: look, height: px(BUTTON) }));
        y += px(FIELD) + px(8.);
        if self.says.is_some() || self.waits {
            laid.says = Some(Rect { x: cx + px(PAD), y, width: column - 2 * px(PAD), height: px(LINE) });
            y += px(LINE) + px(4.);
        }
        if let Some(shown) = &self.offered {
            y += px(4.);
            for line in &shown.lines {
                laid.offer.push((line.clone(), Rect { x: cx + px(PAD), y, width: column - 2 * px(PAD), height: px(LINE) }));
                y += px(LINE);
            }
            y += px(8.);
            let mut x = cx + px(PAD);
            for (spot, words, face) in [(Spot::Allow, "Allow", Face::Primary), (Spot::Cancel, "Cancel", Face::Plain)] {
                let w = look::button_wide(words, false, scale_);
                laid.buttons.push((spot, words, face, Rect { x, y, width: w, height: px(BUTTON) }));
                x += w + px(6.);
            }
            y += px(BUTTON) + px(4.);
        }
        y += px(PAD) - px(8.);
        laid.boxes.push(Rect { x: cx, y: begins, width: column, height: y - begins });
        y += px(BETWEEN);
        // The Plugins here.
        laid.captions.push(("On This Computer", Rect { x: cx + px(2.), y, width: column - px(2.), height: px(CAPTION) }));
        y += px(CAPTION + UNDER_CAPTION);
        let begins = y;
        if self.plugins.is_empty() {
            y += px(40.);
        }
        for (at, plugin) in self.plugins.iter().enumerate() {
            let r = Rect { x: cx, y, width: column, height: px(ENTRY) };
            let mid = y + r.height / 2;
            let switch = look::switch_at(right, mid, scale_);
            laid.buttons.push((Spot::Switch(plugin.id.clone()), "", Face::Quiet, Rect { x: switch.x - px(4.), y: switch.y - px(4.), width: switch.width + px(8.), height: switch.height + px(8.) }));
            let mut bx = switch.x - px(12.);
            for (spot, words) in [(Spot::Remove(plugin.id.clone()), "Remove"), (Spot::Update(plugin.id.clone()), "Update")] {
                let w = look::button_wide(words, false, scale_);
                bx -= w;
                laid.buttons.push((spot, words, Face::Plain, Rect { x: bx, y: mid - px(BUTTON) / 2, width: w, height: px(BUTTON) }));
                bx -= px(6.);
            }
            laid.rows.push((at, Rect { width: bx - cx, ..r }));
            y += r.height;
        }
        laid.boxes.push(Rect { x: cx, y: begins, width: column, height: y - begins });
        y += px(BETWEEN);
        laid.full = y - from;
        laid
    }

    pub fn input(&mut self, view: View, event: &Event, size: (usize, usize), scale_: f64) -> Outcome {
        let layout = self.lay_out(size, scale_);
        match event {
            Event::Key(key) if key.kind == Some(KeyKind::Down) => self.key(view, key, &layout, scale_),
            Event::Text(text) | Event::Paste(text) if self.typing() => {
                self.source.clear_composing();
                self.source.insert(text, matches!(event, Event::Paste(_)));
                Outcome::Stay
            }
            Event::Marked { text, selected } if self.typing() => {
                self.source.composing.clone_from(text);
                self.source.composing_cursor = *selected;
                Outcome::Stay
            }
            Event::Scroll(scroll) if layout.view.contains(scroll.x, scroll.y) => {
                let by = if scroll.precise { scroll.dy / scale_ } else { scroll.dy * ENTRY };
                self.top = (self.top - by).clamp(0., f64::from(layout.room()) / scale_);
                Outcome::Stay
            }
            Event::Left => {
                (self.hover, self.held) = (None, None);
                Outcome::Stay
            }
            Event::Mouse(mouse) => {
                let spot = layout.at(mouse.x, mouse.y);
                match mouse.kind {
                    MouseKind::Moved => {
                        window::set_pointer(match spot {
                            Some(Spot::Source) => Pointer::Text,
                            Some(_) => Pointer::Link,
                            None => Pointer::Arrow,
                        });
                        self.hover = spot;
                        Outcome::Stay
                    }
                    MouseKind::Down if layout.head.unseen(mouse.x, mouse.y) => Outcome::Stay,
                    MouseKind::Down if mouse.button == 0 && spot == Some(Spot::Source) => {
                        self.focus = Some(Spot::Source);
                        self.source.locate_in(Style::Entry, mouse.x, text_rect(layout.field, scale_), scale_, mouse.modifiers & modifiers::SHIFT != 0, mouse.clicks);
                        Outcome::Stay
                    }
                    MouseKind::Down if mouse.button == 0 && !mouse.second() => {
                        (self.focus, self.held) = (None, spot);
                        Outcome::Stay
                    }
                    MouseKind::Up if mouse.button == 0 => match self.held.take().filter(|held| Some(held) == spot.as_ref()) {
                        Some(held) => self.press(held),
                        None => Outcome::Stay,
                    },
                    _ => Outcome::Stay,
                }
            }
            _ => Outcome::Stay,
        }
    }

    fn key(&mut self, view: View, key: &Key, layout: &Layout, scale_: f64) -> Outcome {
        self.held = None;
        if self.typing() && !key.composing {
            match key.code {
                0x35 => self.focus = None,
                0x24 | 0x4c if !key.repeat => return self.press(Spot::Look),
                0x30 => self.step(layout, key.modifiers & modifiers::SHIFT != 0),
                _ => drop(self.source.edit_key(view, key)),
            }
            return Outcome::Stay;
        }
        if self.typing() {
            self.source.edit_key(view, key);
            return Outcome::Stay;
        }
        match key.code {
            0x35 if !key.repeat => return Outcome::Close,
            0x30 => self.step(layout, key.modifiers & modifiers::SHIFT != 0),
            0x24 | 0x4c | 0x31 if !key.repeat => {
                if let Some(spot) = self.focus.clone() {
                    return self.press(spot);
                }
            }
            0x7e => self.top = (self.top - ENTRY).max(0.),
            0x7d => self.top = (self.top + ENTRY).min(f64::from(layout.room()) / scale_),
            _ => {}
        }
        Outcome::Stay
    }

    /// Tab and Shift-Tab, round what can be pressed.
    fn step(&mut self, layout: &Layout, back: bool) {
        let order: Vec<Spot> = layout.spots().into_iter().map(|(spot, _)| spot).filter(|spot| !self.off(spot)).collect();
        if order.is_empty() {
            return;
        }
        let at = self.focus.as_ref().and_then(|focus| order.iter().position(|spot| spot == focus));
        let next = match (at, back) {
            (Some(at), false) => (at + 1) % order.len(),
            (Some(at), true) => (at + order.len() - 1) % order.len(),
            (None, false) => 0,
            (None, true) => order.len() - 1,
        };
        self.focus = Some(order[next].clone());
    }

    fn press(&mut self, spot: Spot) -> Outcome {
        if self.off(&spot) {
            return Outcome::Stay;
        }
        let outcome = match spot {
            Spot::Source => {
                self.focus = Some(Spot::Source);
                return Outcome::Stay;
            }
            Spot::Cancel => {
                (self.offered, self.says) = (None, None);
                return Outcome::Stay;
            }
            Spot::Look => {
                self.offered = None;
                Outcome::Look(self.source.value.trim().to_owned())
            }
            Spot::Allow => match self.offered.clone() {
                Some(shown) => Outcome::Allow(shown),
                None => return Outcome::Stay,
            },
            Spot::Switch(id) => {
                let on = self.plugins.iter().any(|plugin| plugin.id == id && plugin.on);
                Outcome::Turn(id, !on)
            }
            Spot::Update(id) => {
                self.offered = None;
                Outcome::Update(id)
            }
            Spot::Remove(id) => Outcome::Remove(id),
        };
        (self.says, self.waits) = (None, true);
        outcome
    }

    /// What it says under the address.
    fn says_now(&self) -> Option<(&str, bool)> {
        if self.waits {
            return Some(("Working…", false));
        }
        self.says.as_ref().map(|(words, refused)| (words.as_str(), *refused))
    }

    fn row_line(plugin: &Here) -> String {
        let state = if plugin.changed { " · changed since it was allowed" } else { "" };
        format!("{}{state}", visible(&plugin.source))
    }

    /// Draws it; where the address field has the keys, where its caret is.
    pub fn draw(&self, size: (usize, usize), scale_: f64, theme: &Theme, marks: &mut Vec<Mark<'_>>) -> Option<Rect> {
        let layout = self.lay_out(size, scale_);
        let c = &theme.chrome;
        let mut p = Paint { marks, scale: scale_ };
        let state = self.state();
        let bits = [page::Bit::new(&state)];
        page::head(&mut p, &layout.head, &page::Head { state: &bits, ..page::Head::default() }, page::Lit::default(), theme, &mut |_, _, _| {});
        let hair = p.px(1.).max(1);
        p.fill(Rect { y: layout.view.y - hair, height: hair, ..layout.view }, 0., theme.edge());
        p.marks.push(Mark::Clip(Some(layout.view)));
        for (words, r) in &layout.captions {
            p.text(*r, words, Style::Caption, Align::Start, c.secondary);
        }
        for r in &layout.boxes {
            look::group(&mut p, *r, theme);
        }
        let focused = self.typing();
        look::field(&mut p, layout.field, Now::REST.focused(focused), theme);
        let caret = self.source.paint_in(Style::Entry, &mut p, theme, text_rect(layout.field, scale_), focused, "A Git address or a folder: git@github.com:someone/plugin.git");
        if let (Some(r), Some((words, refused))) = (layout.says, self.says_now()) {
            let ink = if refused { c.status[4] } else { c.secondary };
            p.text(r, &page::cut(Style::Message, words, r.width, scale_), Style::Message, Align::Start, ink);
        }
        for (at, (line, r)) in layout.offer.iter().enumerate() {
            let (style, ink) = if at == 0 { (Style::Quiet, c.label) } else { (Style::Message, c.secondary) };
            p.text(*r, &page::cut(style, &visible(line), r.width, scale_), style, Align::Start, ink);
        }
        if self.plugins.is_empty()
            && let Some(r) = layout.boxes.last()
        {
            p.text(Rect { x: r.x + p.px(PAD), width: r.width - p.px(2. * PAD), ..*r }, "No plugins yet. Add one by its address.", Style::Message, Align::Start, c.tertiary);
        }
        for (n, (at, r)) in layout.rows.iter().enumerate() {
            if n > 0 {
                look::row_rule(&mut p, r.x, r.y, layout.boxes.last().map_or(r.width, |b| b.width), theme);
            }
            let plugin = &self.plugins[*at];
            let x = r.x + p.px(PAD);
            let room = r.width - p.px(PAD) - p.px(8.);
            let y = r.y + (r.height - p.px(18.) - p.px(LINE)) / 2;
            let title = format!("{} {}", visible(&plugin.name), visible(&plugin.version));
            p.text(Rect { x, y, width: room, height: p.px(18.) }, &page::cut(Style::Quiet, &title, room, scale_), Style::Quiet, Align::Start, c.label);
            let ink = if plugin.changed { c.status[4] } else { c.secondary };
            p.text(Rect { x, y: y + p.px(18.), width: room, height: p.px(LINE) }, &page::cut(Style::Message, &Self::row_line(plugin), room, scale_), Style::Message, Align::Start, ink);
        }
        for (spot, words, face, r) in &layout.buttons {
            let state = Now { hover: self.hover.as_ref() == Some(spot), pressed: self.held.as_ref() == Some(spot), off: self.off(spot), focus: self.focus.as_ref() == Some(spot) };
            if let Spot::Switch(id) = spot {
                let on = self.plugins.iter().any(|plugin| plugin.id == *id && plugin.on);
                let pad = p.px(4.);
                look::switch(&mut p, Rect { x: r.x + pad, y: r.y + pad, width: r.width - 2 * pad, height: r.height - 2 * pad }, on, state, theme);
                continue;
            }
            look::button(&mut p, *r, words, None, *face, state, theme);
        }
        p.marks.push(Mark::Clip(None));
        caret.filter(|_| focused)
    }

    pub fn describe(&self, size: (usize, usize), scale_: f64) -> String {
        let layout = self.lay_out(size, scale_);
        let mut out = format!("plugins page {} {}\n", layout.view, self.state());
        let focus = if self.typing() { " focus" } else { "" };
        let _ = writeln!(out, "field plugins-source {}{focus} {}", layout.field, self.source.value);
        if let Some((words, refused)) = self.says_now() {
            let _ = writeln!(out, "plugins-says{} {words}", if refused { " refused" } else { "" });
        }
        for (line, _) in &layout.offer {
            let _ = writeln!(out, "plugins-offer {line}");
        }
        for (at, r) in &layout.rows {
            let plugin = &self.plugins[*at];
            let _ = writeln!(out, "plugins-row {} {r} {} {} | {}", plugin.id, plugin.name, plugin.version, Self::row_line(plugin));
        }
        for (spot, r) in layout.spots().into_iter().skip(1) {
            let words = match &spot {
                Spot::Switch(id) => if self.plugins.iter().any(|plugin| plugin.id == *id && plugin.on) { "on" } else { "off" },
                spot => layout.buttons.iter().find(|(other, ..)| other == spot).map_or("", |(_, words, ..)| words),
            };
            let off = if self.off(&spot) { " off" } else { "" };
            let focus = if self.focus.as_ref() == Some(&spot) { " focus" } else { "" };
            let _ = writeln!(out, "button plugins-{} {r}{off}{focus} | {words}", spot.word());
        }
        out
    }
}

fn text_rect(r: Rect, scale: f64) -> Rect {
    let pad = (10. * scale).round() as i32;
    Rect { x: r.x + pad, width: (r.width - 2 * pad).max(0), ..r }
}
