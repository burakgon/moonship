//! What each account of the computer in front has left, in a popover over
//! the bar at the window's bottom: a block for each with a reading, the one
//! of the chip pressed tinted, and a sentence for those left out.
use super::super::{
    card::Paint,
    connection::Connection,
    glyphs::Style,
    icons::Icon,
    new_tab::{self, Profile, Told},
    renderer::{Align, Mark},
    sidebar::Rect,
    text_field::visible,
    theme::Theme,
};
use super::limits;
use crate::app::{foot, marks};
use crate::usage::Problem;
use desktop::window::{self, Event, KeyKind, MouseKind, Pointer, View};

/// Sizes, in points.
const WIDE: f64 = 480.;
const HEAD: f64 = 42.;
const FOOT: f64 = 42.;
const WHO: f64 = 24.;
const LIMIT: f64 = 26.;
/// A row of an account signed out.
const OUT: f64 = 44.;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Spot {
    Refresh,
    Block(String),
    Agents,
    /// Sign In… of an account that is signed out, by its profile.
    SignIn(String),
}

pub enum Outcome {
    Stay,
    Close,
    Refresh,
    /// The page, on an account.
    Account(String),
    /// Its sign-in, in a Terminal, for the account that is signed out.
    SignIn(String),
    Agents,
    /// A press it leaves to what is under it: a chip of the bar.
    Through,
}

pub struct Popover {
    pub computer: String,
    /// The computer as the Sidebar names it.
    title: String,
    pub connection: Connection,
    profiles: Vec<Profile>,
    /// The account of the chip pressed.
    pub pressed: Option<String>,
    /// The chip it opened from, in pixels, and the bar's top.
    anchor: Rect,
    bar_top: i32,
    top: f64,
    /// The person scrolled it: what they scrolled to stays.
    scrolled: bool,
    hover: Option<Spot>,
    /// The chips of the bar, which a press passes through to.
    pub chips: Vec<Rect>,
}

struct Layout {
    card: Rect,
    head: Rect,
    refresh: Rect,
    checked: Option<String>,
    view: Rect,
    blocks: Vec<(String, Rect)>,
    /// A row for each account signed out, and its Sign In….
    out: Vec<(String, Rect, Rect)>,
    full: i32,
    foot: Rect,
    agents: Rect,
}

impl Popover {
    pub fn new(computer: String, title: String, connection: Connection, profiles: Vec<Profile>, pressed: Option<String>, anchor: Rect, bar_top: i32) -> Self {
        Popover { computer, title, connection, profiles, pressed, anchor, bar_top, top: 0., scrolled: false, hover: None, chips: Vec::new() }
    }

    /// Points at another chip.
    pub fn point(&mut self, pressed: Option<String>, anchor: Rect, size: (usize, usize), scale: f64) {
        self.pressed = pressed;
        self.anchor = anchor;
        self.scrolled = false;
        self.reveal(size, scale);
    }

    /// Keeps the pressed chip's block in sight as the readings above it
    /// come in, until the person scrolls.
    pub fn keep(&mut self, size: (usize, usize), scale: f64) {
        if !self.scrolled {
            self.reveal(size, scale);
        }
    }

    /// The readings it has a block for, each named by the profile it is
    /// first of: each with windows read.
    fn shown(&self) -> Vec<(&Profile, crate::usage::Usage)> {
        foot::readings(&self.profiles)
            .filter_map(|profile| match self.connection.reading(&profile.id) {
                Some(Told::Left(usage, _)) if !usage.windows.is_empty() => Some((profile, usage)),
                _ => None,
            })
            .collect()
    }

    /// The accounts that are signed out, each with a row and its Sign In…
    /// (0.30): a sentence alone gave no way forward.
    fn signed_out(&self) -> Vec<&Profile> {
        foot::readings(&self.profiles).filter(|profile| matches!(self.connection.reading(&profile.id), Some(Told::Problem(Problem::SignedOut)))).collect()
    }

