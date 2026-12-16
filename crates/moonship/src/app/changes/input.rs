use super::{
    Action, Changes, Modal, Outcome,
    layout::{Geometry, ITEM, LINE, Scene},
};
use crate::app::{menus::Command, renderer::Mark, theme::Theme};
use desktop::window::{self, Event, Key, KeyKind, MouseKind, Pointer, View, modifiers};

impl Changes {
    fn geometry(&self, surface: super::Surface, scale: f64) -> Geometry {
        let mut g = Geometry::new(surface, scale, self.detail);
        if self.tab_close.is_some() {
            let delta = g.header.height - (39.0 * scale).round() as i32;
            g.header.height -= delta;
            g.code.y -= delta;
            g.code.height += delta;
            if surface.inspector.is_none() {
                g.list_top -= delta;
                g.list.y -= delta;
                g.list.height += delta;
            }
        }
        g
    }
    pub fn draw(
        &mut self,
        view: View,
        surface: super::Surface,
        scale: f64,
        theme: &Theme,
        over: &mut Vec<Mark<'_>>,
    ) {
        let g = self.geometry(surface, scale);
        self.fit(g);
        let scene = self.scene(g, theme);
        if let Some(r) = scene.cursor {
            view.set_text_cursor(
                r.x.max(0) as usize,
                r.y.max(0) as usize,
                r.width as usize,
                r.height as usize,
            )
        }
        over.extend(scene.marks);
    }
    pub fn describe(&self, surface: super::Surface, scale: f64, theme: &Theme) -> String {
        let g = self.geometry(surface, scale);
        let mut s = self.scene(g, theme).describe(self.id, g.panel);
        if let Some((version, rect)) = self.patch_version(g) {
            s += &format!("change-version {} {rect}\n", version.to_ascii_lowercase().replace(' ', "-"));
        }
        if self.find.open {
            s += &format!(
                "matches status {} {} {}\n",
                g.code,
                self.find.status(),
                self.find.progress().unwrap_or_default()
            );
        }
        s
    }

    fn change_file(&mut self, view: View, g: Geometry, direction: isize) {
        if self.filtered.is_empty() {
            return;
        }
        let at = self
            .current()
            .unwrap_or(0)
            .saturating_add_signed(direction)
            .min(self.filtered.len() - 1);
        let page = g.page(true).max(1.);
        self.files_scroll = self
            .files_scroll
            .clamp((at as f64 + 1. - page).max(0.), at as f64);
        self.choose(view, at, false)
    }

    fn move_line(&mut self, g: Geometry, direction: isize, extend: bool) {
        let Some(d) = &self.diff else { return };
        let start = self.top_line();
        let line = self
            .selected
            .map_or(start, |i| i.saturating_add_signed(direction))
            .min(d.lines.len() - 1);
        self.select(line, extend);
        let row = self.row_for_line(self.selected.unwrap_or(line));
        self.scroll = self.scroll.clamp(
            (row as f64 + 1. - g.page(false).max(1.)).max(0.),
            row as f64,
        );
    }
    fn text(&mut self, view: View, text: &str, pasted: bool) {
        if !self.searching && !self.find.typing {
            return;
        }
        let f = self.input_field();
        f.clear_composing();
        if f.insert(text, pasted) {
            self.query_changed(view)
        }
    }
    fn input_field(&mut self) -> &mut super::TextField {
        if self.find.typing {
            &mut self.find.field
        } else {
            &mut self.filter
        }
    }
    fn query_changed(&mut self, view: View) {
        if self.find.typing {
            self.scan(view)
        } else {
            self.filter_changed(view)
        }
    }
    fn focus_search(&self, g: Geometry) -> Action {
        if self.file.is_some() && (!g.narrow || self.detail) && !self.searching {
            Action::Find
        } else {
            Action::Search
        }
    }

