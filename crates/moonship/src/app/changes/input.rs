//! What a press or a key does in a diff.
use super::{Action, Changes, Outcome, scene::LINE};
use crate::app::{menus::Command, renderer::Mark, sidebar::Rect, theme::Theme};
use desktop::window::{self, Event, Key, KeyKind, Mouse, MouseKind, Pointer, View, modifiers};

const TOO_LONG: &str = "A note holds up to 16 KB.";

impl Changes {
    /// Draws it, with a caret where it has the keys.
    pub fn draw(&mut self, view: View, area: Rect, scale: f64, theme: &Theme, keys: bool, marks: &mut Vec<Mark<'_>>) {
        self.room = Some((area, scale));
        let g = self.geometry(area, scale);
        self.fit(&g);
        let scene = self.scene(&g, theme, keys, false);
        if let Some(caret) = scene.caret {
            view.set_text_cursor(caret.x.max(0) as usize, caret.y.max(0) as usize, caret.width as usize, caret.height as usize);
        }
        marks.extend(scene.marks);
    }

    pub fn describe(&self, area: Rect, scale: f64, theme: &Theme) -> String {
        self.scene(&self.geometry(area, scale), theme, true, true).words.unwrap_or_default()
    }

    /// Whether text of it has the keyboard.
    pub fn typing(&self) -> bool {
        self.find.typing || self.writing().is_some()
    }

    pub fn input(&mut self, view: View, event: &Event, area: Rect, scale: f64, theme: &Theme) -> Outcome {
        let g = self.geometry(area, scale);
        self.fit(&g);
        let sheet = self.writing().map(|editor| self.sheet(&g, editor));
        let action = match event {
            Event::Mouse(mouse) => return self.mouse(view, mouse, area, scale, theme),
            Event::Scroll(scroll) => {
                match (sheet, self.writing()) {
                    (Some((sheet, field)), Some(editor)) if sheet.contains(scroll.x, scroll.y) => editor.body.scroll(scroll.dy, scroll.precise, field, scale),
                    _ if g.code.contains(scroll.x, scroll.y) => {
                        self.scroll -= if scroll.precise { scroll.dy / LINE } else { scroll.dy };
                        self.hovering = None;
                    }
                    _ => return Outcome::Stay,
                }
                None
            }
            Event::Left => {
                (self.hovering, self.pressed, self.dragging) = (None, None, false);
                None
            }
            Event::Key(key) if key.kind == Some(KeyKind::Down) => self.key(view, key, g.page(), sheet.map(|(_, field)| field), scale),
            Event::Text(text) | Event::Paste(text) => {
                self.write_in(view, text, matches!(event, Event::Paste(_)));
                None
            }
            Event::Marked { text, selected } => {
                let find = self.find.typing;
                let field = match self.writing_mut() {
                    Some(editor) => &mut editor.body.field,
                    None if find => &mut self.find.field,
                    None => return Outcome::Stay,
                };
                field.composing.clone_from(text);
                field.composing_cursor = *selected;
                None
            }
            Event::Copy => {
                let field = match self.writing() {
                    Some(editor) => Some(&editor.body.field),
                    None => self.find.typing.then_some(&self.find.field),
                };
                match field {
                    Some(field) => {
                        if let Some(text) = field.selected_text() {
                            let _ = view.set_pasteboard_text(text);
                        }
                        None
                    }
                    None => Some(Action::Copy),
                }
            }
            Event::Command(number) => {
                let by = |code| Key { kind: Some(KeyKind::Down), code, ..Key::default() };
                match Command::numbered(*number) {
                    Some(Command::CloseTerminal) => return Outcome::Close,
                    Some(Command::Find | Command::UseSelectionForFind) => Some(Action::Find),
                    Some(Command::FindNext) if self.find.open => Some(Action::NextMatch),
                    Some(Command::FindPrevious) if self.find.open => Some(Action::PrevMatch),
                    Some(Command::SelectAll) => {
                        if let Some(editor) = self.writing_mut() {
                            editor.body.select_all();
                        } else if self.find.typing {
                            self.find.field.select_all();
                        }
                        None
                    }
                    Some(Command::ScrollToTop) => self.move_by(&by(0x73), g.page()),
                    Some(Command::PageUp) => self.move_by(&by(0x74), g.page()),
                    Some(Command::PageDown) => self.move_by(&by(0x79), g.page()),
                    Some(Command::ScrollToBottom) => self.move_by(&by(0x77), g.page()),
                    _ => None,
                }
            }
            _ => return Outcome::Stay,
        };
        let outcome = action.map_or(Outcome::Stay, |action| self.activate(view, action));
        self.release(view);
        self.fit(&self.geometry(area, scale));
        view.request_frame();
        outcome
    }

