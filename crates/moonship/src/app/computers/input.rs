//! Keyboard, composition, clipboard and pointer events in the Computers overlay.
use super::*;

impl Map {
    fn handle_edit_key(&mut self, view: View, key: &Key) -> Option<Action> {
        let Mode::Edit(e) = &mut self.mode else {
            return None;
        };
        let shift = key.modifiers & modifiers::SHIFT != 0;
        let ctrl = key.modifiers & modifiers::CONTROL != 0;
        let opt = key.modifiers & modifiers::OPTION != 0;
        let cmd = key.modifiers & modifiers::COMMAND != 0;
        let word_mod = if cfg!(target_os = "linux") { ctrl || opt } else { opt };

        if key.composing {
            if !key.text.is_empty() {
                e.clear_composing();
                if e.active_field_mut().insert(&key.text, false) {
                    self.clear_feedback();
                }
            }
            return None;
        }

        match key.code {
            KEY_ESCAPE => return Some(Action::Cancel),
            KEY_TAB => {
                e.clear_composing();
                if !e.saved {
                    e.focus = match e.focus {
                        FieldKind::Name => FieldKind::Route,
                        FieldKind::Route => FieldKind::Name,
                    };
                    if !e.active_field().value.is_empty() {
                        e.active_field_mut().select_all();
                    }
                }
                return None;
            }
            KEY_RETURN | KEY_KP_ENTER => {
                e.clear_composing();
                if !e.saved && e.focus == FieldKind::Name {
                    e.focus = FieldKind::Route;
                    if !e.route.value.is_empty() {
                        e.route.select_all();
                    }
                    return None;
                }
                return Some(Action::Save);
            }
            KEY_BACKSPACE => {
                e.clear_composing();
                if e.active_field_mut().backspace(word_mod, cmd) {
                    self.clear_feedback();
                }
                return None;
            }
            KEY_FORWARD_DELETE => {
                e.clear_composing();
                if e.active_field_mut().delete_forward(word_mod, cmd) {
                    self.clear_feedback();
                }
                return None;
            }
            KEY_LEFT => {
                e.clear_composing();
                e.active_field_mut().move_left(shift, word_mod && !cmd, cmd);
                return None;
            }
            KEY_RIGHT => {
                e.clear_composing();
                e.active_field_mut().move_right(shift, word_mod && !cmd, cmd);
                return None;
            }
            KEY_HOME => {
                e.clear_composing();
                e.active_field_mut().set_cursor(0, shift);
                return None;
            }
            KEY_END => {
                e.clear_composing();
                let len = e.active_field().value.len();
                e.active_field_mut().set_cursor(len, shift);
                return None;
            }
            KEY_UP => {
                e.clear_composing();
                if !e.saved && e.focus == FieldKind::Route {
                    e.focus = FieldKind::Name;
                    let len = e.name.value.len();
                    e.name.set_cursor(len, false);
                } else {
                    e.active_field_mut().set_cursor(0, shift);
                }
                return None;
            }
            KEY_DOWN => {
                e.clear_composing();
                if !e.saved && e.focus == FieldKind::Name {
                    e.focus = FieldKind::Route;
                    let len = e.route.value.len();
                    e.route.set_cursor(len, false);
                } else {
                    let len = e.active_field().value.len();
                    e.active_field_mut().set_cursor(len, shift);
                }
                return None;
            }
            _ => {}
        }

        let base = key.base.to_ascii_lowercase();
        if ctrl && !cmd {
            if cfg!(target_os = "linux") {
                match base.as_str() {
                    "a" => {
                        e.clear_composing();
                        e.active_field_mut().select_all();
                        return None;
                    }
                    "c" => {
                        if let Some(sel) = e.active_field().selected_text() {
                            let _ = view.set_pasteboard_text(sel);
                        }
                        return None;
                    }
                    "x" => {
                        if let Some(sel) = e.active_field().selected_text().map(ToOwned::to_owned) {
                            let _ = view.set_pasteboard_text(&sel);
                            e.active_field_mut().delete_selection();
                            self.clear_feedback();
                        }
                        return None;
                    }
                    "v" => {
                        #[cfg(target_os = "linux")]
                        view.read_paste();
                        #[cfg(target_os = "macos")]
                        if let Some(text) = view.pasteboard_text() {
                            e.clear_composing();
                            if e.active_field_mut().insert(&text, true) {
                                self.clear_feedback();
                            }
                        }
                        return None;
                    }
                    "u" => {
                        e.clear_composing();
                        if e.active_field_mut().backspace(false, true) {
                            self.clear_feedback();
                        }
                        return None;
                    }
                    "k" => {
                        e.clear_composing();
                        if e.active_field_mut().delete_forward(false, true) {
                            self.clear_feedback();
                        }
                        return None;
                    }
                    "w" => {
                        e.clear_composing();
                        if e.active_field_mut().backspace(true, false) {
                            self.clear_feedback();
                        }
                        return None;
                    }
                    _ => return None,
                }
            } else {
                match base.as_str() {
                    "a" => {
                        e.clear_composing();
                        e.active_field_mut().set_cursor(0, shift);
                        return None;
                    }
                    "e" => {
                        e.clear_composing();
                        let len = e.active_field().value.len();
                        e.active_field_mut().set_cursor(len, shift);
                        return None;
                    }
                    "u" => {
                        e.clear_composing();
                        if e.active_field_mut().backspace(false, true) {
                            self.clear_feedback();
                        }
                        return None;
                    }
                    "k" => {
                        e.clear_composing();
                        if e.active_field_mut().delete_forward(false, true) {
                            self.clear_feedback();
                        }
                        return None;
                    }
                    "w" => {
                        e.clear_composing();
                        if e.active_field_mut().backspace(true, false) {
                            self.clear_feedback();
                        }
                        return None;
                    }
                    "h" => {
                        e.clear_composing();
                        if e.active_field_mut().backspace(false, false) {
                            self.clear_feedback();
                        }
                        return None;
                    }
                    "d" => {
                        e.clear_composing();
                        if e.active_field_mut().delete_forward(false, false) {
                            self.clear_feedback();
                        }
                        return None;
                    }
                    _ => return None,
                }
            }
        }

        if cmd && !ctrl && base == "x" {
            if let Some(sel) = e.active_field().selected_text().map(ToOwned::to_owned) {
                let _ = view.set_pasteboard_text(&sel);
                e.active_field_mut().delete_selection();
                self.clear_feedback();
            }
            return None;
        }

        if !cmd && !ctrl && !key.text.is_empty() {
            e.clear_composing();
            if e.active_field_mut().insert(&key.text, false) {
                self.clear_feedback();
            }
        }
        None
    }

