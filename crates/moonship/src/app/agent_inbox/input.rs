use super::{Action, Inbox, Outcome, layout::Scene};
use crate::app::{menus::Command, renderer::Mark, sidebar::Rect, theme::Theme};
use desktop::window::{self, Event, Key, KeyKind, MouseKind, Pointer, View, modifiers};

impl Inbox {
    pub fn draw(
        &self,
        view: View,
        area: Rect,
        scale: f64,
        theme: &Theme,
        over: &mut Vec<Mark<'_>>,
    ) {
        if !self.visible {
            return;
        }
        let scene = self.scene(area, scale, theme);
        if let Some(r) = scene.cursor {
            view.set_text_cursor(
                r.x.max(0) as usize,
                r.y.max(0) as usize,
                r.width.max(1) as usize,
                r.height.max(1) as usize,
            );
        }
        over.extend(scene.marks)
    }
    /// Whether text of it has the keyboard.
    pub fn typing(&self, area: Rect, scale: f64, theme: &Theme) -> bool {
        self.scene(area, scale, theme).cursor.is_some()
    }
    pub fn describe(&self, area: Rect, scale: f64, theme: &Theme) -> String {
        if self.visible {
            self.scene(area, scale, theme).describe(self)
        } else {
            String::new()
        }
    }
    fn step(&mut self, scene: &Scene, by: isize) {
        let selected = scene
            .rows
            .iter()
            .position(|&i| self.selection.as_ref() == Some(&self.entries[i].key))
            .unwrap_or(0);
        let i = selected
            .saturating_add_signed(by)
            .min(scene.rows.len().saturating_sub(1));
        let top = i as f64 * scene.line as f64;
        let bottom = top + scene.line as f64;
        self.scroll = self
            .scroll
            .clamp((bottom - scene.list.height as f64).min(top), top)
            .clamp(0., scene.limit);
        self.select(scene.rows.get(i).copied());
        self.hover = None;
    }
    fn scroll(&mut self, scene: &Scene, by: f64) {
        let scroll = if self.help {
            &mut self.help_scroll
        } else if let Some(d) = &mut self.detail {
            &mut d.offset
        } else {
            &mut self.scroll
        };
        *scroll = (*scroll + by).clamp(0., scene.limit);
        self.pressed = None;
        self.hover = None;
    }
    fn insert(&mut self, s: &str, paste: bool) {
        if let Some(task) = self.task_mut() {
            task.insert(s);
            return;
        }
        if self.help {
            return;
        }
        if self.detail.is_none() {
            self.query.clear_composing();
            if self.query.insert(s, paste) {
                self.edited();
            }
        } else if self.sending.is_none()
            && self.can_reply()
            && let Some(d) = self.draft_mut()
        {
            d.editor.field.clear_composing();
            if !d.editor.insert(s) {
                self.notice = Some("Reply is too long. Try a shorter message.".into());
            } else {
                self.notice = None;
            }
        }
    }
    fn esc(&self) -> Action {
        if let Some(t) = self.task()
            && t.picking()
        {
            Action::PickBack
        } else if self.direct() {
            Action::Close
        } else if self.composing.is_some() {
            Action::Back
        } else if self.detail.as_ref().is_some_and(|d| d.confirm) {
            Action::Keep
        } else if self.detail.is_some() || self.help {
            Action::Back
        } else if !self.query.value.is_empty() {
            Action::Clear
        } else {
            Action::Close
        }
    }
    fn key(&mut self, view: View, k: &Key, g: &Scene, scale: f64) -> Option<Action> {
        use Action::*;
        let shift = k.modifiers & modifiers::SHIFT != 0;
        let primary = k.modifiers & modifiers::COMMAND != 0
            || cfg!(target_os = "linux") && k.modifiers & modifiers::CONTROL != 0;
        if !k.composing {
            if k.code == 0x35 {
                return (!k.repeat).then(|| self.esc());
            }
            if primary && k.base.eq_ignore_ascii_case("r") {
                return (!k.repeat).then_some(if self.launcher.is_some() {
                    ReloadApps
                } else {
                    Refresh
                });
            }
            if primary && k.base.eq_ignore_ascii_case("w") {
                return (!k.repeat).then_some(Close);
            }
        }
        if let Some(t) = self.task_mut() {
            if t.busy() {
                return None;
            }
            if t.choose_provider {
                if !k.composing {
                    match k.code {
                        0x24 | 0x4c if !k.repeat => return Some(Provider(t.cursor)),
                        0x7d | 0x30 => t.step(if shift { -1 } else { 1 }),
                        0x7e => t.step(-1),
                        _ => {}
                    }
                }
            } else if let Some(m) = &mut t.message
                && m.picking()
            {
                if !k.repeat || !matches!(k.code, 0x24 | 0x4c) {
                    m.key(k.code, &k.text);
                }
            } else if let Some(input) = g.field {
                if !k.composing && !shift && matches!(k.code, 0x24 | 0x4c) {
                    return (!k.repeat && t.can_submit()).then_some(Submit);
                }
                if k.code == 0x30 && !k.composing && !t.providers.is_empty() && !t.stale {
                    return Some(Providers);
                }
                t.note.clear();
                if !t.editor.key(view, k, input, scale) {
                    t.note = "Message is too long".into();
                }
            }
            return None;
        }
        if let Some(card) = &mut self.launcher
            && !k.composing
        {
            match k.code {
                0x31 if card.focus.is_none() => return None,
                0x24 | 0x4c | 0x31 if !k.repeat => {
                    return card.focus.or_else(|| {
                        if card.stale {
                            Some(Back)
                        } else if card.chosen.is_some() {
                            Some(StartTab)
                        } else {
                            Some(CopyMcp)
                        }
                    });
                }
                0x30 | 0x7b | 0x7c | 0x7d | 0x7e => {
                    let controls = card.controls();
                    if controls.is_empty() {
                        return None;
                    }
                    let back = if k.code == 0x30 {
                        shift
                    } else {
                        matches!(k.code, 0x7b | 0x7e)
                    };
                    let n = controls.len();
                    let at = controls
                        .iter()
                        .position(|&a| Some(a) == card.focus)
                        .unwrap_or(0);
                    let next = controls[if back { (at + n - 1) % n } else { (at + 1) % n }];
                    card.focus = Some(next);
                    if let Some((_, r)) = g.launch_stops.iter().find(|(a, _)| *a == next) {
                        let top = (r.y - 3).max(0) as f64;
                        let bottom = (r.y + r.height + 3 - g.list.height).max(0) as f64;
                        self.help_scroll = self.help_scroll.max(bottom).min(top).clamp(0., g.limit);
                    }
                    return None;
                }
                _ => {}
            }
        }
        if self.detail.is_none() && !self.help {
            if !k.composing {
                match k.code {
                    0x24 | 0x4c if !k.repeat => {
                        return g
                            .rows
                            .iter()
                            .find(|&&i| self.selection.as_ref() == Some(&self.entries[i].key))
                            .copied()
                            .map(Row);
                    }
                    0x7d | 0x7e | 0x74 | 0x79 => {
                        let page = (g.list.height / g.line).max(1) as isize;
                        self.step(
                            g,
                            match k.code {
                                0x7d => 1,
                                0x7e => -1,
                                0x74 => -page,
                                _ => page,
                            },
                        );
                        return None;
                    }
                    0x30 => {
                        let at = self.filter as usize;
                        return Some(Filter(
                            super::Filter::ALL[(at + if shift { 3 } else { 1 }) % 4],
                        ));
                    }
                    _ => {}
                }
            }
            let old = self.query.value.clone();
            self.query.edit_key(view, k);
            if self.query.value != old {
                self.edited();
            }
            return None;
        }
        if let Some(input) = g.field
            && self.sending.is_none()
            && self.can_reply()
        {
            if matches!(k.code, 0x24 | 0x4c) && !shift && !k.composing {
                return (!k.repeat && self.ready_to_send()).then_some(Send);
            }
            if matches!(k.code, 0x74 | 0x79) {
                self.scroll(
                    g,
                    (g.list.height as f64 * 0.8) * if k.code == 0x74 { -1. } else { 1. },
                );
                return None;
            }
            if let Some(d) = self.draft_mut()
                && !d.editor.key(view, k, input, scale)
            {
                self.notice = Some("Reply is too long".into());
            }
        } else if !k.composing {
            let by = match k.code {
                0x7d => g.line as f64,
                0x7e => -f64::from(g.line),
                0x79 => g.list.height as f64,
                0x74 => -f64::from(g.list.height),
                0x7b if !k.repeat => return Some(self.esc()),
                0x24 | 0x4c
                    if !k.repeat
                        && self.detail.as_ref().is_some_and(|d| {
                            !d.confirm && d.item.alive && d.item.turn.is_none()
                        }) =>
                {
                    return Some(Visit);
                }
                _ => return None,
            };
            self.scroll(g, by)
        }
        None
    }
    pub fn input(
        &mut self,
        view: View,
        event: &Event,
        area: Rect,
        scale: f64,
        theme: &Theme,
    ) -> Outcome {
        use Action::*;
        let mut act = None;
        match event {
            Event::Command(n) => match Command::numbered(*n) {
                Some(Command::CloseTerminal | Command::AgentInbox) => act = Some(Close),
                Some(Command::Find) => {
                    self.launcher = None;
                    self.help = false;
                    self.detail = None;
                    self.composing = None;
                    self.query.select_all();
                }
                Some(Command::SelectAll) => {
                    if let Some(t) = self.task_mut() {
                        t.editor.select_all();
                    } else if self.detail.is_none() {
                        self.query.select_all();
                    } else if let Some(d) = self.draft_mut() {
                        d.editor.select_all();
                    }
                }
                _ => {}
            },
            Event::Key(k) if k.kind == Some(KeyKind::Down) => {
                let g = self.scene(area, scale, theme);
                act = self.key(view, k, &g, scale);
            }
            Event::Text(s) | Event::Paste(s) => self.insert(s, matches!(event, Event::Paste(_))),
            Event::Marked { text, selected } => {
                let field = if self.composing.is_some() {
                    self.task_mut()
                        .filter(|t| !t.picking() && !t.busy())
                        .map(|t| &mut t.editor.field)
                } else if self.help {
                    None
                } else if self.detail.is_none() {
                    Some(&mut self.query)
                } else if self.sending.is_none() && self.can_reply() {
                    self.draft_mut().map(|d| &mut d.editor.field)
                } else {
                    None
                };
                if let Some(f) = field {
                    f.composing = text.clone();
                    f.composing_cursor = *selected;
                }
            }
            Event::Mouse(m) => {
                let g = self.scene(area, scale, theme);
                let hit = g.hit(m.x, m.y);
                if let Some(input) = g.field
                    && let Some(t) = self.task_mut()
                    && !t.busy()
                    && t.editor.mouse(m, input, scale)
                {
                    self.pressed = None;
                    view.request_frame();
                    return Outcome::Stay;
                }
                if let Some(input) = g.field
                    && self.detail.is_some()
                    && let Some(d) = self.draft_mut()
                    && d.editor.mouse(m, input, scale)
                {
                    self.pressed = None;
                    view.request_frame();
                    return Outcome::Stay;
                }
                match m.kind {
                    MouseKind::Moved => {
                        window::set_pointer(match hit {
                            Some(Search | Answer | Write) => Pointer::Text,
                            Some(_) => Pointer::Link,
                            None => Pointer::Arrow,
                        });
                        if self.hover == hit {
                            return Outcome::Stay;
                        }
                        self.hover = hit;
                    }
                    MouseKind::Down if m.button == 0 => {
                        if matches!(hit, Some(Search | Filter(_) | Clear)) && g.feed.is_some() {
                            self.composing = None;
                            self.help = false;
                            self.launcher = None;
                            self.detail = None;
                            self.notice = None;
                        }
                        self.pressed = hit;
                        if !g.panel.contains(m.x, m.y) {
                            act = Some(Close);
                        } else if hit == Some(Search)
                            && let Some(input) = g.search
                        {
                            self.query.locate(
                                m.x,
                                input,
                                scale,
                                m.modifiers & modifiers::SHIFT != 0,
                                m.clicks,
                            );
                            self.query.dragging = true;
                        }
                    }
                    MouseKind::Dragged
                        if self.query.dragging
                            && let Some(input) = g.search =>
                    {
                        self.query.locate(m.x, input, scale, true, 1)
                    }
                    MouseKind::Up if m.button == 0 => {
                        self.query.dragging = false;
                        if self.pressed.take() == hit && m.clicks == 1 {
                            act = hit;
                        }
                    }
                    _ => {}
                }
            }
            Event::Copy if self.launcher.as_ref().is_some_and(|l| l.chosen.is_none()) => {
                act = Some(CopyMcp)
            }
            Event::Copy => {
                let selection = if let Some(t) = self.task() {
                    t.editor.field.selected_text()
                } else if self.detail.is_some() {
                    self.draft().and_then(|d| d.editor.field.selected_text())
                } else {
                    self.query.selected_text()
                };
                if let Some(s) = selection {
                    let _ = view.set_pasteboard_text(s);
                } else if self.detail.is_some() {
                    act = Some(Copy);
                }
            }
            Event::Scroll(s) => {
                let g = self.scene(area, scale, theme);
                if let Some((feed, line, limit)) = g.feed
                    && feed.contains(s.x, s.y)
                {
                    let by = -s.dy * if s.precise { scale } else { f64::from(line) };
                    self.scroll = (self.scroll + by).clamp(0., limit);
                    self.pressed = None;
                    self.hover = None;
                } else if let Some(t) = self.task_mut() {
                    if t.picking() && g.list.contains(s.x, s.y) && s.dy != 0. {
                        t.step(if s.dy > 0. { -1 } else { 1 });
                        self.pressed = None;
                    } else if let Some(r) = g.field
                        && r.contains(s.x, s.y)
                    {
                        t.editor.scroll(s.dy, s.precise, r, scale);
                    }
                } else if g.list.contains(s.x, s.y) {
                    self.scroll(
                        &g,
                        if s.precise {
                            -s.dy * scale
                        } else {
                            -s.dy * g.line as f64
                        },
                    );
                } else if let Some(field) = g.field
                    && field.contains(s.x, s.y)
                    && let Some(d) = self.draft()
                {
                    d.editor.scroll(s.dy, s.precise, field, scale);
                }
            }
            Event::Left => {
                self.hover = None;
                self.pressed = None;
                self.query.dragging = false;
                if let Some(t) = self.task_mut() {
                    t.editor.field.dragging = false;
                }
                if let Some(d) = self.draft_mut() {
                    d.editor.field.dragging = false;
                }
            }
            _ => return Outcome::Stay,
        }
        let result = act.map_or(Outcome::Stay, |a| self.act(view, a));
        view.request_frame();
        result
    }
}