    /// Text goes to the note that is written, or to the search.
    fn write_in(&mut self, view: View, text: &str, pasted: bool) {
        if let Some(editor) = self.writing_mut() {
            editor.problem = (!editor.body.insert(text)).then_some(TOO_LONG);
        } else if self.find.typing {
            self.find.field.clear_composing();
            if self.find.field.insert(text, pasted) {
                self.scan(view);
            }
        }
    }

    fn key(&mut self, view: View, key: &Key, page: f64, field: Option<Rect>, scale: f64) -> Option<Action> {
        let held = key.modifiers;
        let shift = held & modifiers::SHIFT != 0;
        let primary = held & modifiers::COMMAND != 0 || cfg!(target_os = "linux") && held & modifiers::CONTROL != 0;
        let enter = matches!(key.code, 0x24 | 0x4c) && !key.composing;
        if let (Some(editor), Some(field)) = (self.writing_mut(), field) {
            return match key.code {
                0x35 if !key.composing => Some(Action::Cancel),
                _ if enter && !shift => (!key.repeat).then_some(Action::Save),
                _ => {
                    editor.problem = (!editor.body.key(view, key, field, scale)).then_some(TOO_LONG);
                    None
                }
            };
        }
        if key.composing {
            if self.find.typing {
                self.write_in(view, &key.text, false);
            }
            return None;
        }
        if key.code == 0x35 {
            return Some(Action::Back);
        }
        // ⌘⌫ discards the file in view, ⇧⌘⌫ every change: both ask first.
        if primary && key.code == 0x33 && !self.find.typing && !key.repeat {
            return Some(Action::Discard(shift));
        }
        // ⌥↓ and ⌥↑ go to the next change and the one before.
        if held & modifiers::OPTION != 0 && matches!(key.code, 0x7d | 0x7e) && !self.find.typing && !primary {
            self.jump(view, key.code == 0x7e, page);
            return None;
        }
        if primary {
            match key.base.to_ascii_lowercase().as_str() {
                "f" => return Some(Action::Find),
                "g" if self.find.open => return Some(if shift { Action::PrevMatch } else { Action::NextMatch }),
                "c" if !self.find.typing => return Some(Action::Copy),
                _ => {}
            }
        }
        if self.find.typing {
            match key.code {
                0x7d => return Some(Action::NextMatch),
                0x7e => return Some(Action::PrevMatch),
                _ if enter => return Some(if shift { Action::PrevMatch } else { Action::NextMatch }),
                0x30 => self.find.typing = false,
                _ if self.find.field.edit_key(view, key) => self.scan(view),
                _ => {}
            }
            return None;
        }
        if enter && !key.repeat {
            return match (primary, self.selected.is_some()) {
                (true, true) => Some(Action::Quote),
                (true, false) => (!self.review.notes.is_empty()).then_some(Action::Send),
                (false, chosen) => chosen.then_some(Action::Comment),
            };
        }
        if primary || held & modifiers::CONTROL != 0 {
            return None;
        }
        self.move_by(key, page)
    }

    /// The arrows go through the lines and the files, the others through
    /// the diff.
    fn move_by(&mut self, key: &Key, page: f64) -> Option<Action> {
        let whole = (page - 1.).floor().max(1.);
        match key.code {
            0x7b => return Some(Action::Previous),
            0x7c => return Some(Action::Next),
            0x7e | 0x7d => self.move_line(key.code == 0x7e, key.modifiers & modifiers::SHIFT != 0, page),
            0x74 => self.scroll -= whole,
            0x79 => self.scroll += whole,
            0x73 => self.scroll = 0.,
            0x77 => self.scroll = self.display.bands.len() as f64,
            _ => {}
        }
        None
    }

    /// Chooses the first line of the next change, or of the one before,
    /// and brings it to a third of the way down.
    pub(super) fn jump(&mut self, view: View, up: bool, page: f64) {
        let Some(diff) = self.diff.clone() else { return };
        let change = |at: usize| diff.lines.get(at).is_some_and(|line| matches!(line.kind, super::Kind::Add | super::Kind::Remove));
        let starts = |at: &usize| change(*at) && (*at == 0 || !change(*at - 1));
        let found = match self.selected {
            Some(at) if up => (0..at).rev().find(starts),
            Some(at) => (at + 1..diff.lines.len()).find(starts),
            None if up => (0..self.top_line()).rev().find(starts),
            None => (self.top_line()..diff.lines.len()).find(starts),
        };
        let Some(at) = found else {
            self.told(view, if up { "No change before this one" } else { "No change after this one" });
            return;
        };
        self.select(at, false);
        let (first, _) = self.rows_of(at, at);
        self.scroll = (first as f64 - (page / 3.).floor()).max(0.);
    }