    fn key(&mut self, view: View, key: &Key, g: Geometry) -> Option<Action> {
        use Action::*;
        let held = key.modifiers;
        let shift = held & modifiers::SHIFT != 0;
        let cmd = held & modifiers::COMMAND != 0;
        let ctrl = held & modifiers::CONTROL != 0;
        let word = held & modifiers::OPTION != 0 || cfg!(target_os = "linux") && ctrl;
        let primary = cmd || cfg!(target_os = "linux") && ctrl;
        if self.modal == Modal::History {
            return self
                .history
                .key(view, key, g.history(self.history.rows()).page);
        }
        if self.modal == Modal::Notes {
            if key.composing {
                return None;
            }
            let r = &mut self.review;
            return match key.code {
                0x35 => Some(Cancel),
                0x7e => {
                    r.at = r.at.saturating_sub(1);
                    None
                }
                0x7d => {
                    r.at = (r.at + 1).min(r.notes.len().saturating_sub(1));
                    None
                }
                0x24 | 0x4c if !key.repeat && primary && !r.notes.is_empty() => Some(Draft),
                0x24 | 0x4c if !key.repeat && !r.notes.is_empty() => Some(Edit(r.at)),
                0x33 | 0x75 if !key.repeat && !r.notes.is_empty() => Some(Remove(r.at)),
                _ if primary && key.base.eq_ignore_ascii_case("z") => Some(Undo),
                _ => None,
            };
        }
        if key.composing {
            if self.modal == Modal::None {
                self.text(view, &key.text, false)
            }
            return None;
        }
        if self.modal != Modal::None {
            return match key.code {
                0x35 => Some(Cancel),
                0x24 | 0x4c if !key.repeat => Some(if self.modal == Modal::Confirm {
                    Confirm
                } else {
                    Agent(self.agent)
                }),
                0x7e if self.modal == Modal::Agent => Some(Earlier),
                0x7d if self.modal == Modal::Agent => Some(Later),
                _ => None,
            };
        }
        if key.code == 0x35 {
            if self.find.open {
                return Some(EndFind);
            }
            if self.searching {
                if self.filter.value.is_empty() {
                    self.searching = false;
                    return None;
                }
                return Some(Clear);
            }
            return Some(if g.narrow && self.detail {
                Files
            } else {
                Close
            });
        }
        if self.busy() {
            return None;
        }
        let base = key.base.to_ascii_lowercase();
        if primary {
            match base.as_str() {
                "f" => return Some(self.focus_search(g)),
                "r" => return Some(Refresh),
                "g" if self.find.open => return Some(if shift { PrevMatch } else { NextMatch }),
                "a" if self.searching || self.find.typing => {
                    self.input_field().select_all();
                    return None;
                }
                "x" | "c" if self.searching || self.find.typing => {
                    if let Some(t) = self.input_field().selected_text()
                        && view.set_pasteboard_text(t).is_ok()
                        && base == "x"
                    {
                        self.input_field().delete_selection();
                        self.query_changed(view)
                    }
                    return None;
                }
                "c" => return Some(Copy),
                #[cfg(target_os = "linux")]
                "v" if self.searching || self.find.typing => {
                    view.read_paste();
                    return None;
                }
                _ => {}
            }
        }
        if self.searching || self.find.typing {
            let finding = self.find.typing;
            let f = self.input_field();
            match key.code {
                0x33 => {
                    if f.backspace(word, cmd) {
                        self.query_changed(view)
                    }
                }
                0x75 => {
                    if f.delete_forward(word, cmd) {
                        self.query_changed(view)
                    }
                }
                0x7b => f.move_left(shift, word, cmd),
                0x7c => f.move_right(shift, word, cmd),
                0x73 => f.set_cursor(0, shift),
                0x77 => f.set_cursor(f.value.len(), shift),
                0x24 | 0x4c | 0x7d | 0x7e if finding => {
                    return Some(if shift || key.code == 0x7e {
                        PrevMatch
                    } else {
                        NextMatch
                    });
                }
                0x30 if finding => return Some(EndFind),
                0x7e => self.change_file(view, g, -1),
                0x7d => self.change_file(view, g, 1),
                0x24 | 0x4c | 0x30 => {
                    self.searching = false;
                    return self.current().map(File);
                }
                _ if !primary && !ctrl => self.text(view, &key.text, false),
                _ => {}
            }
            return None;
        }
        if primary || ctrl {
            return None;
        }
        let forward = matches!(key.code, 0x7d | 0x79);
        let by = if forward { 1 } else { -1 };
        match key.code {
            0x24 | 0x4c | 0x7c if !self.detail => return self.current().map(File),
            0x7b if self.detail => return Some(Files),
            0x30 if self.detail => return Some(Files),
            0x30 => return self.current().map(File),
            0x7e | 0x7d if self.detail => self.move_line(g, by, shift),
            0x7e | 0x7d => self.change_file(view, g, by),
            0x74 | 0x79 if self.detail => self.scroll += by as f64 * (g.page(false) - 1.).max(1.),
            0x74 | 0x79 => {
                self.change_file(view, g, by * (g.page(true).floor() as isize - 1).max(1))
            }
            0x73 | 0x77 if self.detail => {
                self.scroll = if key.code == 0x73 {
                    0.
                } else {
                    self.display.bands.len() as f64
                }
            }
            0x73 => self.change_file(view, g, isize::MIN),
            0x77 => self.change_file(view, g, isize::MAX),
            _ if !key.repeat => match base.as_str() {
                "[" => return Some(Previous),
                "]" => return Some(Next),
                "c" if self.diff.is_some() && (!g.narrow || self.detail) => return Some(Comment),
                "n" if !self.review.notes.is_empty() => return Some(Notes),
                "h" => return Some(History),
                "s" if self.diff.is_some()
                    && !self.call.historical()
                    && (!g.narrow || self.detail) =>
                {
                    return Some(Stage);
                }
                "a" if self.diff.is_some() && (!g.narrow || self.detail) => return Some(Draft),
                "r" => return Some(Refresh),
                "/" => return Some(Search),
                _ if !key.text.is_empty() && !self.detail => {
                    self.searching = true;
                    self.text(view, &key.text, false)
                }
                _ => {}
            },
            _ => {}
        }
        None
    }