    fn handle_list_key(&mut self, key: &Key, shown: usize) -> Option<Action> {
        let mods = key.modifiers & (modifiers::COMMAND | modifiers::CONTROL | modifiers::OPTION);
        match key.code {
            KEY_ESCAPE => return Some(Action::Close),
            KEY_RETURN | KEY_KP_ENTER => {
                if self.hosts.is_empty() {
                    return Some(Action::Add);
                }
                if self.hosts.get(self.cursor).is_some_and(|h| h.state != "incoming") {
                    return Some(Action::Open(self.cursor));
                }
            }
            KEY_UP if mods == 0 => {
                self.cursor = self.cursor.saturating_sub(1);
                self.sync_scroll(shown);
            }
            KEY_DOWN if mods == 0 => {
                self.cursor = (self.cursor + 1).min(self.hosts.len().saturating_sub(1));
                self.sync_scroll(shown);
            }
            KEY_HOME if mods == 0 => {
                self.cursor = 0;
                self.sync_scroll(shown);
            }
            KEY_END if mods == 0 => {
                self.cursor = self.hosts.len().saturating_sub(1);
                self.sync_scroll(shown);
            }
            KEY_PAGE_UP if mods == 0 => {
                self.cursor = self.cursor.saturating_sub(shown.max(1));
                self.sync_scroll(shown);
            }
            KEY_PAGE_DOWN if mods == 0 => {
                self.cursor = (self.cursor + shown.max(1)).min(self.hosts.len().saturating_sub(1));
                self.sync_scroll(shown);
            }
            KEY_SPACE if mods == 0 && !self.hosts.is_empty() => {
                return Some(Action::Toggle(self.cursor));
            }
            KEY_BACKSPACE | KEY_FORWARD_DELETE if mods == 0 => {
                if self.hosts.get(self.cursor).is_some_and(|h| h.state != "incoming") {
                    return Some(Action::Remove(self.cursor));
                }
            }
            _ if mods == 0 => {
                if key.base.eq_ignore_ascii_case("p") {
                    return Some(Action::Phone);
                }
                if key.characters == "+" || key.base.eq_ignore_ascii_case("a") {
                    return Some(Action::Add);
                }
                if key.characters == " " && !self.hosts.is_empty() {
                    return Some(Action::Toggle(self.cursor));
                }
                if key.base.eq_ignore_ascii_case("e") && self.hosts.get(self.cursor).is_some_and(|h| h.state != "incoming") {
                    return Some(Action::Edit(self.cursor));
                }
            }
            _ => {}
        }
        None
    }

