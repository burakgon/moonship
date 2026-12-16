//! A conversation with a coding agent, drawn by Moonship in place of the
//! agent's own terminal program: the stream of its items, a field to write
//! in, its questions as cards. The program it speaks with is `moonship
//! chat` (`crate::chat`), on this computer or over a Bridge; a Terminal
//! whose program it is shows as its chat while the chat's form is a chat.

mod feed;
mod line;
pub mod markdown;
mod model;
mod text;
mod view;

use crate::app::{
    card::Paint,
    connection::Connection,
    menus::Command,
    sidebar::{Bar, Shown},
    theme::Theme,
};
use desktop::window::{Event, KeyKind, MouseKind, Pointer, View, modifiers};
use std::cell::RefCell;
use std::time::{Duration, Instant};
use view::{Frame, Hit, Talk};
pub(crate) use view::Want;

/// A chat not shown for this long lets its line go.
const REST: Duration = Duration::from_secs(30);

/// The chats a window holds, of every computer it shows.
#[derive(Default)]
pub(crate) struct Talks {
    talks: RefCell<Vec<Talk>>,
    /// What the chats asked the window to do.
    wants: Vec<Want>,
    /// A chat went, with all it drew.
    closed: bool,
}

impl Talks {
    /// The Panes shown that are chats, of the computer in front.
    fn shown(bar: &Bar) -> impl Iterator<Item = &Shown> {
        bar.panes().iter().filter(|s| bar.chat_of(s.id).is_some())
    }

    /// Whether Pane `id` shows its chat, in place of its Terminal.
    pub fn covers(&self, route: &Connection, bar: &Bar, id: u32) -> bool {
        bar.chat_of(id).is_some()
            && self.talks.borrow().iter().find(|t| t.terminal == id && t.route.same(route)).is_none_or(|t| t.conv.form() == "chat")
    }

    /// Whether a chat went since this was last asked: the glyphs its words
    /// were drawn with can go too.
    pub fn take_closed(&mut self) -> bool {
        std::mem::take(&mut self.closed)
    }

    /// What the chats asked the window to do since it last looked.
    pub fn take_wants(&mut self) -> Vec<Want> {
        std::mem::take(&mut self.wants)
    }

    /// Opens a chat for each Pane that shows one, lets go of those no
    /// longer there, and takes what their lines heard; whether to draw.
    pub fn sync(&mut self, view: View, route: &Connection, bar: &Bar, wake: bool) -> bool {
        let mut redraw = false;
        let shown: Vec<u32> = Self::shown(bar).map(|s| s.id).collect();
        let talks = self.talks.get_mut();
        for &id in &shown {
            match talks.iter_mut().find(|t| t.terminal == id && t.route.same(route)) {
                Some(talk) => {
                    talk.seen = Instant::now();
                    if talk.resting() {
                        talk.wake(view);
                    }
                }
                None => {
                    talks.push(Talk::new(view, route, id));
                    redraw = true;
                }
            }
        }
        if !wake {
            return redraw;
        }
        // A closed tab's chat goes, and all it held with it.
        let before = talks.len();
        if !route.stale() {
            talks.retain(|t| !t.route.same(route) || bar.chat_of(t.terminal).is_some());
        }
        talks.retain(|t| !t.route.retired());
        self.closed |= talks.len() < before;
        for talk in talks.iter_mut() {
            let visible = talk.route.same(route) && shown.contains(&talk.terminal);
            if talk.poll() && visible {
                redraw = true;
            }
            if !visible && talk.seen.elapsed() > REST && !talk.resting() {
                talk.rest();
            }
        }
        redraw
    }

    /// Whether the chat in front has the keys for its text.
    pub fn typing(&self, route: &Connection, bar: &Bar) -> bool {
        bar.selection().is_some_and(|id| self.covers(route, bar, id))
    }