    fn hit(&self, g: Geometry, theme: &Theme, x: f64, y: f64) -> Option<Action> {
        let scene: Scene = self.scene(g, theme);
        scene.hit(x, y)
    }

    pub(super) fn pointer(&mut self, view: View, m: &window::Mouse, g: Geometry, theme: &Theme) -> Outcome {
        use Action::*;
        let hit = self.hit(g, theme, m.x, m.y);
        let mut action = None;
        match m.kind {
            MouseKind::Moved => {
                window::set_pointer(match hit {
                    Some(Search | Find | HistoryFilter | Body | Message) => Pointer::Text,
                    Some(_) => Pointer::Link,
                    None => Pointer::Arrow,
                });
                if self.hovering == hit {
                    return Outcome::Stay;
                }
                self.hovering = hit;
            }
            MouseKind::Down if m.button == 0 => {
                self.dragging = false;
                self.pressed = hit;
                if hit.is_none() && (!g.panel.contains(m.x, m.y)
                    || m.x >= (g.header.x+g.header.width) as f64 && m.y < g.list_top as f64) {
                    action = Some(if self.modal == Modal::None {
                        Close
                    } else {
                        Cancel
                    })
                }
            }
            MouseKind::Dragged
                if m.button == 0
                    && let Some(Line(first)) = self.pressed
                    && let Some(Line(to) | CommentAt(to)) = hit =>
            {
                if first != to || self.dragging {
                    if !self.dragging {
                        self.find.close();
                        self.select(first, m.modifiers & modifiers::SHIFT != 0);
                    }
                    self.dragging = true;
                    self.select(to, true);
                }
            }
            MouseKind::Up if m.button == 0 => {
                let same = self.pressed.take() == hit;
                if same && !self.dragging {
                    action = match hit {
                        Some(Line(i)) if m.clicks == 2 => Some(CommentAt(i)),
                        Some(Line(i)) if m.modifiers & modifiers::SHIFT != 0 => Some(Extend(i)),
                        _ if m.clicks == 1 => hit,
                        _ => None,
                    };
                }
                self.dragging = false;
            }
            _ => {}
        }
        let result = action.map_or(Outcome::Stay, |a| self.activate(view, a));
        view.request_frame();
        result
    }
    pub fn input(
        &mut self,
        view: View,
        event: &Event,
        surface: super::Surface,
        scale: f64,
        theme: &Theme,
    ) -> Outcome {
        use Action::*;
        let g = self.geometry(surface, scale);
        self.fit(g);
        let mut action = None;
        if self.modal == Modal::Publish {
            return self.publication_input(view, event, g, theme);
        }
        if self.modal == Modal::Edit
            && let Some(e) = &mut self.review.editor
        {
            let field = g.edit().body;
            let too_long = Some("This text exceeds the 16 KB draft limit.");
            match event {
                Event::Key(k) if k.kind == Some(KeyKind::Down) => {
                    if !k.composing && k.code == 0x35 {
                        self.end_edit();
                    } else if !k.composing
                        && matches!(k.code, 0x24 | 0x4c)
                        && k.modifiers & modifiers::SHIFT == 0
                    {
                        if !k.repeat {
                            self.save_note();
                        }
                    } else {
                        e.problem = if e.body.key(view, k, field, scale) {
                            None
                        } else {
                            too_long
                        };
                    }
                }
                Event::Text(s) | Event::Paste(s) => {
                    e.problem = if e.body.insert(s) { None } else { too_long }
                }
                Event::Marked { text, selected } => {
                    e.body.field.composing = text.clone();
                    e.body.field.composing_cursor = *selected;
                }
                Event::Scroll(s) if field.contains(s.x, s.y) => {
                    e.body.scroll(s.dy, s.precise, field, scale)
                }
                Event::Command(n) if Command::numbered(*n) == Some(Command::SelectAll) => {
                    e.body.select_all()
                }
                Event::Copy => {
                    if let Some(s) = e.body.field.selected_text() {
                        let _ = view.set_pasteboard_text(s);
                    }
                }
                Event::Mouse(m) if !e.body.mouse(m, field, scale) => {
                    return self.pointer(view, m, g, theme);
                }
                Event::Command(n)
                    if matches!(
                        Command::numbered(*n),
                        Some(Command::CloseTerminal | Command::Review)
                    ) =>
                {
                    return Outcome::Close;
                }
                _ => {}
            }
            view.request_frame();
            return Outcome::Stay;
        }
        match event {
            Event::Key(key) if key.kind == Some(KeyKind::Down) => action = self.key(view, key, g),
            Event::Text(t) | Event::Paste(t) if self.modal == Modal::History => {
                self.history.insert(t, matches!(event, Event::Paste(_)))
            }
            Event::Marked { text, selected } if self.modal == Modal::History => {
                self.history.query.composing = text.clone();
                self.history.query.composing_cursor = *selected;
            }
            Event::Copy if self.modal == Modal::History => {
                if let Some(t) = self.history.query.selected_text() {
                    let _ = view.set_pasteboard_text(t);
                }
            }
            Event::Scroll(s) if self.modal == Modal::History => {
                let h = g.history(self.history.rows());
                if h.list.contains(s.x, s.y) {
                    self.history.scroll -= if s.precise {
                        s.dy * g.scale / h.row as f64
                    } else {
                        s.dy
                    };
                    self.hovering = None;
                }
            }
            Event::Text(t) | Event::Paste(t) if self.modal == Modal::None && !self.busy() => {
                self.text(view, t, matches!(event, Event::Paste(_)))
            }
            Event::Marked { text, selected }
                if self.modal == Modal::None && (self.searching || self.find.typing) =>
            {
                let f = self.input_field();
                f.composing = text.clone();
                f.composing_cursor = *selected;
            }
            Event::Scroll(s) if self.modal == Modal::Notes && s.dy != 0. => {
                let count = self.review.notes.len();
                self.review.at = self
                    .review
                    .at
                    .saturating_add_signed(if s.dy < 0. { 1 } else { -1 })
                    .min(count.saturating_sub(1));
            }
            Event::Scroll(s) if self.modal == Modal::None && !self.busy() => {
                let files = g.list.contains(s.x, s.y);
                if files || g.code.contains(s.x, s.y) {
                    let delta = if s.precise {
                        s.dy / (if files { ITEM } else { LINE })
                    } else {
                        s.dy
                    };
                    if files {
                        self.files_scroll -= delta
                    } else {
                        self.scroll -= delta
                    }
                    self.hovering = None;
                }
            }
            Event::Command(n) => match Command::numbered(*n) {
                Some(Command::CloseTerminal | Command::Review) => action = Some(Close),
                Some(Command::SelectAll | Command::Find) if self.modal == Modal::History => {
                    self.history.query.select_all()
                }
                Some(Command::Find | Command::UseSelectionForFind) if self.modal == Modal::None => {
                    action = Some(self.focus_search(g))
                }
                Some(
                    command @ (Command::ScrollToTop
                    | Command::PageUp
                    | Command::PageDown
                    | Command::ScrollToBottom),
                ) if self.modal == Modal::None => {
                    let code = match command {
                        Command::ScrollToTop => 0x73,
                        Command::PageUp => 0x74,
                        Command::PageDown => 0x79,
                        _ => 0x77,
                    };
                    let key = Key { kind: Some(KeyKind::Down), code, ..Key::default() };
                    action = self.key(view, &key, g)
                }
                Some(Command::FindNext) if self.modal == Modal::None && self.find.open => {
                    action = Some(NextMatch)
                }
                Some(Command::FindPrevious) if self.modal == Modal::None && self.find.open => {
                    action = Some(PrevMatch)
                }
                Some(Command::SelectAll) if self.searching || self.find.typing => {
                    self.input_field().select_all()
                }
                _ => {}
            },
            Event::Mouse(m) => return self.pointer(view, m, g, theme),
            Event::Left => {
                self.hovering = None;
                self.pressed = None;
                self.dragging = false;
            }
            Event::Copy if self.searching || self.find.typing => {
                if let Some(text) = self.input_field().selected_text() {
                    let _ = view.set_pasteboard_text(text);
                }
            }
            Event::Copy if self.modal == Modal::None => action = Some(Copy),
            _ => return Outcome::Stay,
        }
        let outcome = action.map_or(Outcome::Stay, |a| self.activate(view, a));
        self.fit(self.geometry(surface, scale));
        view.request_frame();
        outcome
    }
}
