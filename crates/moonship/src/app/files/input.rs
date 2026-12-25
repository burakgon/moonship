use super::{Action, Dialog, Files, Outcome, editor::By, layout::Bounds};
use crate::app::{menus::Command, question::Part, renderer::Mark, sidebar::Rect, text_field::TextField, text_keys, theme::Theme, windows::Each};
use desktop::window::{self, Event, Key, KeyKind, MouseKind, Pointer, View, modifiers::*};
use std::cell::Cell;

/// Whether the window's View menu has yet to hear that the file in front
/// wraps its long lines, or lets them run on.
fn wrap_is_news(wrap: bool) -> bool {
    static TICKED: Each<Cell<Option<bool>>> = Each::new();
    TICKED.with(|ticked| ticked.replace(Some(wrap))) != Some(wrap)
}

impl Files {
    pub fn draw(
        &mut self,
        view: View,
        area: Rect,
        scale: f64,
        theme: &Theme,
        over: &mut Vec<Mark<'_>>,
    ) {
        let b = Bounds::new(self, area, scale);
        self.fit(b);
        // An SVG's picture keeps up with its text.
        if let (Some(preview), Some(e)) = (&mut self.preview, &self.editor)
            && let Some(drawing) = &mut preview.drawing
        {
            drawing.keep_up(view, &e.field.value);
        }
        // The View menu's Word Wrap is ticked as files of the kind in front
        // are shown.
        if let Some(e) = self.current().filter(|_| !self.previewing() && self.table.is_none())
            && wrap_is_news(e.wrap)
        {
            let _ = view.check(Command::WordWrap as isize, e.wrap);
        }
        let scene = self.scene(b, theme, true);
        if let Some(r) = scene.cursor {
            view.set_text_cursor(
                r.x.max(0) as usize,
                r.y.max(0) as usize,
                r.width as usize,
                r.height as usize,
            )
        }
        over.extend(scene.marks)
    }
    /// Draws it as it stays in view behind what has the keyboard.
    pub fn draw_behind(&mut self, view: View, area: Rect, scale: f64, theme: &Theme, over: &mut Vec<Mark<'_>>) {
        let elsewhere = std::mem::replace(&mut self.terminal_focus, true);
        self.draw(view, area, scale, theme, over);
        self.terminal_focus = elsewhere;
    }
    /// Whether text of it has the keyboard, when the file has.
    pub fn typing(&self) -> bool {
        match &self.opening {
            Some(opening) => !opening.confirming,
            None => self.dialog == Dialog::None && (self.writing.is_some() || !self.previewing() && self.table.is_none()),
        }
    }
    /// Whether the keyboard moves through its preview, or its table.
    pub fn reading(&self) -> bool {
        self.opening.is_none() && (self.previewing() || self.table.is_some() && self.dialog == Dialog::None)
    }
    /// The field of the bar that has the keys: Go to Line's, or Find's, or
    /// what replaces.
    fn field(&mut self) -> Option<&mut TextField> {
        if self.going.is_some() {
            return self.going.as_mut();
        }
        let f = self.current_mut()?.find.as_mut().filter(|f| f.focus)?;
        match &mut f.replace {
            Some(with) if f.on_replace => Some(with),
            _ => Some(&mut f.query),
        }
    }
    fn field_changed(&mut self) {
        if self.going.is_some() {
            return;
        }
        if let Some(e) = self.current_mut()
            && e.find.as_ref().is_none_or(|f| !f.on_replace)
        {
            e.reindex(true)
        }
    }
    fn modify(&mut self, t: &str) {
        if self.on_disk {
            return;
        }
        self.margin.close();
        if let Some(e) = &mut self.editor {
            self.notice = e.replace(t).err().map(|said| (said, std::time::Instant::now()));
        }
    }
    fn text(&mut self, t: &str, paste: bool) {
        if self.dialog != Dialog::None {
            return;
        }
        if let Some(f) = self.field() {
            if f.insert(t, paste) {
                self.field_changed()
            }
        } else if !t.is_empty() {
            self.modify(t)
        }
    }
    fn copy(&mut self, view: View, cut: bool) {
        if self.dialog != Dialog::None {
            return;
        }
        if let Some(f) = self.field() {
            if let Some(s) = f.selected_text()
                && view.set_pasteboard_text(s).is_ok()
                && cut
                && f.delete_selection()
            {
                self.field_changed()
            }
        } else if let (Some(t), Some(e)) = (&self.table, self.current()) {
            if let Some(line) = t.chosen_line(&e.field.value) {
                let _ = view.set_pasteboard_text(line);
            }
        } else if let Some(e) = self.current() {
            if let Some(s) = e.field.selected_text() {
                if view.set_pasteboard_text(s).is_ok() && cut && !self.previewing() {
                    self.modify("")
                }
            } else if !cut {
                let _ = view.set_pasteboard_text(&e.reference());
            }
        }
    }
    fn select_all(&mut self) {
        if let Some(f) = self.field() {
            f.select_all()
        } else if let Some(e) = self.current_mut() {
            e.field.select_all();
            e.reveal = true
        }
    }
    /// The answer to the question about what was written.
    fn answer(&mut self, event: &Event, scale: f64) -> Option<Action> {
        let (question, saves) = self.question.as_mut()?;
        Some(match question.input(event, self.window, scale)? {
            Part::Cancel | Part::Away => Action::Cancel,
            Part::Accept if *saves => Action::SaveThen,
            Part::Accept | Part::Other => Action::Discard,
            Part::Check => return None,
        })
    }
    /// Whether it is a file's own key for Go to Line.
    pub fn is_line_key(k: &Key) -> bool {
        k.modifiers & (CONTROL | COMMAND | SHIFT) == CONTROL && k.base.eq_ignore_ascii_case("g")
    }
    fn key(&mut self, view: View, k: &Key, b: Bounds) -> Option<Action> {
        use Action::*;
        if k.composing {
            // What is composed on was told before this key, and stays.
            let on = self.editor.as_ref().map(|e| (e.field.composing.clone(), e.field.composing_cursor));
            if !self.previewing() && self.table.is_none() {
                self.text(&k.text, false);
            }
            if let (Some(on), Some(e)) = (on, &mut self.editor) {
                (e.field.composing, e.field.composing_cursor) = on;
            }
            return None;
        }
        let k = &*text_keys::plain(k, false);
        let shift = k.modifiers & SHIFT != 0;
        let cmd = k.modifiers & COMMAND != 0;
        let ctrl = k.modifiers & CONTROL != 0;
        let primary = cmd || ctrl && cfg!(target_os = "linux");
        let word = k.modifiers & OPTION != 0 || ctrl && cfg!(target_os = "linux");
        // Escape puts away a card, then the bar that has the keys, before
        // the file.
        if k.code == 0x35 && !k.repeat && self.margin.shows() {
            self.margin.close();
            return None;
        }
        // Next and previous change: ⌥F5 and ⇧⌥F5, as Monaco has them;
        // the menu's on a Mac, here on Linux.
        if k.code == 0x60 && k.modifiers & OPTION != 0 && !cmd {
            return Some(if shift { PrevChange } else { NextChange });
        }
        if k.code == 0x35 && !k.repeat && self.going.take().is_some() {
            return None;
        }
        if k.code == 0x35 && !k.repeat && self.current().and_then(|e| e.find.as_ref()).is_some_and(|f| f.focus) {
            return Some(Done);
        }
        // Go to Line, as editors have it: ⌃G; on Linux Ctrl+G while
        // nothing is found, as it goes to the next match then.
        if Self::is_line_key(k) && (cfg!(target_os = "macos") || self.current().is_none_or(|e| e.find.is_none())) {
            return Some(OpenGoing);
        }
        if k.code == 0x35 {
            // Held, it has already closed what was in front of the file.
            return (!k.repeat).then_some(if self.previewing() || self.table.is_some() { Source } else { Cancel });
        }
        if primary {
            let base = k.base.to_ascii_lowercase();
            match base.as_str() {
                "a" => {
                    self.select_all();
                    return None;
                }
                "v" if shift && self.markdown()=>return Some(self.preview_action()),
                "v" => {
                    #[cfg(target_os = "linux")]
                    view.read_paste();
                    return None;
                }
                "c" | "x" => {
                    self.copy(view, base == "x");
                    return None;
                }
                "w" => return Some(Close),
                "f" if !shift => return Some(Find),
                // On Linux, where the menu has no key for it.
                "o" if shift => return Some(Outline),
                "s" => return Some(Save),
                "z" | "y" if self.field().is_none() => {
                    return Some(if shift || base == "y" { Redo } else { Undo });
                }
                "g" => return Some(if shift { Prev } else { Next }),
                _ => {}
            }
        }
        if let Some(t) = &mut self.table {
            t.key(k.code, b);
            return None;
        }
        if self.previewing() && let Some(preview)=&mut self.preview{
            let delta=match k.code{
                0x7e if cmd=>f64::NEG_INFINITY,0x7d if cmd=>f64::INFINITY,
                0x7e=>-22.*b.scale,0x7d=>22.*b.scale,
                0x74=>-0.85*b.body.height as f64,0x79|0x31=>0.85*b.body.height as f64,
                _=>0.,
            };
            preview.scroll(delta,b);
            return None;
        }
        let page = b.page().floor() as isize;
        let enter = matches!(k.code, 0x24 | 0x4c);
        if self.field().is_some() {
            let replacing = self.current().and_then(|e| e.find.as_ref()).is_some_and(|f| f.on_replace);
            if enter && self.going.is_some() {
                return Some(GoLine);
            }
            if enter && replacing {
                return Some(if primary || word { ReplaceAll } else { ReplaceOne });
            }
            if enter {
                return Some(if shift { Prev } else { Next });
            }
            if k.code == 0x30 && self.going.is_none() {
                // Tab goes from what is found to what replaces it, and on
                // to the file.
                if let Some(f) = self.current_mut()?.find.as_mut() {
                    match (f.on_replace, f.replace.is_some(), shift) {
                        (false, true, false) => f.on_replace = true,
                        (true, _, true) => f.on_replace = false,
                        _ => f.focus = false,
                    }
                }
                return None;
            }
        }
        if let Some(f) = self.field() {
            if f.edit_key(view, k) {
                self.field_changed()
            }
            return None;
        }
        if enter && primary {
            return Some(Ask);
        }
        let locked = self.on_disk;
        let e = self.current_mut()?;
        e.field.clear_composing();
        match k.code {
            // Command and an arrow on a Mac, Control and Home or End on
            // Linux: to the start or the end of the file.
            0x7e | 0x73 if cmd || primary && k.code == 0x73 => e.move_to(0, shift),
            0x7d | 0x77 if cmd || primary && k.code == 0x77 => e.move_to(e.field.value.len(), shift),
            0x7d | 0x7e | 0x74 | 0x79 => e.vertical(
                match k.code {
                    0x7e => -1,
                    0x7d => 1,
                    0x74 => -page,
                    _ => page,
                },
                shift,
            ),
            0x7b | 0x7c | 0x73 | 0x77 | 0x33 | 0x75 => {
                let deleting = matches!(k.code, 0x33 | 0x75);
                if locked && deleting {
                    return None;
                }
                let left = matches!(k.code, 0x7b | 0x73 | 0x33);
                let by = if cmd || matches!(k.code, 0x73 | 0x77) {
                    if ctrl { By::Line } else { By::Edge }
                } else if word {
                    By::Word
                } else {
                    By::Character
                };
                self.notice = e.sideways(left, by, shift, deleting).err().map(|said| (said, std::time::Instant::now()));
            }
            0x24 | 0x4c if !locked => {
                let pos = e.field.selection().map_or(e.field.cursor, |(a, _)| a);
                let start = e.lines[e.line(pos)];
                let indent = e.field.value[start..pos]
                    .chars()
                    .take_while(|c| *c == ' ' || *c == '\t')
                    .collect::<String>();
                self.modify(&format!("\n{indent}"))
            }
            0x30 if !locked => self.modify("\t"),
            _ if !primary && !ctrl && !k.text.is_empty() => self.modify(&k.text),
            _ => {}
        }
        None
    }
    /// A press for a menu puts the caret where it is, unless lines are
    /// chosen: what the menu does is done there.
    pub fn caret_for_menu(&mut self, area: Rect, scale: f64, x: f64, y: f64) {
        let b = Bounds::new(self, area, scale);
        if self.big().is_some() || self.previewing() || self.table.is_some() || !b.code.contains(x, y) {
            return;
        }
        if let Some(e) = self.current_mut().filter(|e| e.field.selection().is_none_or(|(a, z)| a == z)) {
            e.locate(b, x, y, false, false, 1);
            e.field.dragging = false;
            e.gutter_drag = None;
        }
    }
    /// The link of its Markdown under the pointer.
    fn link_at(&self, x: f64, y: f64, b: Bounds) -> Option<String> {
        let preview = self.preview.as_ref().filter(|_| self.dialog == Dialog::None && self.outside.is_none())?;
        let b = match b.aside {
            Some(aside) if preview.both && aside.contains(x, y) => b.reading(),
            _ if !preview.both && b.body.contains(x, y) => b,
            _ => return None,
        };
        preview.link_at(x, y, b).map(str::to_owned)
    }
    /// The code of its Markdown whose Copy is under the pointer.
    fn code_at(&self, x: f64, y: f64, b: Bounds) -> Option<String> {
        let preview = self.preview.as_ref().filter(|_| self.dialog == Dialog::None && self.outside.is_none())?;
        let b = match b.aside {
            Some(aside) if preview.both && aside.contains(x, y) => b.reading(),
            _ if !preview.both && b.body.contains(x, y) => b,
            _ => return None,
        };
        preview.copy_at(x, y, b).map(str::to_owned)
    }
    fn point(&mut self, m: &window::Mouse, b: Bounds, t: &Theme) -> Option<Action> {
        use Action::*;
        let scene = self.scene(b, t, false);
        let at = scene.hit(m.x, m.y);
        let shift = m.modifiers & SHIFT != 0;
        match m.kind {
            MouseKind::Moved => {
                let link = self.link_at(m.x, m.y, b).or_else(|| self.code_at(m.x, m.y, b)).is_some();
                window::set_pointer(match at {
                    Some(Code | Rendered) if link => Pointer::Link,
                    Some(Rendered) => Pointer::Arrow,
                    Some(Find | Replacing | Going) => Pointer::Text,
                    Some(Code) if self.previewing() => Pointer::Arrow,
                    Some(Code) => Pointer::Text,
                    Some(_) => Pointer::Link,
                    None => Pointer::Arrow,
                });
                self.hover = at
            }
            MouseKind::Down if m.button == 0 => {
                self.pressed = at;
                if !b.panel.contains(m.x, m.y) {
                    return Some(Cancel);
                }
                // A menu opens on the press.
                if at == Some(More) {
                    self.pressed = None;
                    return Some(More);
                }
                if matches!(at, Some(Code | Rendered)) && let Some(code) = self.code_at(m.x, m.y, b) {
                    self.following = Some(code);
                    self.pressed = None;
                    return Some(CopyCode);
                }
                if matches!(at, Some(Code | Rendered)) && let Some(link) = self.link_at(m.x, m.y, b) {
                    self.following = Some(link);
                    self.pressed = None;
                    return Some(Follow);
                }
                if at == Some(Rendered) {
                    if m.clicks >= 2
                        && let Some(line) = self.preview.as_ref().and_then(|p| p.at_y(m.y, b.reading()))
                        && let Some(e) = &mut self.editor
                    {
                        e.goto(line);
                    }
                } else if at == Some(Code) && let Some(preview) = self.preview.as_mut().filter(|p| !p.both) {
                    let line=preview.at_y(m.y,b);
                    if m.clicks>=2 {
                        self.show_source(line);
                    } else if let Some(line)=line && let Some(e)=&mut self.editor {
                        let anchor=if shift{preview.selection_anchor.unwrap_or(line)}else{line};
                        preview.selection_anchor=Some(anchor);
                        e.select_lines(anchor-1,line-1);
                    }
                } else if at == Some(Code) && let Some(t) = &mut self.table {
                    if let Some(line) = t.press(m.x, m.y, m.clicks, b) {
                        self.show_source(None);
                        if let Some(e) = &mut self.editor {
                            e.goto(line + 1);
                        }
                    }
                } else if at == Some(Code) && let Some(i) = self.change_at(b, m.x, m.y) {
                    // A press on a change in the margin shows what was there.
                    self.margin.open = if self.margin.open == Some(i) { None } else { Some(i) };
                    self.pressed = None;
                }else if at == Some(Code) {
                    self.margin.close();
                    if let Some(e) = self.current_mut() {
                        e.locate(b, m.x, m.y, false, shift, m.clicks)
                    }
                } else if matches!(at, Some(Find | Replacing | Going)) {
                    if at != Some(Going)
                        && let Some(f) = self.current_mut()?.find.as_mut()
                    {
                        f.focus = true;
                        f.on_replace = at == Some(Replacing);
                    }
                    if let Some(r) = self.scene(b, t, false).field
                        && let Some(f) = self.field()
                    {
                        f.locate(m.x, r, b.scale, shift, m.clicks);
                        f.dragging = true
                    }
                    self.pressed = None
                }
            }
            MouseKind::Dragged if m.button == 0 && self.dialog == Dialog::None => {
                if self.pressed==Some(Code) && let Some(p)=self.preview.as_mut().filter(|p| !p.both)
                    && let Some(anchor)=p.selection_anchor && let Some(e)=&mut self.editor {
                    if m.y < b.body.y as f64 {p.scroll(-22.*b.scale,b);}
                    if m.y > (b.body.y+b.body.height) as f64 {p.scroll(22.*b.scale,b);}
                    if let Some(line)=p.at_y(m.y,b){e.select_lines(anchor-1,line-1);}
                } else if self.pressed == Some(Code)
                    && let Some(e) = self.current_mut()
                    && e.field.dragging
                {
                    e.locate(b, m.x, m.y, true, true, 1)
                } else if let Some(r) = scene.field
                    && let Some(f) = self.field().filter(|f| f.dragging)
                {
                    f.locate(m.x, r, b.scale, true, 1)
                }
            }
            MouseKind::Up if m.button == 0 => {
                if let Some(f) = self.field() {
                    f.dragging = false
                }
                if let Some(e) = self.current_mut() {
                    e.field.dragging = false;
                    e.gutter_drag = None
                }
                if self.pressed.take() == at && at != Some(Code) {
                    return at;
                }
            }
            _ => {}
        }
        None
    }
    /// Keeps where its text is before anything happened over it: a file
    /// opened from the keyboard may already lie under the pointer.
    pub fn lies_in(&mut self, area: Rect, scale: f64) {
        if self.opening.is_none() {
            let b = Bounds::new(self, area, scale);
            (self.last_body, self.last_head) = (Some(b.body), Some(b.head));
        }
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
        let b = Bounds::new(self, area, scale);
        if self.opening.is_some() {
            return self.opening_input(view, event, b, theme);
        }
        self.last_body = Some(b.body);
        self.last_head = Some(b.head);
        if self.outline.is_some() && self.dialog == Dialog::None {
            self.outline_input(view, event, scale);
            return Outcome::Stay;
        }
        if self.editor.is_none() && self.seen.is_some() && self.dialog == Dialog::None {
            return self.seen_input(view, event, b, theme);
        }
        self.fit(b);
        // The note being written has the keys, and the presses on it.
        if self.writing.is_some()
            && self.dialog == Dialog::None
            && let Some(outcome) = self.writing_input(view, event, b, theme)
        {
            return outcome;
        }
        if self.dialog != Dialog::None {
            let a = match event {
                Event::Key(_) | Event::Mouse(_) | Event::Left => self.answer(event, scale),
                Event::Command(n) if Command::numbered(*n) == Some(Command::CloseTerminal) => Some(Cancel),
                _ => None,
            };
            view.request_frame();
            return a.map_or(Outcome::Stay, |a| self.activate(view, a));
        }
        let mut a = None;
        match event {
            Event::Key(k) if k.kind == Some(KeyKind::Down) => a = self.key(view, k, b),
            Event::Text(_) | Event::Paste(_) | Event::Marked{..} if self.previewing() || self.table.is_some() => {}
            Event::Scroll(s) if self.dialog == Dialog::None && b.body.contains(s.x, s.y) && let Some(t) = &mut self.table => {
                let (dx, dy) = if s.modifiers & SHIFT != 0 && s.dx == 0. { (s.dy, 0.) } else { (s.dx, s.dy) };
                let row = 28. * scale;
                let (rows, points) = if s.precise { (-dy * scale / row, -dx) } else { (-dy, -dx * 40.) };
                t.scroll(rows, points, b);
            }
            Event::Text(t) | Event::Paste(t) => self.text(t, matches!(event, Event::Paste(_))),
            Event::Marked { text, selected } if self.dialog == Dialog::None => {
                if let Some(f) = self.field() {
                    f.composing = text.clone();
                    f.composing_cursor = *selected
                } else if !self.on_disk
                    && let Some(e) = &mut self.editor
                {
                    e.field.composing = text.clone();
                    e.field.composing_cursor = *selected;
                    e.reveal = true
                }
            }
            Event::Mouse(m) => {
                a = self.point(m, b, theme);
                if m.kind == MouseKind::Moved {
                    view.tool_tip(self.tip(self.hover, m.x, m.y).as_deref());
                }
            }
            Event::Copy => self.copy(view, false),
            Event::Scroll(s) if s.dy != 0. || s.dx != 0. => {
                // Shift and a wheel that has no sideways of its own move
                // sideways, as the table's.
                let (dx, dy) = if s.modifiers & SHIFT != 0 && s.dx == 0. { (s.dy, 0.) } else { (s.dx, s.dy) };
                let d = if s.precise {
                    -dy * scale / b.step as f64
                } else {
                    -dy
                };
                self.hover = None;
                self.pressed = None;
                if self.dialog == Dialog::None && b.body.contains(s.x, s.y) {
                    let beside = b.aside.is_some_and(|r| r.contains(s.x, s.y));
                    if let Some(preview) = self.preview.as_mut().filter(|p| !p.both || beside) {
                        preview.scroll(if s.precise{-dy*scale}else{-dy*22.*scale}, if beside { b.reading() } else { b });
                    } else if let Some(e) = self.current_mut() {
                        e.scroll(d, b.page());
                        // Lines that run on move sideways; fit_across
                        // keeps them within the widest.
                        if !e.wrap && dx != 0. {
                            let points = if s.precise { -dx } else { -dx * 40. };
                            e.left = (f64::from(e.left) + points * scale).round().max(0.) as i32;
                        }
                    }
                }
            }
            Event::Command(n) => {
                {
                    match Command::numbered(*n) {
                        Some(Command::CloseTerminal) => a = Some(Close),
                        Some(Command::Find | Command::UseSelectionForFind) => a = Some(Find),
                        Some(Command::FindPrevious) => a = Some(Prev),
                        Some(Command::FindNext) => a = Some(Next),
                        Some(Command::GoToLine) => a = Some(OpenGoing),
                        Some(Command::FindAndReplace) => a = Some(OpenReplace),
                        Some(Command::BlameLine) => a = Some(Blame),
                        Some(Command::GoToSymbol) => a = Some(Outline),
                        Some(Command::AddNote) => a = Some(AddNote),
                        Some(Command::WordWrap) => a = Some(WordWrap),
                        Some(Command::NextChange) => a = Some(NextChange),
                        Some(Command::PreviousChange) => a = Some(PrevChange),
                        Some(Command::SelectAll) => self.select_all(),
                        Some(cmd @ (Command::PageUp | Command::PageDown | Command::ScrollToTop | Command::ScrollToBottom)) if self.table.is_some() => {
                            let code = match cmd {
                                Command::PageUp => 0x74,
                                Command::PageDown => 0x79,
                                Command::ScrollToTop => 0x73,
                                _ => 0x77,
                            };
                            if let Some(t) = &mut self.table {
                                t.key(code, b);
                            }
                        }
                        Some(cmd @ (Command::PageUp|Command::PageDown|Command::ScrollToTop|Command::ScrollToBottom)) if self.previewing()=>{
                            let d=match cmd{Command::PageUp=>-b.body.height as f64,Command::PageDown=>b.body.height as f64,Command::ScrollToTop=>f64::NEG_INFINITY,_=>f64::INFINITY};
                            if let Some(p)=&mut self.preview{p.scroll(d,b);}
                        }
                        Some(
                            command @ (Command::ScrollToTop
                            | Command::PageUp
                            | Command::PageDown
                            | Command::ScrollToBottom),
                        ) => {
                            if let Some(e) = self.current_mut() {
                                let rows = match command {
                                    Command::ScrollToTop => f64::NEG_INFINITY,
                                    Command::PageUp => -b.page(),
                                    Command::PageDown => b.page(),
                                    _ => f64::INFINITY,
                                };
                                e.scroll(rows, b.page())
                            }
                        }
                        _ => {}
                    }
                }
            }
            Event::Left => {
                self.hover = None;
                view.tool_tip(None);
                window::set_pointer(Pointer::Arrow)
            }
            _ => {}
        }
        if a == Some(More)
            && let Some(&(_, under)) = self.scene(b, theme, false).hits.iter().find(|(hit, _)| *hit == More)
        {
            return Outcome::Menu(under);
        }
        let result = a.map_or(Outcome::Stay, |a| self.activate(view, a));
        self.refresh_hunks();
        self.wake_for_notice(view);
        view.request_frame();
        result
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Goal, editor::Editor};
    use super::*;
    use crate::app::windows::{Own, enter};
    use crate::{app::connection::Connection, review::files::Document};

