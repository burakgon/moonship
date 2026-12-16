use super::{Action, Bar, Outcome, Page, Workspaces, layout::Scene};
use crate::app::{menus::Command, renderer::Mark, theme::Theme};
use desktop::window::{self, Event, Key, KeyKind, MouseKind, Pointer, View, modifiers};

impl Workspaces {
    pub fn draw(
        &self,
        view: View,
        bar: &Bar,
        size: (usize, usize),
        scale: f64,
        theme: &Theme,
        over: &mut Vec<Mark<'_>>,
    ) {
        if !self.visible {
            return;
        }
        let scene = self.scene(bar, size, scale, theme);
        if let Some(r) = scene.cursor {
            view.set_text_cursor(
                r.x.max(0) as usize,
                r.y.max(0) as usize,
                r.width.max(1) as usize,
                r.height.max(1) as usize,
            )
        }
        over.extend(scene.marks)
    }
    /// Whether text of it has the keyboard.
    pub fn typing(&self, bar: &Bar, size: (usize, usize), scale: f64, theme: &Theme) -> bool {
        self.scene(bar, size, scale, theme).cursor.is_some()
    }
    pub fn describe(&self, bar: &Bar, size: (usize, usize), scale: f64, theme: &Theme) -> String {
        if !self.visible {
            return self.making().map(|making| format!("workspace-away {making:?}\n")).unwrap_or_default();
        }
        let mut out = self.scene(bar, size, scale, theme)
            .describe(self.id, self.page, self.problem);
        if let Some(source) = &self.source {
            out.push_str(&format!("workspace-source {}\n", source.id));
            out.push_str(&format!("workspace-project {}\n", crate::app::text_field::visible(&source.label)));
            if source.sharing() {
                out.push_str(&format!("workspace-shared {}\n", source.id));
            }
            if let Some(task) = &source.task {
                out.push_str(&format!("workspace-link {}\n", task.link));
            }
        }
        let start = self.project.as_ref().and_then(|p| self.starting_point(p));
        if let Some(base) = start.filter(|_| !self.sharing()) {
            out.push_str(&format!("workspace-base {}\n", crate::app::text_field::visible(&base.name)));
            if self.page == Page::Create && let Ok(name) = self.name(bar) {
                out.push_str(&format!("workspace-branch ms/{name}\n"));
            }
        }
        if self.page == Page::Create && !self.title.value.is_empty() {
            out.push_str(&format!("workspace-title {}\n", crate::app::text_field::visible(&self.title.value)));
        }
        out
    }
    fn insert(&mut self, text: &str, paste: bool) {
        if let Some(f) = self.field() {
            f.clear_composing();
            if f.insert(text, paste) {
                self.edited()
            }
        }
    }
    fn move_to(&mut self, scene: &Scene, n: isize) {
        let page = scene.page();
        self.at = self
            .at
            .saturating_add_signed(n)
            .min(scene.actions.len().saturating_sub(1));
        self.scroll = self
            .scroll
            .clamp((self.at + 1).saturating_sub(page) as f64, self.at as f64)
            .min(scene.limit());
        self.hover = None;
    }
    fn tab(&mut self, back: bool) {
        use Action::*;
        if self.page != Page::Create {
            return;
        }
        let mut cycle = vec![Title];
        if self.source.as_ref().is_some_and(|source| source.task.is_none()) {
            cycle.push(Project)
        }
        if self.project.as_ref().is_some_and(|p| !p.bases.is_empty()) {
            cycle.push(Base)
        }
        cycle.extend([Program, if self.stuck() { Refresh } else { Create }]);
        let i = cycle.iter().position(|f| *f == self.focus).unwrap_or(0);
        self.focus = cycle[(i + if back { cycle.len() - 1 } else { 1 }) % cycle.len()];
    }
    fn key(&mut self, view: View, k: &Key, scene: &Scene) -> Option<Action> {
        use Action::*;
        if k.composing {
            self.insert(&k.text, false);
            return None;
        }
        let primary = k.modifiers & modifiers::COMMAND != 0
            || cfg!(target_os = "linux") && k.modifiers & modifiers::CONTROL != 0;
        if primary && !k.repeat {
            match k.base.to_ascii_lowercase().as_str() {
                "n" if self.page == Page::List => return Some(New),
                "r" if matches!(self.page, Page::List | Page::Browse | Page::Create) => return Some(Refresh),
                _ => {}
            }
        }
        match k.code {
            0x35 if !k.repeat => {
                return Some(self.back());
            }
            0x30 => self.tab(k.modifiers & modifiers::SHIFT != 0),
            0x24 | 0x4c if !k.repeat => {
                if self.page == Page::Browse && primary {
                    return Some(OpenFolder);
                }
                if self.page == Page::List && self.project.is_none() {
                    return Some(Refresh);
                }
                if self.page == Page::Create {
                    return Some(match self.focus {
                        _ if self.stuck() => Refresh,
                        Title => Create,
                        _ if primary => Create,
                        other => other,
                    });
                }
                return scene
                    .actions
                    .get(self.at.min(scene.actions.len().saturating_sub(1)))
                    .copied();
            }
            0x7b if self.page == Page::Browse && self.filter.value.is_empty() => return Some(Up),
            0x7b if self.field().is_none() && self.page != Page::Create => return Some(Back),
            0x7c if self.page == Page::List && self.query.value.is_empty() => {
                if let Some(Row(i)) = scene.actions.get(self.at) {
                    return Some(More(*i));
                }
            }
            0x7e | 0x7d | 0x74 | 0x79 => {
                let delta = if matches!(k.code, 0x74 | 0x79) {
                    scene.page() as isize
                } else {
                    1
                };
                let up = matches!(k.code, 0x7e | 0x74);
                if self.page == Page::Create {
                    self.tab(up)
                } else {
                    self.move_to(scene, if up { -delta } else { delta })
                }
            }
            _ => {
                if let Some(f) = self.field()
                    && f.edit_key(view, k)
                {
                    self.edited()
                }
            }
        }
        None
    }