    fn sync_scroll(&mut self, shown: usize) {
        if shown == 0 || self.hosts.is_empty() {
            self.scroll = 0;
            return;
        }
        let max_first = self.hosts.len().saturating_sub(shown);
        if self.cursor < self.scroll {
            self.scroll = self.cursor;
        } else if self.cursor >= self.scroll + shown {
            self.scroll = self.cursor + 1 - shown;
        }
        self.scroll = self.scroll.min(max_first);
    }

    fn field_hit_pos(&self, rect: Rect, field: &TextField, x: f64, scale: f64) -> usize {
        let pad = (10.0 * scale).round() as i32;
        let text_x = rect.x + pad;
        let room = (rect.width - 2 * pad).max(1);
        let rel = (x.round() as i32 - text_x).max(0);
        let view = field_viewport(&self.metrics, &field.value, field.cursor, room, scale);
        let slice = &field.value[view.start..view.end];
        let mut best_pos = view.start;
        let mut best_dist = rel;
        for (i, ch) in slice.char_indices() {
            let next = i + ch.len_utf8();
            let w = self.metrics.width_px(&slice[..next], scale, false);
            let dist = (w - rel).abs();
            if dist <= best_dist {
                best_dist = dist;
                best_pos = view.start + next;
            }
        }
        best_pos
    }

