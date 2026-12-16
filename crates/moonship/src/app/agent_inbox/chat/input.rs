use super::*;
use crate::app::{menus::Command, text_field::TextField};
use desktop::window::{self, Dropped, Event, KeyKind, MouseKind, Pointer, modifiers};

impl Chats {
    /// Whether the conversation in the Pane keys go to has them for its
    /// text.
    pub fn typing(&self, route: &Connection, bar: &Bar) -> bool {
        let Some(shown) = bar.panes().iter().rev().find(|s| {
            bar.conversation(s.id) && bar.popup().is_none_or(|p| p.id == s.id) && bar.selection() == Some(s.id)
        }) else {
            return false;
        };
        self.hosts
            .iter()
            .find(|h| h.route.same(route))
            .and_then(|h| h.threads.iter().find(|t| t.terminal == shown.id))
            .is_some_and(|t| !t.console && (t.search.is_some() || t.send.is_none() && t.confirm.is_none()))
    }

    /// Some(None) consumes a local action. Selecting a different pane is
    /// separate so the Window can give it focus without forwarding a click.
    pub fn input(
        &mut self,
        view: View,
        route: &Connection,
        bar: &Bar,
        event: &Event,
        scale: f64,
        theme: &Theme,
    ) -> Option<Option<u32>> {
        let host = self.hosts.iter_mut().find(|h| h.route.same(route))?;
        let point = match event {
            Event::Mouse(m) => Some((m.x, m.y)),
            Event::Drop { x, y, .. } => Some((*x, *y)),
            Event::Scroll(s) => Some((s.x, s.y)),
            Event::Key(_)
            | Event::Text(_)
            | Event::Marked { .. }
            | Event::Paste(_)
            | Event::Copy
            | Event::Command(_) => None,
            Event::Focus(false) | Event::Left | Event::Resized { .. } => {
                for t in &mut host.threads {
                    t.pressed = None;
                    t.hover = None;
                    t.editor.field.dragging = false;
                }
                return None;
            }
            _ => return None,
        };
        let shown = bar.panes().iter().rev().find(|s| {
            bar.conversation(s.id)
                && bar.popup().is_none_or(|p| p.id == s.id)
                && point.map_or(bar.selection() == Some(s.id), |(x, y)| {
                    s.part.contains(x, y) && !s.header.contains(x, y)
                })
        });
        let Some(shown) = shown else {
            if point.is_some() {
                for t in &mut host.threads {
                    if t.hover.take().is_some() {
                        view.request_frame();
                    }
                    t.pressed = None;
                    t.editor.field.dragging = false;
                }
            }
            return None;
        };
        let t = host.threads.iter_mut().find(|t| t.terminal == shown.id)?;
        if t.console && !matches!(event, Event::Mouse(_)) {
            return None;
        }
        let g = t.scene(shown, scale, theme, true);
        let mut action = None;
        let mut focus = None;
        let data = t.search.is_none() && t.send.is_none() && t.confirm.is_none();
        let old_len = t.editor.field.value.len();
        match event {
            Event::Mouse(m) => {
                let hit = g.hit(m.x, m.y);
                if t.console && hit.is_none() && t.pressed.is_none() {
                    return None;
                }
                if m.kind == MouseKind::Down && bar.selection() != Some(shown.id) {
                    focus = Some(shown.id);
                }
                if let (Some(rect), Some(search)) = (g.query, &mut t.search)
                    && rect.contains(m.x, m.y)
                    && m.kind == MouseKind::Down
                {
                    search.locate(m.x, rect, scale, m.modifiers & modifiers::SHIFT != 0, m.clicks);
                } else if t.send.is_none()
                    && t.confirm.is_none()
                    && let Some(rect) = g.field
                    && t.editor.mouse(m, rect, scale)
                {
                    t.pressed = None;
                    t.search = None;
                } else {
                    match m.kind {
                        MouseKind::Down if m.button == 0 => {
                            t.pressed = hit;
                        }
                        MouseKind::Up if m.button == 0 => {
                            if t.pressed.take() == hit && m.clicks == 1 {
                                action = hit;
                            }
                        }
                        MouseKind::Moved => {
                            window::set_pointer(if g.field.is_some_and(|r| r.contains(m.x, m.y)) {
                                Pointer::Text
                            } else if hit.is_some() {
                                Pointer::Link
                            } else {
                                Pointer::Arrow
                            });
                            if t.hover == hit {
                                return Some(None);
                            }
                            t.hover = hit;
                        }
                        _ => {}
                    }
                }
            }
            Event::Scroll(s) => {
                if let Some(rect) = g.field
                    && rect.contains(s.x, s.y)
                {
                    t.editor.scroll(s.dy, s.precise, rect, scale);
                } else {
                    t.pressed = None;
                    t.scroll_to(g.offset - s.dy * scale * if s.precise { 1. } else { 24. }, g.limit);
                }
            }
            Event::Copy => {
                let selection = t.search.as_ref().map_or(&t.editor.field, |s| s).selected_text();
                if let Some(s) = selection {
                    let _ = view.set_pasteboard_text(s);
                } else if let Some(i) = t.turns.iter().rposition(|t| !t.answer.is_empty()) {
                    action = Some(Action::Copy(i));
                }
            }
            Event::Command(n) => match Command::numbered(*n)? {
                Command::Find | Command::UseSelectionForFind => action = Some(Action::Find),
                Command::SelectAll => {
                    if let Some(s) = &mut t.search {
                        s.select_all();
                    } else {
                        t.editor.select_all();
                    }
                }
                Command::FindNext => action = Some(Action::Next),
                Command::FindPrevious => action = Some(Action::Back),
                Command::PageUp => t.scroll_to(g.offset - g.feed.height as f64 * 0.85, g.limit),
                Command::PageDown => t.scroll_to(g.offset + g.feed.height as f64 * 0.85, g.limit),
                Command::ScrollToTop => t.scroll_to(0., g.limit),
                Command::ScrollToBottom => action = Some(Action::Latest),
                Command::ClearScrollback | Command::CopyMode => {}
                _ => return None,
            },
            Event::Text(s) | Event::Paste(s) => {
                if let Some(f) = &mut t.search {
                    f.insert(s, matches!(event, Event::Paste(_)));
                    t.match_index = 0;
                    t.reading = None;
                } else if data {
                    t.insert(s);
                }
            }
            Event::Drop { items, .. } if data => {
                let text = items
                    .iter()
                    .map(|i| match i {
                        Dropped::Text(s) | Dropped::File(s) => s.as_str(),
                    })
                    .collect::<Vec<_>>()
                    .join(" ");
                t.insert(&text);
            }
            Event::Marked { text, selected } if t.send.is_none() => {
                let field = t.search.as_mut().unwrap_or(&mut t.editor.field);
                field.composing = text.clone();
                field.composing_cursor = *selected;
            }
            Event::Key(k) if k.kind == Some(KeyKind::Down) => {
                let enter = matches!(k.code, 0x24 | 0x4c) && !k.composing;
                let shift = k.modifiers & modifiers::SHIFT != 0;
                let cmd = k.modifiers & modifiers::COMMAND != 0
                    || cfg!(target_os = "linux") && k.modifiers & modifiers::CONTROL != 0;
                if !k.composing && k.code == 0x35 {
                    action = if t.confirm.is_some() {
                        Some(Action::Keep)
                    } else if t.search.is_some() {
                        Some(Action::CloseSearch)
                    } else if bar.popup().is_some() {
                        return None;
                    } else {
                        None
                    };
                } else if !k.composing && cmd && k.base.eq_ignore_ascii_case("f") {
                    action = Some(Action::Find);
                } else if let Some(f) = &mut t.search {
                    if enter {
                        action = Some(if shift { Action::Back } else { Action::Next });
                    } else if f.edit_key(view, k) {
                        t.match_index = 0;
                        t.reading = None;
                    }
                } else if data && let Some(rect) = g.field {
                    if enter && !shift {
                        if !k.repeat {
                            action = Some(Action::Send);
                        }
                    } else if !k.composing && k.code == 0x30 && !k.repeat {
                        action = Some(Action::Mode);
                    } else if !t.editor.key(view, k, rect, scale) {
                        t.warning = Some("Message exceeds 16 KiB");
                    }
                }
            }
            _ => {}
        }
        if old_len != t.editor.field.value.len() {
            if t.editor.field.value.is_empty() {
                t.anchor = None;
            } else if old_len == 0 {
                t.bind();
            }
        }
        if let Some(a) = action {
            if a == Action::Refresh {
                host.stamp = None;
                host.overview = None;
            }
            t.act(view, route, a, &g);
        }
        view.request_frame();
        Some(focus)
    }
}

