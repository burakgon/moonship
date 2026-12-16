use super::{Action, Dialog, Files, Job, Outcome, editor::By, layout::Bounds};
use crate::app::{menus::Command, renderer::Mark, sidebar::Rect, text_field::TextField, text_keys, theme::Theme};
use desktop::window::{self, Event, Key, KeyKind, MouseKind, Pointer, View, modifiers::*};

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
            None => self.dialog == Dialog::None && !self.previewing(),
        }
    }
    /// Whether the keyboard moves through its preview.
    pub fn reading(&self) -> bool {
        self.opening.is_none() && self.previewing()
    }
    fn field(&mut self) -> Option<&mut TextField> {
        if self.picking {
            Some(&mut self.query)
        } else {
            self.current_mut()?
                .find
                .as_mut()
                .filter(|f| f.focus)
                .map(|f| &mut f.query)
        }
    }
    fn field_changed(&mut self) {
        if self.picking {
            self.filter()
        } else if let Some(e) = self.current_mut() {
            e.reindex(true)
        }
    }
    fn go(&mut self, delta: isize, b: Bounds) {
        self.chosen = self
            .chosen
            .saturating_add_signed(delta)
            .min(self.results.len().saturating_sub(1));
        let row = self.chosen as f64;
        self.scroll = self
            .scroll
            .clamp((row + 1. - b.page().floor()).max(0.), row)
    }
    fn modify(&mut self, t: &str) {
        if self.on_disk {
            return;
        }
        if let Some(e) = &mut self.editor {
            self.notice = e.replace(t).err();
        }
    }
    fn text(&mut self, t: &str, paste: bool) {
        if self.dialog != Dialog::None {
            return;
        }
        if let Some(f) = self.field() {
            f.clear_composing();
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
    fn modal_key(&mut self, k: &Key) -> Option<Action> {
        use Action::*;
        match (self.dialog, k.code) {
            (_, 0x35) => Some(Cancel),
            (Dialog::Confirm(_), 0x24 | 0x4c)
                if self.attached
                    && self.outside.is_none()
                    && self.editor.as_ref().is_some_and(|e| e.doc.editable) =>
            {
                Some(SaveThen)
            }
            (Dialog::Agent, 0x24 | 0x4c) => Some(Agent(self.provider)),
            (Dialog::Agent, 0x7e | 0x7d | 0x30) => {
                let n = self.agents.len().max(1);
                self.provider = (self.provider
                    + if k.code == 0x7e || k.code == 0x30 && k.modifiers & SHIFT != 0 {
                        n - 1
                    } else {
                        1
                    })
                    % n;
                None
            }
            _ => None,
        }
    }
    fn key(&mut self, view: View, k: &Key, b: Bounds) -> Option<Action> {
        use Action::*;
        if self.dialog != Dialog::None {
            return self.modal_key(k);
        }
        if k.composing {
            if !self.previewing(){self.text(&k.text, false);}
            return None;
        }
        let k = &*text_keys::plain(k, false);
        let shift = k.modifiers & SHIFT != 0;
        let cmd = k.modifiers & COMMAND != 0;
        let ctrl = k.modifiers & CONTROL != 0;
        let primary = cmd || ctrl && cfg!(target_os = "linux");
        let word = k.modifiers & OPTION != 0 || ctrl && cfg!(target_os = "linux");
        if k.code == 0x35 {
            // Held, it has already closed what was in front of the file.
            return (!k.repeat).then_some(if self.previewing(){Source}else{Cancel});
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
                "o" => return Some(if self.picking { Filter } else { Back }),
                "f" => return Some(if self.picking { Filter } else { Find }),
                "s" if !self.picking => return Some(Save),
                "z" | "y" if !self.picking && self.field().is_none() => {
                    return Some(if shift || base == "y" { Redo } else { Undo });
                }
                "g" if !self.picking => return Some(if shift { Prev } else { Next }),
                _ => {}
            }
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
        if self.picking {
            if enter {
                return Some(Pick(self.chosen));
            }
            let step = match k.code {
                0x7e => Some(-1),
                0x7d => Some(1),
                0x74 => Some(-page),
                0x79 => Some(page),
                _ => None,
            };
            if let Some(delta) = step {
                self.go(delta, b);
                return None;
            }
        } else if self.field().is_some() {
            if enter {
                return Some(if shift { Prev } else { Next });
            }
            if k.code == 0x30 {
                if let Some(f) = self.current_mut()?.find.as_mut() {
                    f.focus = false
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
                self.notice = e.sideways(left, by, shift, deleting).err();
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
    fn point(&mut self, m: &window::Mouse, b: Bounds, t: &Theme) -> Option<Action> {
        use Action::*;
        let scene = self.scene(b, t, false);
        let at = scene.hit(m.x, m.y);
        let shift = m.modifiers & SHIFT != 0;
        match m.kind {
            MouseKind::Moved => {
                window::set_pointer(match at {
                    Some(Filter | Find) if scene.field.is_some() => Pointer::Text,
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
                if self.dialog != Dialog::None {
                    return None;
                }
                if at == Some(Code) && let Some(preview) = &mut self.preview {
                    let line=preview.at_y(m.y,b);
                    if m.clicks>=2 {
                        self.show_source(line);
                    } else if let Some(line)=line && let Some(e)=&mut self.editor {
                        let anchor=if shift{preview.selection_anchor.unwrap_or(line)}else{line};
                        preview.selection_anchor=Some(anchor);
                        e.select_lines(anchor-1,line-1);
                    }
                }else if at == Some(Code) {
                    if let Some(e) = self.current_mut() {
                        e.locate(b, m.x, m.y, false, shift, m.clicks)
                    }
                } else if matches!(at, Some(Filter | Find))
                    && let Some(r) = scene.field
                {
                    if !self.picking
                        && let Some(f) = self.current_mut()?.find.as_mut()
                    {
                        f.focus = true
                    }
                    if let Some(f) = self.field() {
                        f.locate(m.x, r, b.scale, shift, m.clicks);
                        f.dragging = true
                    }
                    self.pressed = None
                }
            }
            MouseKind::Dragged if m.button == 0 && self.dialog == Dialog::None => {
                if self.pressed==Some(Code) && let Some(p)=&mut self.preview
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
        self.fit(b);
        let mut a = None;
        match event {
            Event::Key(k) if k.kind == Some(KeyKind::Down) => a = self.key(view, k, b),
            Event::Text(_) | Event::Paste(_) | Event::Marked{..} if self.previewing()=>{}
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
            Event::Mouse(m) => a = self.point(m, b, theme),
            Event::Copy => self.copy(view, false),
            Event::Scroll(s) if s.dy != 0. => {
                let d = if s.precise {
                    -s.dy * scale / b.step as f64
                } else {
                    -s.dy
                };
                self.hover = None;
                self.pressed = None;
                if self.dialog == Dialog::Agent {
                    self.provider = self
                        .provider
                        .saturating_add_signed(d.signum() as isize)
                        .min(self.agents.len().saturating_sub(1))
                } else if self.dialog == Dialog::None && b.body.contains(s.x, s.y) {
                    if self.picking {
                        self.scroll = (self.scroll + d)
                            .clamp(0., (self.results.len() as f64 - b.page()).max(0.))
                    } else if let Some(preview)=&mut self.preview{
                        preview.scroll(if s.precise{-s.dy*scale}else{-s.dy*22.*scale},b);
                    } else if let Some(e) = self.current_mut() {
                        e.scroll(d, b.page())
                    }
                }
            }
            Event::Command(n) => {
                if self.dialog != Dialog::None {
                    if Command::numbered(*n) == Some(Command::CloseTerminal) {
                        a = Some(Cancel)
                    }
                } else {
                    match Command::numbered(*n) {
                        Some(Command::OpenFile) => {
                            a = Some(if self.picking { Filter } else { Back })
                        }
                        Some(Command::CloseTerminal) => a = Some(Close),
                        Some(Command::Find | Command::UseSelectionForFind) => {
                            a = Some(if self.picking { Filter } else { Find })
                        }
                        Some(Command::FindPrevious) => a = Some(Prev),
                        Some(Command::FindNext) => a = Some(Next),
                        Some(Command::SelectAll) => self.select_all(),
                        Some(cmd @ (Command::PageUp|Command::PageDown|Command::ScrollToTop|Command::ScrollToBottom)) if self.previewing()=>{
                            let d=match cmd{Command::PageUp=>-b.body.height as f64,Command::PageDown=>b.body.height as f64,Command::ScrollToTop=>f64::NEG_INFINITY,_=>f64::INFINITY};
                            if let Some(p)=&mut self.preview{p.scroll(d,b);}
                        }
                        Some(
                            command @ (Command::ScrollToTop
                            | Command::PageUp
                            | Command::PageDown
                            | Command::ScrollToBottom),
                        ) if !self.picking => {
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
                window::set_pointer(Pointer::Arrow)
            }
            _ => {}
        }
        let result = if let Some(a) = a {
            if self.picking
                && matches!(a, Pick(_))
                && (self.waiting()
                    || matches!(self.pending.as_ref().map(|p| p.job), Some(Job::Catalog)))
            {
                self.queued = true;
                Outcome::Stay
            } else {
                self.activate(view, a)
            }
        } else {
            Outcome::Stay
        };
        view.request_frame();
        result
    }
}