    /// What its foot says of those left out: `Pi runs on its own key.`
    pub fn left_out(&self) -> String {
        let mut keyed = Vec::new();
        for profile in foot::readings(&self.profiles) {
            match self.connection.reading(&profile.id) {
                Some(Told::Problem(Problem::Unsupported)) => keyed.push(profile.title.clone()),
                Some(Told::Left(usage, _)) if usage.windows.is_empty() => keyed.push(profile.title.clone()),
                _ => {}
            }
        }
        let mut said = Vec::new();
        match keyed.len() {
            0 => {}
            1 => said.push(format!("{} runs on its own key.", keyed[0])),
            _ => said.push(format!("{} run on their own keys.", crate::versions::and(&keyed))),
        }
        said.join(" ")
    }

    fn block_high(windows: usize) -> f64 {
        9. + WHO + 2. + LIMIT * windows as f64 + 7.
    }

    fn lay_out(&self, size: (usize, usize), scale: f64) -> Layout {
        let px = |n: f64| (n * scale).round() as i32;
        let w = size.0 as i32;
        let width = px(WIDE).min(w - px(24.)).max(0);
        let shown = self.shown();
        let out = self.signed_out();
        let blocks_full: i32 = shown.iter().map(|(_, usage)| px(Self::block_high(usage.windows.len()))).sum::<i32>() + px(OUT + 1.) * out.len() as i32 + px(1.) * (shown.len() as i32 - 1).max(0);
        let bottom = self.bar_top - px(14.);
        let room = (bottom - px(12.)).max(0);
        let height = (px(HEAD + FOOT) + px(2.) + blocks_full).min(room);
        let x = (self.anchor.x - px(8.)).clamp(px(12.), (w - px(12.) - width).max(px(12.)));
        let card = Rect { x, y: bottom - height, width, height };
        let head = Rect { height: px(HEAD), ..card };
        let checked = self.profiles.iter().filter(|profile| self.connection.reading(&profile.id).is_some()).filter_map(|profile| self.connection.read_at(&profile.id)).min().map(|read| super::checked_words(read, limits::now()));
        let quiet = px(14. + 22.) + checked.as_ref().map_or(0, |words| px(7.) + (Style::Entry.wide(words) * scale).ceil() as i32);
        let refresh = Rect { x: card.x + card.width - px(8.) - quiet, y: head.y + (head.height - px(28.)) / 2, width: quiet, height: px(28.) };
        let foot = Rect { y: card.y + card.height - px(FOOT), height: px(FOOT), ..card };
        let agents_w = (Style::Entry.wide("Agents…") * scale).ceil() as i32 + px(22.);
        let agents = Rect { x: card.x + card.width - px(8.) - agents_w, y: foot.y + (foot.height - px(28.)) / 2, width: agents_w, height: px(28.) };
        let view = Rect { x: card.x, y: head.y + head.height + px(1.), width: card.width, height: (foot.y - px(1.) - head.y - head.height - px(1.)).max(0) };
        let mut y = view.y - (self.top * scale).round() as i32;
        let mut blocks = Vec::new();
        for (profile, usage) in &shown {
            let high = px(Self::block_high(usage.windows.len()));
            blocks.push((profile.id.clone(), Rect { x: card.x, y, width: card.width, height: high }));
            y += high + px(1.);
        }
        let sign_w = (Style::Entry.wide("Sign In…") * scale).ceil() as i32 + px(22.);
        let mut rows = Vec::new();
        for profile in out {
            let row = Rect { x: card.x, y, width: card.width, height: px(OUT) };
            let button = Rect { x: card.x + card.width - px(16.) - sign_w, y: y + (row.height - px(28.)) / 2, width: sign_w, height: px(28.) };
            rows.push((profile.id.clone(), row, button));
            y += px(OUT + 1.);
        }
        Layout { card, head, refresh, checked, view, blocks, out: rows, full: blocks_full, foot, agents }
    }

    /// Scrolls the block of the chip pressed into view.
    pub fn reveal(&mut self, size: (usize, usize), scale: f64) {
        self.top = 0.;
        let layout = self.lay_out(size, scale);
        let Some(pressed) = &self.pressed else { return };
        let Some((_, r)) = layout.blocks.iter().find(|(id, _)| id == pressed) else { return };
        let below = (r.y + r.height) - (layout.view.y + layout.view.height);
        if below > 0 {
            self.top = f64::from(below.min(r.y - layout.view.y)) / scale;
        }
    }