    fn move_line(&mut self, up: bool, extend: bool, page: f64) {
        let Some(diff) = self.diff.clone() else { return };
        let mut line = match self.selected {
            None => self.top_line(),
            Some(line) => {
                let next = |at: usize| if up { at.checked_sub(1) } else { (at + 1 < diff.lines.len()).then_some(at + 1) };
                let mut at = next(line);
                while let Some(hidden) = at.filter(|&at| diff.silent(at)) {
                    at = next(hidden);
                }
                at.unwrap_or(line)
            }
        };
        while diff.silent(line) && line + 1 < diff.lines.len() {
            line += 1;
        }
        self.select(line, extend);
        let (first, last) = self.rows_of(line, line);
        self.scroll = self.scroll.clamp((last as f64 + 2. - page).max(0.), (first as f64).max((last as f64 + 2. - page).max(0.)));
    }

    fn mouse(&mut self, view: View, mouse: &Mouse, area: Rect, scale: f64, theme: &Theme) -> Outcome {
        let g = self.geometry(area, scale);
        if let Some((_, field)) = self.writing().map(|editor| self.sheet(&g, editor))
            && self.writing_mut().is_some_and(|editor| editor.body.mouse(mouse, field, scale))
        {
            view.request_frame();
            return Outcome::Stay;
        }
        let hit = self.scene(&g, theme, true, false).at(mouse.x, mouse.y);
        let held = mouse.modifiers & modifiers::SHIFT != 0;
        let mut action = None;
        match mouse.kind {
            MouseKind::Moved => {
                window::set_pointer(match hit {
                    Some(Action::Body) => Pointer::Text,
                    Some(Action::Find) if self.find.open => Pointer::Text,
                    Some(Action::Line(_)) | None => Pointer::Arrow,
                    Some(_) => Pointer::Link,
                });
                view.tool_tip(hit.and_then(|action| self.tip(action)));
                if std::mem::replace(&mut self.hovering, hit) == hit {
                    return Outcome::Stay;
                }
            }
            MouseKind::Down if mouse.button == 0 => {
                // A press beside a note ends it. What is written is kept.
                let inside = matches!(hit, Some(Action::Body | Action::Save | Action::Cancel | Action::Delete));
                if self.writing().is_some() && !inside {
                    self.save_note();
                    if self.writing().is_some() {
                        view.request_frame();
                        return Outcome::Stay;
                    }
                }
                if self.find.open && hit != Some(Action::Find) {
                    self.find.typing = false;
                }
                (self.dragging, self.pressed) = (false, hit);
            }
            MouseKind::Dragged if mouse.button == 0 => {
                if let (Some(Action::Line(first)), Some(Action::Line(to) | Action::Add(to))) = (self.pressed, hit)
                    && (first != to || self.dragging)
                {
                    if !std::mem::replace(&mut self.dragging, true) {
                        self.find.close();
                        self.select(first, held);
                    }
                    self.select(to, true);
                }
            }
            MouseKind::Up if mouse.button == 0 => {
                let same = self.pressed.take() == hit;
                if same && !std::mem::take(&mut self.dragging) {
                    action = match hit {
                        Some(Action::Line(i)) if mouse.clicks == 2 => Some(Action::Add(i)),
                        Some(Action::Line(i)) if held => Some(Action::Extend(i)),
                        _ if mouse.clicks == 1 || !matches!(hit, Some(Action::Line(_))) => hit,
                        _ => None,
                    };
                }
                self.dragging = false;
            }
            _ => {}
        }
        if action == Some(Action::More) {
            let rect = self.scene(&g, theme, true, false).hits.into_iter().find(|(action, _)| *action == Action::More);
            return rect.map_or(Outcome::Stay, |(_, rect)| Outcome::Menu(rect));
        }
        if action == Some(Action::Sources) {
            let rect = self.scene(&g, theme, true, false).hits.into_iter().find(|(action, _)| *action == Action::Sources);
            return rect.map_or(Outcome::Stay, |(_, rect)| Outcome::Sources(rect));
        }
        let outcome = action.map_or(Outcome::Stay, |action| self.activate(view, action));
        self.release(view);
        view.request_frame();
        outcome
    }

    /// What the pointer rests on does, where it has no words.
    fn tip(&self, action: Action) -> Option<&'static str> {
        Some(match action {
            Action::Find if !self.find.open => "Find in what changed (⌘F)",
            Action::Split => "Before and after side by side",
            Action::Unified => "In one column",
            Action::Previous => "Previous file (←)",
            Action::Next => "Next file (→)",
            Action::Sources => "What the diff is of",
            Action::NextMatch => "Next match (⌘G)",
            Action::PrevMatch => "Previous match (⇧⌘G)",
            Action::EndFind => "Close (Esc)",
            Action::Add(_) => "Add a note",
            Action::Remove(_) => "Delete this note",
            Action::Send => "Give the notes to an agent",
            _ => return None,
        })
    }
}
