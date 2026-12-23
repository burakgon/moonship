//! Search in the panel without parking a document or taking a key
//! outside the field. The worker's names never leave the viewer.
use super::*;
use crate::app::{
    files::{Recent, Search, parse},
    look,
    text_field::TextField,
};

/// Where what is typed goes in the field over the files, after its lens:
/// as the shared search field has it, so that nothing moves when the field
/// opens.
pub(super) fn typed_in(field: Rect, scale: f64) -> Rect {
    let px = |n: f64| (n * scale).round() as i32;
    Rect { x: field.x + px(30.), width: (field.width - px(36.)).max(0), ..field }
}

pub(super) struct Filter {
    field: TextField,
    /// The files it looks among, and who looks: none until the folder has
    /// been read.
    among: Option<(Arc<Catalog>, Search)>,
    scope: Option<String>,
    recent: Vec<usize>,
    hits: Vec<usize>,
    selected: usize,
    offset: f64,
    hover: Option<usize>,
    pressed: Option<usize>,
    submit: bool,
}

impl Filter {
    fn new(scope: Option<String>) -> Self {
        Self {
            field: TextField::default(),
            among: None,
            scope,
            recent: vec![],
            hits: vec![],
            selected: 0,
            offset: 0.,
            hover: None,
            pressed: None,
            submit: false,
        }
    }
    /// Whether it waits for the folder to be read.
    fn early(&self) -> bool {
        self.among.is_none()
    }
    /// The same words, to be looked for in the folder as it was read again.
    pub(super) fn anew(self) -> Self {
        Self { among: None, ..self }
    }
    /// The folder has been read: what was typed, and a Return pressed
    /// meanwhile, count.
    fn look_among(&mut self, view: View, catalog: Arc<Catalog>, recent: &Recent) -> bool {
        let Some(worker) = Search::new(view, catalog.clone()) else { return false };
        self.recent = recent.in_project(&catalog);
        self.among = Some((catalog, worker));
        let submit = self.submit;
        self.search();
        self.submit = submit;
        true
    }
    fn waiting(&self) -> bool {
        self.among.as_ref().is_none_or(|(_, worker)| worker.waiting)
    }
    fn search(&mut self) {
        self.submit = false;
        self.hits.clear();
        self.pressed = None;
        self.hover = None;
        self.offset = 0.;
        self.selected = 0;
        if let Some((_, worker)) = &mut self.among {
            worker.filter(&self.field.value, &self.recent);
        }
    }
    fn poll(&mut self, view: View) -> bool {
        let Some((catalog, worker)) = &mut self.among else { return false };
        if let Some(mut hits) = worker.ready() {
            if let Some(prefix) = &self.scope {
                hits.retain(|&i| catalog.paths[i].starts_with(prefix));
            }
            self.hits = hits;
            view.request_frame();
            return std::mem::take(&mut self.submit) && !self.hits.is_empty();
        }
        false
    }
    fn path(&self, i: usize) -> Option<&str> {
        let (catalog, _) = self.among.as_ref()?;
        catalog.paths.get(*self.hits.get(i)?).map(String::as_str)
    }
    fn page(l: &Layout) -> usize {
        (l.list.height / (l.step * 2)) as usize
    }
    fn rows(&self, l: &Layout) -> impl Iterator<Item = (usize, Rect)> {
        let start = self.offset.round() as usize;
        let height = l.step * 2;
        let area = l.list;
        (0..Self::page(l).min(self.hits.len().saturating_sub(start))).map(move |i| {
            (
                start + i,
                Rect {
                    y: area.y + i as i32 * height,
                    height,
                    ..area
                },
            )
        })
    }
    fn step(&mut self, l: &Layout, by: isize) {
        self.selected = self
            .selected
            .saturating_add_signed(by)
            .min(self.hits.len().saturating_sub(1));
        self.offset = self.offset.clamp(
            (self.selected + 1).saturating_sub(Self::page(l).max(1)) as f64,
            self.selected as f64,
        );
        self.hover = None;
        self.submit = false;
    }
    pub(super) fn describe(&self, l: &Layout, out: &mut String) {
        let _ = writeln!(out, "explorer find {} text {}", l.find, self.field.value);
        let _ = writeln!(out, "explorer done {}", l.more);
        for (i, r) in self.rows(l) {
            if let Some(path) = self.path(i) {
                let _ = writeln!(out, "explorer-result {path} {r}");
            }
        }
    }
    pub(super) fn draw(&self, view: View, l: &Layout, p: &mut Paint<'_, '_>, theme: &Theme) {
        let c = &theme.chrome;
        let scale = p.scale;
        let px = |n: f64| (n * scale).round() as i32;
        let title = self.scope.as_ref().map_or_else(
            || "Find file".to_string(),
            |s| format!("Find in {}", s.trim_end_matches('/')),
        );
        p.text(l.title, &title, Style::Heading, Align::Start, c.label);
        p.icon(l.more, Icon::Close, c.secondary);
        look::search(p, l.find, "", true, "", look::State::REST.focused(true), theme);
        if let Some(r) = self
            .field
            .paint_in(Style::Entry, p, theme, typed_in(l.find, scale), true, "File name or path:line")
        {
            view.set_text_cursor(
                r.x.max(0) as usize,
                r.y.max(0) as usize,
                r.width as usize,
                r.height as usize,
            );
        }
        if self.hits.is_empty() {
            let label = if self.waiting() {
                "Finding files…"
            } else {
                "No matching files"
            };
            p.text(
                Rect {
                    height: l.step * 2,
                    ..l.list
                },
                label,
                Style::Message,
                Align::Center,
                c.secondary,
            );
        }
        for (i, r) in self.rows(l) {
            let Some(path) = self.path(i) else { continue };
            if i == self.selected {
                p.fill(r, 5., c.focus);
            } else if self.hover == Some(i) {
                p.fill(r, 5., c.tile);
            }
            p.icon(
                Rect { width: px(31.), ..r },
                Icon::File,
                if i == self.selected {
                    theme.accent()
                } else {
                    c.secondary
                },
            );
            let (dir, name) = path.rsplit_once('/').unwrap_or(("Project root", path));
            let line = Rect {
                x: r.x + px(32.),
                width: r.width - px(41.),
                height: l.step,
                ..r
            };
            p.text(
                Rect {
                    y: r.y + px(3.),
                    ..line
                },
                name,
                Style::Entry,
                Align::Start,
                c.label,
            );
            p.text(
                Rect {
                    y: r.y + l.step - px(3.),
                    ..line
                },
                dir,
                Style::Note,
                Align::Start,
                c.secondary,
            );
        }
    }
}