    fn at(&self, layout: &Layout, x: f64, y: f64) -> Option<Spot> {
        if layout.refresh.contains(x, y) {
            return Some(Spot::Refresh);
        }
        if layout.agents.contains(x, y) {
            return Some(Spot::Agents);
        }
        if !layout.view.contains(x, y) {
            return None;
        }
        if let Some((id, ..)) = layout.out.iter().find(|(_, _, button)| button.contains(x, y)) {
            return Some(Spot::SignIn(id.clone()));
        }
        layout.blocks.iter().find(|(_, r)| r.contains(x, y)).map(|(id, _)| Spot::Block(id.clone()))
    }

    pub fn input(&mut self, event: &Event, size: (usize, usize), scale: f64, view: View) -> Outcome {
        let layout = self.lay_out(size, scale);
        match event {
            Event::Key(key) if key.kind == Some(KeyKind::Down) && !key.composing && key.code == 0x35 => return Outcome::Close,
            Event::Scroll(scroll) if layout.card.contains(scroll.x, scroll.y) => {
                let by = if scroll.precise { scroll.dy / scale } else { scroll.dy * LIMIT };
                let room = f64::from((layout.full - layout.view.height).max(0)) / scale;
                self.top = (self.top - by).clamp(0., room);
                self.scrolled = true;
                view.request_frame();
            }
            Event::Left => self.hover = None,
            Event::Mouse(mouse) => {
                let spot = self.at(&layout, mouse.x, mouse.y);
                match mouse.kind {
                    MouseKind::Moved => {
                        window::set_pointer(if spot.is_some() { Pointer::Link } else { Pointer::Arrow });
                        if self.hover != spot {
                            if spot == Some(Spot::Refresh) || self.hover == Some(Spot::Refresh) {
                                view.tool_tip((spot == Some(Spot::Refresh)).then_some("Check Again"));
                            }
                            self.hover = spot;
                            view.request_frame();
                        }
                        // The bar under it still lights.
                        if !layout.card.contains(mouse.x, mouse.y) {
                            return Outcome::Through;
                        }
                    }
                    MouseKind::Down | MouseKind::Up if !layout.card.contains(mouse.x, mouse.y) => {
                        if self.chips.iter().any(|chip| chip.contains(mouse.x, mouse.y)) {
                            return Outcome::Through;
                        }
                        if mouse.kind == MouseKind::Down {
                            return Outcome::Close;
                        }
                    }
                    MouseKind::Down => match spot {
                        Some(Spot::Refresh) => return Outcome::Refresh,
                        Some(Spot::Agents) => return Outcome::Agents,
                        Some(Spot::Block(id)) => return Outcome::Account(id),
                        Some(Spot::SignIn(id)) => return Outcome::SignIn(id),
                        None => {}
                    },
                    _ => {}
                }
            }
            _ => {}
        }
        Outcome::Stay
    }