    fn key(code: u16) -> Event {
        Event::Key(Key { kind: Some(KeyKind::Down), code, ..Default::default() })
    }

    /// The files of two windows can wrap alike. The menu of the second hears
    /// it as well, though the first's was told the same.
    #[test]
    fn the_menu_of_each_window_hears_how_its_own_file_wraps() {
        let (one, other) = (Own::default(), Own::default());
        let _here = enter(&one);
        assert!(wrap_is_news(true) && !wrap_is_news(true));
        {
            let _here = enter(&other);
            assert!(wrap_is_news(true));
        }
        assert!(!wrap_is_news(true) && wrap_is_news(false));
    }

    #[test]
    fn save_changes_means_save_though_the_file_can_no_longer_be_saved_by_the_time_it_is_answered() {
        let mut file = Files::empty(1, "/tmp/orbit".into(), Connection::new(None, false));
        let doc = Document { path: "src/render.rs".into(), text: "one\n".into(), revision: [5; 32], crlf: false, editable: true, created: 0 };
        let mut editor = Editor::new(doc, 1);
        editor.field.value = "one, changed\n".into();
        file.editor = Some(editor);
        file.window = (1280, 800);
        assert!(matches!(file.leave(Goal::Close), Outcome::Stay));
        // Its Terminal goes while the question shows: Return still saves,
        // which keeps what was written when it cannot.
        file.attached = false;
        assert_eq!(file.answer(&key(0x24), 1.), Some(Action::SaveThen));
        assert_eq!(file.answer(&key(0x35), 1.), Some(Action::Cancel));
        // Asked when it could not be saved, the question offers to discard,
        // and Return gives no answer that loses it.
        file.question = None;
        assert!(matches!(file.leave(Goal::Close), Outcome::Stay));
        assert_eq!(file.answer(&key(0x24), 1.), Some(Action::Cancel));
        file.answer(&key(0x30), 1.);
        assert_eq!(file.answer(&key(0x24), 1.), Some(Action::Discard));
    }
}
