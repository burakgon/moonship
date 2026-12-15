use super::*;

// The layout computes the exact maximum scroll including fractional scales.
// Reveal a row even if it is outside the current set of pointer targets.
pub(super) fn reveal(scroll: &mut f64, scene: &Scene, step: f64, count: usize, row: usize) {
    let step = (step * scene.scale).round() / scene.scale;
    let height = step * count as f64 - scene.max_scroll;
    let top = row as f64 * step;
    *scroll = scroll.min(top).max(top + step - height).clamp(0., scene.max_scroll);
}

impl Viewer {
    fn bot_key(&mut self, view: View, key: &native::Key, read_only: bool) {
        // On an empty page Tab reaches setup actions such as Open folder.
        if self.pages.bots.form.is_none()
            && self.bar.as_ref().is_some_and(|bar| bar.projects.bots.is_empty())
            && self.action_key(view, key)
        {
            return;
        }
        let bots = &mut self.pages.bots;
        if key.code == 0x35 {
            if let Some(f) = &mut bots.form
                && let Some(picker) = f.choosing.take()
            {
                bots.keys = Some(Intent::Choose(picker));
                self.pages.scroll = 0.;
            } else if bots.form.is_some() || bots.confirming.is_some() {
                self.bot_action(view, Intent::Cancel);
            } else if bots.managing {
                self.bot_action(view, Intent::Done);
            } else if let Some(id) = bots.selected.clone() {
                self.bot_action(view, Intent::Back);
                self.pages.bots.keys = Some(Intent::Select(id));
            } else {
                self.pages.close();
            }
            return;
        }
        if read_only {
            return;
        }
        let submit = matches!(key.code, 0x24 | 0x4c) && key.modifiers & (modifiers::COMMAND | modifiers::CONTROL) != 0;
        let choosing = bots.form.as_ref().is_some_and(|f| f.choosing.is_some());
        let listing = bots.form.is_none() && bots.selected.is_none();
        if listing && (key.base == "n" || key.text == "+") {
            self.bot_action(view, Intent::New);
            return;
        }
        // A focused button owns Return, including the modified shortcut.
        if submit && !choosing && !listing && bots.keys.is_none() && (bots.form.is_some() || !bots.managing) {
            let intent = if bots.form.is_some() { Intent::Save } else { Intent::Run };
            self.bot_action(view, intent);
            return;
        }
        if matches!(key.code, 0x7e | 0x7d | 0x30 | 0x24 | 0x4c | 0x31)
            && (listing || choosing || key.code == 0x30 || bots.keys.is_some() || bots.managing && bots.form.is_none())
        {
            if key.code != 0x31 || !key.repeat {
                self.move_bot_focus(view, key, listing);
            }
            return;
        }
        if bots.keys.is_some() {
            return;
        }
        if let Some(f) = &mut bots.form
            && f.focus == Intent::Name
        {
            if matches!(key.code, 0x24 | 0x4c) {
                f.focus = Intent::Instructions;
            } else {
                f.name.edit_key(view, key);
            }
        } else if let Some(r) = self.page_scene().and_then(|s| s.editor)
            && let Some(e) = self.pages.bots.editor()
        {
            e.key(view, key, r, self.glyphs.scale);
        }
    }

    fn move_bot_focus(&mut self, view: View, key: &native::Key, listing: bool) {
        let Some(scene) = self.page_scene() else { return };
        let Some(bar) = &self.bar else { return };
        let p = &mut self.pages;
        let bots = &mut p.bots;
        let activate = matches!(key.code, 0x24 | 0x4c | 0x31);
        if listing {
            let rows = &bar.projects.bots;
            if rows.is_empty() {
                if activate && Bots::can_create(bar) {
                    self.bot_action(view, Intent::New);
                }
                return;
            }
            let index = rows
                .iter()
                .position(|b| matches!(&bots.keys,Some(Intent::Select(id)) if id==&b.id));
            let Some((i, _)) = selection(key, index, rows.len()) else {
                return;
            };
            let i = if activate { index.unwrap_or(0) } else { i };
            reveal(&mut p.scroll, &scene, 58., rows.len(), i);
            let choice = Intent::Select(rows[i].id.clone());
            if activate {
                self.bot_action(view, choice);
            } else {
                bots.keys = Some(choice);
            }
            return;
        }
        if let Some(form) = &bots.form
            && let Some(picker) = form.choosing
        {
            let current = match &bots.keys {
                Some(Intent::Pick(_, value)) => value.as_str(),
                _ => picker.selected(form),
            };
            let count = picker.count(bar);
            let index = (0..count).find(|&i| picker.key(bar, i) == current);
            let Some((i, _)) = selection(key, index, count) else {
                return;
            };
            let i = if activate { index.unwrap_or(0) } else { i };
            reveal(&mut p.scroll, &scene, 36., count, i);
            let choice = Intent::Pick(picker, picker.key(bar, i).to_owned());
            if activate {
                self.bot_action(view, choice);
            } else {
                bots.keys = Some(choice);
            }
            return;
        }
        // Use exactly the actions currently on screen. A stale focused
        // button must never approve a different action after a refresh.
        let choices: Vec<_> = scene
            .hits
            .iter()
            .filter_map(|(action, _)| match action {
                Action::Bot(Intent::Select(_)) => None,
                Action::Bot(intent) => Some(intent),
                _ => None,
            })
            .collect();
        let normal = bots
            .form
            .as_ref()
            .map(|f| &f.focus)
            .or_else(|| (!bots.managing).then_some(&Intent::Message));
        let current = bots.keys.as_ref().or(normal);
        let index = choices.iter().position(|&intent| Some(intent) == current);
        if activate {
            if let Some(i) = index {
                self.bot_action(view, choices[i].clone());
            }
            return;
        }
        if let Some((i, _)) = selection(key, index, choices.len()) {
            if let Some(field) = bots.field() {
                field.dragging = false;
                field.clear_composing();
            }
            let intent = choices[i];
            match intent {
                Intent::Name | Intent::Instructions | Intent::Message => {
                    bots.keys = None;
                    if let Some(f) = &mut bots.form {
                        f.focus = intent.clone();
                    }
                }
                _ => bots.keys = Some(intent.clone()),
            }
        }
    }