    fn handle_mouse(&mut self, view: View, m: &Mouse, size: (usize, usize), scale: f64) -> (bool, Option<Action>) {
        let scene = self.scene(size, scale);
        let hit = scene
            .hits
            .iter()
            .rev()
            .find(|(_, rect, _)| rect.contains(m.x, m.y))
            .map(|(a, r, _)| (*a, *r));
        let hit_action = hit.map(|(a, _)| a);

        if m.kind == MouseKind::Moved {
            if self.hover == hit_action {
                return (true, None);
            }
            self.hover = hit_action;
            return (true, None);
        }

        if m.button != 0 {
            return (true, None);
        }

        match m.kind {
            MouseKind::Down => {
                if !scene.frame.contains(m.x, m.y) {
                    return (false, None);
                }
                if self.pending.is_none()
                    && let Mode::Edit(_) = &self.mode
                    && let Some((action @ (Action::Name | Action::Address), rect)) = hit
                {
                    let kind = if action == Action::Name { FieldKind::Name } else { FieldKind::Route };
                    let locked = matches!(&self.mode, Mode::Edit(e) if e.saved && kind == FieldKind::Name);
                    if !locked {
                        let pos = if let Mode::Edit(e) = &self.mode {
                            self.field_hit_pos(rect, e.field(kind), m.x, scale)
                        } else {
                            0
                        };
                        if let Mode::Edit(e) = &mut self.mode {
                            e.clear_composing();
                            let switched = e.focus != kind;
                            e.focus = kind;
                            let shift = m.modifiers & modifiers::SHIFT != 0;
                            if m.clicks >= 3 {
                                e.active_field_mut().select_all();
                                e.dragging = None;
                            } else if m.clicks == 2 {
                                e.active_field_mut().select_word_at(pos);
                                e.dragging = None;
                            } else {
                                e.active_field_mut().set_cursor(pos, shift && !switched);
                                e.dragging = Some(kind);
                            }
                        }
                        self.pressed = None;
                        self.hover = hit_action;
                        self.update_ime_cursor(view, &scene);
                        return (true, None);
                    }
                }
                if let Mode::Edit(e) = &mut self.mode {
                    e.dragging = None;
                }
                self.pressed = hit_action.filter(|&action| self.enabled(action));
                self.hover = hit_action;
            }
            MouseKind::Dragged => {
                if self.pending.is_none()
                    && let Mode::Edit(e) = &self.mode
                    && let Some(kind) = e.dragging
                {
                    let target_action = if kind == FieldKind::Name { Action::Name } else { Action::Address };
                    if let Some((_, rect, _)) = scene.hits.iter().find(|(a, _, _)| *a == target_action) {
                        let pos = self.field_hit_pos(*rect, e.field(kind), m.x, scale);
                        if let Mode::Edit(e) = &mut self.mode {
                            e.active_field_mut().set_cursor(pos, true);
                        }
                    }
                }
                self.hover = hit_action;
            }
            MouseKind::Up => {
                if let Mode::Edit(e) = &mut self.mode {
                    e.dragging = None;
                }
                let pressed = self.pressed.take();
                self.hover = hit_action;
                if pressed.is_some() && pressed == hit_action {
                    let choose = match hit_action {
                        Some(Action::Select(i)) if m.clicks >= 2 => {
                            if self.hosts.get(i).is_some_and(|h| h.state != "incoming") {
                                Some(Action::Open(i))
                            } else {
                                Some(Action::Select(i))
                            }
                        }
                        other => other,
                    };
                    return (true, choose);
                }
            }
            MouseKind::Moved => unreachable!(),
        }
        (true, None)
    }

    fn update_ime_cursor(&self, view: View, scene: &Scene) {
        let Mode::Edit(e) = &self.mode else {
            return;
        };
        let target = if e.focus == FieldKind::Name && !e.saved {
            Action::Name
        } else {
            Action::Address
        };
        let Some((_, rect, _)) = scene.hits.iter().find(|(a, _, _)| *a == target) else {
            return;
        };
        let pad = (10.0 * scene.scale).round() as i32;
        let room = (rect.width - 2 * pad).max(1);
        let field = e.active_field();
        let (display, display_cursor) = display_with_composing(&field.value, field.cursor, &e.composing, e.composing_cursor);
        let vp = field_viewport(&self.metrics, &display, display_cursor, room, scene.scale);
        let cx = rect.x + pad + self.metrics.width_px(&display[vp.start..display_cursor], scene.scale, false);
        let ch = (18.0 * scene.scale).round() as i32;
        let cy = rect.y + (rect.height - ch) / 2;
        view.set_text_cursor(cx.max(0) as usize, cy.max(0) as usize, 2, ch.max(1) as usize);
    }