    /// The chat Pane a point is in, or the one keys go to.
    fn target<'b>(&self, route: &Connection, bar: &'b Bar, point: Option<(f64, f64)>) -> Option<&'b Shown> {
        Self::shown(bar).filter(|s| self.covers(route, bar, s.id)).find(|s| match point {
            Some((x, y)) => s.part.contains(x, y) && !s.header.contains(x, y),
            None => bar.selection() == Some(s.id),
        })
    }

    /// Takes an event for a chat, if one is its; Some(Some(id)) asks the
    /// window to bring Pane `id` in front.
    pub fn input(&mut self, view: View, route: &Connection, bar: &Bar, event: &Event, scale: f64) -> Option<Option<u32>> {
        let point = match event {
            Event::Mouse(m) => Some((m.x, m.y)),
            Event::Scroll(s) => Some((s.x, s.y)),
            Event::Drop { x, y, .. } => Some((*x, *y)),
            Event::Key(_) | Event::Text(_) | Event::Paste(_) | Event::Copy | Event::Command(_) | Event::Marked { .. } => None,
            Event::Focus(false) | Event::Left => {
                for t in self.talks.get_mut() {
                    if t.hover.take().is_some() {
                        view.request_frame();
                    }
                }
                return None;
            }
            _ => return None,
        };
        let shown = *self.target(route, bar, point)?;
        let frame = Frame::of(&shown, scale);
        let talks = self.talks.get_mut();
        let talk = talks.iter_mut().find(|t| t.terminal == shown.id && t.route.same(route))?;
        let mut focus = None;
        match event {
            Event::Mouse(m) => {
                let hit = talk.hit(&frame, m.x, m.y);
                match m.kind {
                    MouseKind::Moved => {
                        desktop::window::set_pointer(match &hit {
                            Some(Hit::Act(_) | Hit::Link(_) | Hit::File(..) | Hit::Copy(_) | Hit::Jump) => Pointer::Link,
                            Some(Hit::Text(_)) => Pointer::Text,
                            None => Pointer::Arrow,
                        });
                        let lit = hit.filter(|h| !matches!(h, Hit::Text(_)));
                        if talk.hover != lit {
                            talk.hover = lit;
                            view.request_frame();
                        }
                        return Some(None);
                    }
                    MouseKind::Down if m.button == 0 => {
                        if bar.selection() != Some(shown.id) {
                            focus = Some(shown.id);
                        }
                        talk.mouse_down(hit, m.modifiers & modifiers::SHIFT != 0);
                    }
                    MouseKind::Dragged => {
                        if !talk.mouse_drag(&frame, m.x, m.y) {
                            return Some(None);
                        }
                    }
                    MouseKind::Up if m.button == 0 => talk.mouse_up(hit),
                    _ => return Some(None),
                }
            }
            Event::Scroll(s) => {
                let step = if s.precise { 1. } else { 24. };
                // Sideways, or with Shift, a wheel moves a wide table.
                let dx = if s.modifiers & modifiers::SHIFT != 0 && s.dx == 0. { s.dy } else { s.dx };
                if dx.abs() > s.dy.abs() || s.modifiers & modifiers::SHIFT != 0 {
                    if !talk.pan(&frame, s.x, s.y, dx * step / frame.scale.max(1.) * frame.scale) {
                        return Some(None);
                    }
                } else {
                    talk.scroll(&frame, s.dy * step);
                    talk.older(&frame);
                }
            }
            Event::Copy => {
                if let Some(text) = talk.copied() {
                    let _ = view.set_pasteboard_text(&text);
                }
                return Some(None);
            }
            Event::Command(n) => match Command::numbered(*n)? {
                Command::SelectAll => talk.select_all(),
                Command::PageUp => talk.page_by(&frame, 1.),
                Command::PageDown => talk.page_by(&frame, -1.),
                Command::ScrollToTop => talk.scroll_top(),
                Command::ScrollToBottom => talk.follow_end(),
                Command::ClearScrollback | Command::CopyMode => {}
                _ => return None,
            },
            Event::Key(k) if k.kind == Some(KeyKind::Down) => {
                // Until the composer has them, the keys scroll.
                match k.code {
                    0x7e => talk.scroll(&frame, 40.),
                    0x7d => talk.scroll(&frame, -40.),
                    0x74 => talk.page_by(&frame, 1.),
                    0x79 => talk.page_by(&frame, -1.),
                    _ => return Some(None),
                }
                talk.older(&frame);
            }
            // Nothing typed, pasted or dropped reaches the Terminal under it.
            _ => return Some(None),
        }
        for want in std::mem::take(&mut talk.wants) {
            match want {
                Want::Clipboard(text) => {
                    let _ = view.set_pasteboard_text(&text);
                }
                want => self.wants.push(want),
            }
        }
        view.request_frame();
        Some(focus)
    }

    pub fn draw(&self, route: &Connection, bar: &Bar, theme: &Theme, p: &mut Paint<'_, '_>) {
        let shown: Vec<Shown> = Self::shown(bar).copied().collect();
        let spin = bar.step();
        for s in shown {
            if !self.covers(route, bar, s.id) {
                continue;
            }
            let frame = Frame::of(&s, p.scale);
            if let Some(talk) = self.talks.borrow_mut().iter_mut().find(|t| t.terminal == s.id && t.route.same(route)) {
                talk.paint(&frame, p, theme, spin);
                talk.older(&frame);
            }
        }
    }

    pub fn describe(&self, route: &Connection, bar: &Bar, scale: f64, rows: &mut String) {
        let held = self.talks.borrow();
        let lines = held.iter().filter(|t| !t.resting()).count();
        rows.push_str(&format!("talks-held {} 0 0 0 0 lines {lines}\n", held.len()));
        drop(held);
        let shown: Vec<Shown> = Self::shown(bar).copied().collect();
        for s in shown {
            if !self.covers(route, bar, s.id) {
                continue;
            }
            let frame = Frame::of(&s, scale);
            if let Some(talk) = self.talks.borrow_mut().iter_mut().find(|t| t.terminal == s.id && t.route.same(route)) {
                talk.describe(&frame, rows);
            }
        }
    }
}