    pub fn draw(&self, size: (usize, usize), scale: f64, theme: &Theme, marks: &mut Vec<Mark<'_>>) {
        let layout = self.lay_out(size, scale);
        let c = &theme.chrome;
        let mut p = Paint { marks, scale };
        // What a chip of the bar opens: the window's pop-over.
        crate::app::look::float(&mut p, layout.card, crate::app::look::Float::Popover, theme);
        let hair = p.px(1.).max(1);
        let lit = |spot: &Spot| self.hover.as_ref() == Some(spot);
        // The head: Usage, its computer, and when it was checked.
        let head = layout.head;
        let words = Rect { x: head.x + p.px(16.), width: layout.refresh.x - head.x - p.px(24.), ..head };
        p.text(words, "Usage", Style::Title, Align::Start, c.label);
        let usage_w = (Style::Title.wide("Usage") * scale).ceil() as i32 + p.px(8.);
        p.text(Rect { x: words.x + usage_w, width: (words.width - usage_w).max(0), ..words }, &visible(&self.title), Style::Quiet, Align::Start, c.secondary);
        let r = layout.refresh;
        if lit(&Spot::Refresh) {
            p.fill(r, crate::app::theme::scale::CONTROL, theme.over());
        }
        let ink = if lit(&Spot::Refresh) { c.label } else { c.secondary };
        p.sized(Rect { x: r.x + p.px(11.), width: p.px(14.), ..r }, Icon::Refresh, 14., ink);
        if let Some(checked) = &layout.checked {
            p.text(Rect { x: r.x + p.px(32.), width: r.width - p.px(43.), ..r }, checked, Style::Entry, Align::Start, ink);
        }
        p.fill(Rect { x: head.x, y: head.y + head.height, width: head.width, height: hair }, 0., theme.edge());
        // A block for each account with a reading.
        let clock = (limits::now(), new_tab::offset());
        p.marks.push(Mark::Clip(Some(layout.view)));
        let shown = self.shown();
        for (n, ((profile, usage), (id, r))) in shown.iter().zip(&layout.blocks).enumerate() {
            if n > 0 {
                p.fill(Rect { x: r.x, y: r.y - hair, width: r.width, height: hair }, 0., theme.edge());
            }
            if self.pressed.as_ref() == Some(id) || lit(&Spot::Block(id.clone())) {
                p.fill(*r, 0., theme.over());
            }
            let inner = Rect { x: r.x + p.px(16.), y: r.y + p.px(9.), width: r.width - p.px(32.), height: r.height - p.px(16.) };
            let who = Rect { height: p.px(WHO), ..inner };
            let side = p.px(20.);
            marks::tile(&mut p, Rect { x: who.x, y: who.y + (who.height - side) / 2, width: side, height: side }, Some(profile.agent), theme);
            let plan_w = (Style::Message.wide(&usage.plan) * scale).ceil() as i32;
            p.text(Rect { x: who.x + who.width - plan_w, width: plan_w, ..who }, &usage.plan, Style::Message, Align::End, c.tertiary);
            let x = who.x + p.px(29.);
            let name = profile.agent.title();
            let name_w = (Style::Title.wide(name) * scale).ceil() as i32;
            let room = who.x + who.width - plan_w - p.px(10.) - x;
            p.text(Rect { x, width: room.max(0), ..who }, name, Style::Title, Align::Start, c.label);
            if !profile.name.is_empty() && name_w + p.px(9.) < room {
                p.text(Rect { x: x + name_w + p.px(9.), width: room - name_w - p.px(9.), ..who }, &visible(&profile.name), Style::Quiet, Align::Start, c.secondary);
            }
            let mut y = who.y + who.height + p.px(2.);
            for window in &usage.windows {
                let high = p.px(LIMIT);
                limits::draw(&mut p, Rect { x: inner.x, y, width: inner.width, height: high }, window, limits::POPOVER, clock, theme);
                y += p.px(LIMIT);
            }
        }
        // Each account signed out, by its name, with the way to sign in.
        for (id, row, button) in &layout.out {
            let Some(profile) = self.profiles.iter().find(|profile| profile.id == *id) else { continue };
            p.fill(Rect { x: row.x, y: row.y - hair, width: row.width, height: hair }, 0., theme.edge());
            let side = p.px(20.);
            let x = row.x + p.px(16.);
            marks::tile(&mut p, Rect { x, y: row.y + (row.height - side) / 2, width: side, height: side }, Some(profile.agent), theme);
            let words = Rect { x: x + p.px(29.), width: button.x - x - p.px(39.), ..*row };
            let name_w = (Style::Title.wide(&profile.title) * scale).ceil() as i32;
            p.text(Rect { width: name_w.min(words.width), ..words }, &visible(&profile.title), Style::Title, Align::Start, c.label);
            if name_w + p.px(9.) < words.width {
                p.text(Rect { x: words.x + name_w + p.px(9.), width: words.width - name_w - p.px(9.), ..words }, "Not signed in", Style::Quiet, Align::Start, c.secondary);
            }
            crate::app::look::button(&mut p, *button, "Sign In…", None, crate::app::look::Kind::Quiet, crate::app::look::State::hover(lit(&Spot::SignIn(id.clone()))), theme);
        }
        p.marks.push(Mark::Clip(None));
        // Its foot: those left out, and the page.
        let foot = layout.foot;
        p.fill(Rect { x: foot.x, y: foot.y, width: foot.width, height: hair }, 0., theme.edge());
        let said = self.left_out();
        p.text(Rect { x: foot.x + p.px(16.), width: layout.agents.x - foot.x - p.px(24.), ..foot }, &said, Style::Message, Align::Start, c.tertiary);
        let a = layout.agents;
        crate::app::look::button(&mut p, a, "Agents…", None, crate::app::look::Kind::Quiet, crate::app::look::State::hover(lit(&Spot::Agents)), theme);
    }