    pub fn input(&mut self, view: View, event: &Event, size: (usize, usize), scale: f64) -> bool {
        let mut choose = None;
        match event {
            Event::Key(key) if key.kind == Some(KeyKind::Down) => {
                if self.pending.is_some() && !matches!(self.mode, Mode::Phone(_)) {
                    if key.code == KEY_ESCAPE && matches!(self.mode, Mode::List) {
                        return false;
                    }
                    return true;
                }
                match &self.mode {
                    Mode::Edit(_) => choose = self.handle_edit_key(view, key),
                    Mode::Phone(result) => {
                        choose = match key.code {
                            KEY_ESCAPE => Some(Action::Cancel),
                            KEY_TAB | KEY_LEFT | KEY_RIGHT => {
                                result.as_ref().as_ref().ok().map(|card| {
                                    Action::PhoneNetwork(card.next(
                                        key.code != KEY_LEFT
                                            && key.modifiers & modifiers::SHIFT == 0,
                                    ))
                                })
                            }
                            KEY_RETURN | KEY_KP_ENTER if result.is_err() => Some(Action::Phone),
                            _ if key.base.eq_ignore_ascii_case("r") => Some(Action::Phone),
                            _ => None,
                        };
                    }
                    Mode::ConfirmRemove { .. } => match key.code {
                        KEY_ESCAPE => choose = Some(Action::Cancel),
                        KEY_RETURN | KEY_KP_ENTER => choose = Some(Action::ConfirmRemove),
                        _ => {}
                    },
                    Mode::List => {
                        let shown = self.scene(size, scale).rows.len().max(1);
                        choose = self.handle_list_key(key, shown);
                    }
                }
            }
            Event::Text(text) => {
                if self.pending.is_some() {
                    return true;
                }
                if let Mode::Edit(e) = &mut self.mode {
                    e.clear_composing();
                    if e.active_field_mut().insert(text, false) {
                        self.clear_feedback();
                    }
                }
            }
            Event::Paste(text) => {
                if self.pending.is_some() {
                    return true;
                }
                if let Mode::Edit(e) = &mut self.mode {
                    e.clear_composing();
                    if e.active_field_mut().insert(text, true) {
                        self.clear_feedback();
                    }
                }
            }
            Event::Marked { text, selected } => {
                if self.pending.is_some() {
                    return true;
                }
                if let Mode::Edit(e) = &mut self.mode {
                    e.composing = text.clone();
                    e.composing_cursor = *selected;
                }
            }
            Event::Copy => match &self.mode {
                Mode::Edit(e) => {
                    let text = e.active_field().selected_text().filter(|s| !s.is_empty());
                    if let Some(sel) = text {
                        let _ = view.set_pasteboard_text(sel);
                    }
                }
                Mode::List => {
                    if let Some(h) = self.hosts.get(self.cursor)
                        && view.set_pasteboard_text(&h.route).is_ok()
                    {
                        self.set_info(format!("Copied SSH route for {}", h.name));
                    }
                }
                Mode::Phone(_) => choose = Some(Action::CopyCard),
                Mode::ConfirmRemove { .. } => {}
            },
            Event::Command(n) => {
                if self.pending.is_none()
                    && Command::numbered(*n) == Some(Command::SelectAll)
                    && let Mode::Edit(e) = &mut self.mode
                {
                    e.clear_composing();
                    e.active_field_mut().select_all();
                }
            }
            Event::Scroll(s) if matches!(self.mode, Mode::List) && !self.hosts.is_empty() => {
                let delta = if s.precise { -s.dy / 28.0 } else { -s.dy };
                self.scroll_accum += delta;
                let step = self.scroll_accum.trunc() as isize;
                self.scroll_accum -= step as f64;
                if step != 0 {
                    let shown = self.scene(size, scale).rows.len().max(1);
                    let max_idx = self.hosts.len().saturating_sub(1) as isize;
                    self.cursor = (self.cursor as isize + step).clamp(0, max_idx) as usize;
                    self.sync_scroll(shown);
                } else {
                    return true;
                }
            }
            Event::Mouse(m) => {
                let (stay, picked) = self.handle_mouse(view, m, size, scale);
                if !stay {
                    return false;
                }
                choose = picked;
                if m.kind == MouseKind::Moved && choose.is_none() {
                    view.request_frame();
                    return true;
                }
            }
            _ => return true,
        }

        let keep = choose.is_none_or(|a| self.act(view, a));
        if keep && matches!(self.mode, Mode::Edit(_)) {
            let scene = self.scene(size, scale);
            self.update_ime_cursor(view, &scene);
        }
        view.request_frame();
        keep
    }
}