    pub fn input(
        &mut self,
        view: View,
        event: &Event,
        bar: &Bar,
        size: (usize, usize),
        scale: f64,
        theme: &Theme,
    ) -> Outcome {
        use Action::*;
        let mut act = None;
        match event {
            Event::Mouse(m) => {
                let scene = self.scene(bar, size, scale, theme);
                let a = scene.hit(m.x, m.y);
                match m.kind {
                    MouseKind::Moved => {
                        window::set_pointer(match a {
                            Some(Title | Search) => Pointer::Text,
                            Some(_) => Pointer::Link,
                            None => Pointer::Arrow,
                        });
                        if self.hover == a {
                            return Outcome::Stay;
                        }
                        self.hover = a;
                    }
                    MouseKind::Down if m.button == 0 => {
                        self.pressed = a;
                        if !scene.panel.contains(m.x, m.y) {
                            act = Some(Close)
                        } else if let Some(input) = a.filter(|a| a.input())
                            && let Some(r) = scene.field
                        {
                            self.focus = input;
                            if let Some(f) = self.field() {
                                f.locate(
                                    m.x,
                                    r,
                                    scale,
                                    m.modifiers & modifiers::SHIFT != 0,
                                    m.clicks,
                                );
                                f.dragging = true;
                            }
                        }
                    }
                    MouseKind::Dragged if m.button == 0 => {
                        if let Some(r) = scene.field
                            && let Some(f) = self.field().filter(|f| f.dragging)
                        {
                            f.locate(m.x, r, scale, true, 1)
                        }
                    }
                    MouseKind::Up if m.button == 0 => {
                        if let Some(f) = self.field() {
                            f.dragging = false
                        }
                        if self.pressed.take() == a && m.clicks == 1 {
                            act = a
                        }
                    }
                    _ => {}
                }
            }
            Event::Key(k) if k.kind == Some(KeyKind::Down) => {
                if self.waits() {
                    if k.code == 0x35 && !k.composing {
                        act = Some(if self.saved() && !self.starting() { Back } else { Close })
                    }
                } else {
                    let scene = self.scene(bar, size, scale, theme);
                    act = self.key(view, k, &scene)
                }
            }
            Event::Text(t) | Event::Paste(t) if !self.waits() => {
                self.insert(t, matches!(event, Event::Paste(_)))
            }
            Event::Marked { text, selected } if !self.waits() => {
                if let Some(f) = self.field() {
                    f.composing = text.clone();
                    f.composing_cursor = *selected
                }
            }
            Event::Copy => {
                if let Some(s) = self.field().and_then(|f| f.selected_text()) {
                    let _ = view.set_pasteboard_text(s);
                }
            }
            Event::Command(n) => match Command::numbered(*n) {
                Some(Command::CloseTerminal | Command::Workspaces) => act = Some(Close),
                Some(Command::SelectAll | Command::Find) => {
                    if let Some(f) = self.field() {
                        f.select_all()
                    }
                }
                _ => {}
            },
            Event::Scroll(s) if !self.waits() && self.page != Page::Create => {
                let scene = self.scene(bar, size, scale, theme);
                if scene.list.contains(s.x, s.y) {
                    self.scroll = (self.scroll
                        - if s.precise {
                            s.dy * scale / scene.height as f64
                        } else {
                            s.dy
                        })
                    .clamp(0., scene.limit());
                    self.hover = None;
                    self.pressed = None;
                }
            }
            Event::Left => {
                self.hover = None;
                self.pressed = None;
                if let Some(f) = self.field() {
                    f.dragging = false
                }
            }
            _ => return Outcome::Stay,
        }
        let result = act.map_or(Outcome::Stay, |a| self.activate(view, bar, a));
        view.request_frame();
        result
    }
}