impl Thread {
    fn insert(&mut self, s: &str) {
        if !self.editor.insert(s) {
            self.warning = Some("Message exceeds 16 KiB");
        }
    }
    fn act(&mut self, view: View, route: &Connection, a: Action, g: &Scene) {
        use Action::*;
        self.hover = None;
        match a {
            Terminal | Show => {
                self.console = !self.console;
                self.editor.field.clear_composing();
                self.search = None;
            }
            Send => self.submit(view, route),
            Mode if self.waiting().is_none() && self.send.is_none() => self.edits = !self.edits,
            Latest => {
                self.reading = None;
                self.search = None;
            }
            Keep => {
                self.confirm = None;
                if !self.retry {
                    self.warning = None;
                }
            }
            Copy(i) => {
                if let Some(t) = self.turns.get(i)
                    && view.set_pasteboard_text(&t.answer).is_ok()
                {
                    self.copied = Some(i);
                }
            }
            Stop(i) | Cancel(i) => {
                if let Some(t) = self.turns.get(i) {
                    self.confirm = Some((t.id.clone(), t.state));
                }
            }
            Accept => {
                if let Some((id, state)) = self.confirm.take()
                    && let Some(t) = self.turns.iter().find(|t| t.id == id && t.state == state)
                {
                    let queued_only = matches!(state, State::Queued | State::Paused);
                    self.change(
                        view,
                        route,
                        Call::Cancel {
                            parent: t.question.parent,
                            id,
                            queued_only,
                        },
                    );
                }
            }
            Resume(i) => {
                if let Some(t) = self.turns.get(i).filter(|t| t.state == State::Paused) {
                    self.change(
                        view,
                        route,
                        Call::Resume {
                            parent: t.question.parent,
                            id: t.id.clone(),
                        },
                    );
                }
            }
            Review => {
                self.bind();
                self.edits = false;
            }
            Refresh => {
                self.seen.clear();
                self.warning = None;
                self.retry = false;
                self.refreshing = true;
            }
            Find => {
                self.search.get_or_insert_with(TextField::default).select_all();
                self.match_index = 0;
            }
            Next | Back if g.matches > 0 => {
                self.match_index = (self.match_index + if a == Next { 1 } else { g.matches - 1 }) % g.matches;
                self.reading = None;
            }
            CloseSearch => {
                self.search = None;
                self.scroll_to(g.offset, g.limit);
            }
            _ => {}
        }
    }
}