    pub(in super::super) fn bot_input(&mut self, view: View, event: &Event) -> bool {
        let scale = self.glyphs.scale;
        let read_only = self
            .pages
            .pending
            .as_ref()
            .is_some_and(|r| !matches!(r.job, Job::Bot(Change::History(_))));
        match event {
            Event::Mouse(m) => {
                if m.kind == MouseKind::Moved || read_only {
                    return false;
                }
                let Some(scene) = self.page_scene() else { return false };
                let bots = &mut self.pages.bots;
                if m.kind == MouseKind::Down {
                    bots.keys = None;
                }
                if let Some(r) = scene.name
                    && let Some(form) = &mut bots.form
                    && m.button == 0
                {
                    let drag = form.name.dragging && m.kind == MouseKind::Dragged;
                    if m.kind == MouseKind::Up && form.name.dragging {
                        form.name.dragging = false;
                        return true;
                    }
                    if drag || m.kind == MouseKind::Down && r.contains(m.x, m.y) {
                        if form.choosing.take().is_some() {
                            self.pages.scroll = 0.;
                        }
                        form.focus = Intent::Name;
                        form.name
                            .locate(m.x, r, scale, drag || m.modifiers & modifiers::SHIFT != 0, m.clicks);
                        form.name.dragging = true;
                        return true;
                    }
                }
                if let Some(r) = scene.editor {
                    if let Some(form) = &mut bots.form
                        && m.kind == MouseKind::Down
                        && r.contains(m.x, m.y)
                    {
                        form.focus = Intent::Instructions;
                    }
                    if let Some(e) = bots.editor()
                        && e.mouse(m, r, scale)
                    {
                        return true;
                    }
                }
                false
            }
            Event::Scroll(s) => {
                if !self.page_rect().contains(s.x, s.y) {
                    return false;
                }
                let Some(scene) = self.page_scene() else { return false };
                let bots = &mut self.pages.bots;
                if let Some(r) = scene.editor
                    && r.contains(s.x, s.y)
                {
                    if let Some(f) = &bots.form {
                        f.instructions.scroll(s.dy, s.precise, r, scale);
                    } else if let Some(e) = &bots.message {
                        e.scroll(s.dy, s.precise, r, scale);
                    }
                } else if let Some((area, max)) = scene.history
                    && area.contains(s.x, s.y)
                {
                    bots.history_scroll =
                        (bots.history_scroll + s.dy * if s.precise { 1. } else { 34. }).clamp(0., max);
                } else {
                    return false;
                }
                true
            }
            Event::Key(k) if k.kind == Some(KeyKind::Down) => {
                self.bot_key(view, k, read_only);
                true
            }
            Event::Command(n) => match Command::numbered(*n) {
                Some(Command::SelectAll | Command::Find) => {
                    if let Some(f) = self.pages.bots.field() {
                        f.select_all();
                    }
                    true
                }
                _ => false,
            },
            Event::Text(s) | Event::Paste(s) => {
                if read_only {
                    return true;
                }
                let bots = &mut self.pages.bots;
                if let Some(e) = bots.editor() {
                    e.field.clear_composing();
                    e.insert(s);
                } else if let Some(f) = bots.field() {
                    f.clear_composing();
                    f.insert(s, matches!(event, Event::Paste(_)));
                }
                true
            }
            Event::Marked { text, selected } => {
                if let Some(f) = self.pages.bots.field() {
                    f.composing = text.clone();
                    f.composing_cursor = *selected;
                }
                true
            }
            Event::Copy => {
                if let Some(f) = self.pages.bots.field()
                    && let Some(s) = f.selected_text()
                {
                    let _ = view.set_pasteboard_text(s);
                }
                if std::mem::take(&mut self.copy_wanted) {
                    reply_text(&view.pasteboard_text().unwrap_or_default());
                }
                true
            }
            Event::Focus(false) | Event::Left | Event::Resized { .. } => {
                if let Some(f) = self.pages.bots.field() {
                    f.dragging = false;
                }
                false
            }
            _ => false,
        }
    }
}