    pub fn describe(&self, size: (usize, usize), scale: f64) -> String {
        use std::fmt::Write as _;
        let layout = self.lay_out(size, scale);
        let mut out = String::new();
        let computer = &self.computer;
        let _ = writeln!(out, "usage popover {} | {}", layout.card, self.title);
        let _ = writeln!(out, "button usage-refresh {}{}", layout.refresh, layout.checked.as_ref().map(|words| format!(" | {words}")).unwrap_or_default());
        let clock = (limits::now(), new_tab::offset());
        for ((profile, usage), (id, r)) in self.shown().iter().zip(&layout.blocks) {
            let pressed = if self.pressed.as_ref() == Some(id) { " pressed" } else { "" };
            let seen = if r.y >= layout.view.y && r.y + r.height <= layout.view.y + layout.view.height { "" } else { " hidden" };
            let _ = writeln!(out, "usage-block {computer}.{id} {r}{pressed}{seen} | {} | {}", profile.title, usage.plan);
            for window in &usage.windows {
                let _ = writeln!(out, "usage-window {computer}.{id} {}", limits::describe(window, clock));
            }
        }
        for (id, row, button) in &layout.out {
            let _ = writeln!(out, "usage-out {computer}.{id} {row} | Not signed in");
            let _ = writeln!(out, "button usage-sign-in {computer}.{id} {button} | Sign In…");
        }
        let _ = writeln!(out, "usage-foot | {}", self.left_out());
        let _ = writeln!(out, "button usage-agents {}", layout.agents);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::profile;
    use super::*;
    use crate::agents::Agent;
    use crate::usage::{Kind, Usage, Window};

    #[test]
    fn the_pressed_chips_block_stays_in_sight_as_readings_above_it_come_until_the_person_scrolls() {
        let window = |used| Window { kind: Kind::Week, scope: String::new(), used, resets: None, binds: false };
        let left = |used| Some(Told::Left(Usage { plan: "Max".into(), windows: vec![window(used), window(used), window(used)] }, Some(1)));
        let ids = ["claude", "claude@a", "claude@b", "claude@c", "claude@d", "claude@e"];
        let connection = Connection::default();
        let profiles: Vec<Profile> = ids.iter().map(|id| profile(id, Agent::Claude, &format!("~/{id}"))).collect();
        // Only the pressed one read as it opens.
        connection.keep("claude@e", left(70.), None);
        let (size, scale) = ((1360, 620), 1.);
        let mut popover = Popover::new("local".into(), "This Mac".into(), connection.clone(), profiles, Some("claude@e".into()), Rect { x: 600, y: 590, width: 80, height: 26 }, 590);
        popover.reveal(size, scale);
        let seen = |popover: &Popover| {
            let layout = popover.lay_out(size, scale);
            let (_, r) = layout.blocks.iter().find(|(id, _)| id == "claude@e").cloned().unwrap();
            r.y >= layout.view.y && r.y + r.height <= layout.view.y + layout.view.height
        };
        assert!(seen(&popover));
        // Those above it are read: it is kept in sight.
        for id in &ids[..5] {
            connection.keep(id, left(30.), None);
        }
        assert!(!seen(&popover));
        popover.keep(size, scale);
        assert!(seen(&popover) && popover.top > 0.);
        // Scrolled to the top by the person, it stays there.
        popover.top = 0.;
        popover.scrolled = true;
        popover.keep(size, scale);
        assert!(popover.top == 0. && !seen(&popover));
    }
}