impl Viewer {
    pub(super) fn find_in_tree(&mut self, view: View, scope: Option<String>) {
        let tree = &mut self.explorer;
        // Also while the folder is being read; not where it cannot be.
        if tree.source.is_none() || tree.catalog.is_none() && tree.error.is_some() {
            return;
        }
        tree.filter = Some(Filter::new(scope));
        tree.pressed = None;
        tree.hover = None;
        self.feed_tree_search(view);
        view.request_frame();
    }

    /// Gives the search over the files their list, once there is one.
    pub(super) fn feed_tree_search(&mut self, view: View) {
        let tree = &mut self.explorer;
        let (Some(filter), Some(catalog)) = (&mut tree.filter, &tree.catalog) else { return };
        if filter.early() && !filter.look_among(view, catalog.clone(), &self.recent_files) {
            tree.filter = None;
            self.search(view, crate::app::finder::Scope::Everything);
        }
    }

    /// Whether the field over the files has the keys, as it does while open.
    pub(in crate::app::window) fn seeks_in_tree(&self) -> bool {
        self.explorer.filter.is_some()
    }

    pub(in crate::app::window) fn tree_search_input(&mut self, view: View, event: &Event) -> bool {
        if self.explorer.filter.is_none() {
            return false;
        }
        let Some(bar) = &self.bar else { return false };
        let panel = bar.panel_area().filter(|_| bar.panel == sidebar::Panel::Files);
        let source = self
            .explorer
            .source
            .as_ref()
            .filter(|s| s.current(&self.connection, bar));
        if self.chrome_blocked()
            || source.is_none()
            || panel.is_none()
            || matches!(event, Event::Close | Event::Open(_))
        {
            self.explorer.filter = None;
            view.request_frame();
            return false;
        }
        let id = source.unwrap().at.terminal;
        let panel = panel.unwrap();
        let scale = self.glyphs.scale;
        let l = Layout::new(panel, scale, &self.explorer);
        let tree = &mut self.explorer;
        let f = tree.filter.as_mut().unwrap();
        let mut changed = false;
        let mut open = false;
        let mut close = false;
        let mut handled = true;
        match event {
            Event::Wake => {
                open = f.poll(view);
                handled = false;
            }
            Event::Text(s) | Event::Paste(s) => {
                changed = f.field.insert(s, matches!(event, Event::Paste(_)));
            }
            Event::Marked { text, selected } => {
                f.field.composing = text.clone();
                f.field.composing_cursor = *selected;
                f.submit = false;
            }
            Event::Copy => {
                if let Some(s) = f.field.selected_text() {
                    let _ = view.set_pasteboard_text(s);
                }
                if std::mem::take(&mut self.copy_wanted) {
                    reply_text(f.field.selected_text().unwrap_or(""));
                }
            }
            Event::Command(n) => match Command::numbered(*n) {
                Some(Command::SelectAll | Command::Find) => f.field.select_all(),
                Some(Command::CloseTerminal) => close = true,
                _ => {
                    close = true;
                    handled = false;
                }
            },
            Event::Key(k) if k.kind == Some(KeyKind::Down) => match k.code {
                0x35 if !k.composing => close = true,
                0x7d if !k.composing => f.step(&l, 1),
                0x7e if !k.composing => f.step(&l, -1),
                0x24 | 0x4c if !k.composing => {
                    if f.waiting() {
                        f.submit = true;
                    } else {
                        open = true;
                    }
                }
                _ => changed = f.field.edit_key(view, k),
            },
            Event::Key(_) => {}
            Event::Resized { .. } => {
                f.step(&l, 0);
                f.pressed = None;
                handled = false;
            }
            Event::Scroll(s) if panel.contains(s.x, s.y) => {
                let dy = if s.precise {
                    s.dy * scale / (2. * l.step as f64)
                } else {
                    s.dy
                };
                f.offset = (f.offset - dy).clamp(0., f.hits.len().saturating_sub(Filter::page(&l)) as f64);
                f.pressed = None;
                f.hover = None;
                f.submit = false;
            }
            Event::Mouse(m) => {
                let inside = panel.contains(m.x, m.y) && m.y >= f64::from(l.title.y);
                let hit = f.rows(&l).find_map(|(i, r)| r.contains(m.x, m.y).then_some(i));
                match m.kind {
                    MouseKind::Down if !inside => {
                        close = true;
                        handled = false;
                    }
                    MouseKind::Down if m.button == 0 => {
                        f.submit = false;
                        f.pressed = hit;
                        if l.more.contains(m.x, m.y) {
                            close = true;
                        }
                        if l.find.contains(m.x, m.y) {
                            let extend = m.modifiers & modifiers::SHIFT != 0;
                            f.field.locate_in(Style::Entry, m.x, typed_in(l.find, scale), scale, extend, m.clicks);
                            f.field.dragging = true;
                        }
                    }
                    MouseKind::Up if m.button == 0 => {
                        f.field.dragging = false;
                        if let Some(i) = f.pressed.take().filter(|i| Some(*i) == hit) {
                            f.selected = i;
                            open = true;
                        } else if !inside {
                            handled = false;
                        }
                    }
                    MouseKind::Dragged if f.field.dragging => {
                        f.field.locate_in(Style::Entry, m.x, typed_in(l.find, scale), scale, true, 1)
                    }
                    MouseKind::Moved => {
                        if !inside {
                            f.hover = None;
                            return false;
                        }
                        native::set_pointer(if l.find.contains(m.x, m.y) {
                            Pointer::Text
                        } else if hit.is_some() || l.more.contains(m.x, m.y) {
                            Pointer::Link
                        } else {
                            Pointer::Arrow
                        });
                        if f.hover == hit {
                            return true;
                        }
                        f.hover = hit;
                    }
                    _ => {}
                }
            }
            _ => return false,
        }
        if changed {
            f.search();
        }
        if open
            && f.field.composing.is_empty()
            && let Some(path) = f.path(f.selected).map(str::to_owned)
        {
            let line = parse(&f.field.value).1.unwrap_or(1);
            tree.filter = None;
            tree.reveal(&l, &path);
            self.open_file(view, id, path, line);
            view.request_frame();
        } else if close {
            tree.filter = None;
        }
        if !matches!(event, Event::Wake) {
            view.request_frame();
        }
        handled
    }
}

impl Explorer {
    pub(super) fn reveal(&mut self, l: &Layout, path: &str) {
        let mut changed = false;
        for (i, _) in path.match_indices('/') {
            changed |= self.expanded.insert(path[..i].to_owned());
        }
        if changed {
            self.rebuild();
        }
        if let Some(i) = self.rows.iter().position(|r| r.path == path) {
            let offset = self.offset.clamp((i + 1).saturating_sub(l.count().max(1)) as f64, i as f64);
            if offset != self.offset {
                self.hover = None;
                self.offset = offset;
            }
        }
    }
}
