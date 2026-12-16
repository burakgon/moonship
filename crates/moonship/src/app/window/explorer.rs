//! One read-only directory tree beside the live panes. It only asks for
//! names. Opening a document goes through the editor's normal checks.
mod filter;
mod menu;
mod status;
use super::*;
use crate::app::card::{Paint, tint};
use crate::app::icons::Icon;
use crate::review::files::{self, Answer, Call, Catalog, Issue};
use std::{collections::HashSet, fmt::Write as _};

#[derive(Clone)]
struct Source {
    computer: Connection,
    terminal: u32,
    folder: String,
    branch: Option<String>,
}
impl Source {
    fn same_folder(&self, computer: &Connection, folder: &str) -> bool {
        computer.same(&self.computer) && self.folder == folder
    }

    fn current(&self, computer: &Connection, bar: &Bar) -> bool {
        computer.same(&self.computer)
            && !computer.retired()
            && !computer.stale()
            && bar.focus() == Some(self.terminal)
            && self
                .branch
                .as_deref()
                .is_none_or(|name| bar.projects.branch(self.terminal) == Some(name))
            && bar.works_in(self.terminal) == Some(self.folder.as_str())
    }
}

struct Reading {
    source: Source,
    reply: mpsc::Receiver<files::Result<Catalog>>,
    status: mpsc::Receiver<status::Changes>,
}

// Retain just disclosure and scroll positions for recently viewed
// folders. A directory is always read again after leaving the project.
struct Position {
    source: Source,
    expanded: HashSet<String>,
    offset: f64,
}

#[derive(Default)]
pub(super) struct Explorer {
    source: Option<Source>,
    pending: Option<Reading>,
    recent: VecDeque<Position>,
    badges: status::Changes,
    badges_pending: Option<(Source, mpsc::Receiver<status::Changes>)>,
    filter: Option<filter::Filter>,
    menu: Option<menu::Target>,
    catalog: Option<Arc<Catalog>>,
    error: Option<Issue>,
    revealed: Option<u64>,
    expanded: HashSet<String>,
    rows: Vec<Row>,
    offset: f64,
    hover: Option<Action>,
    pressed: Option<Action>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Action {
    Find,
    Refresh,
    Row(usize),
}

struct Row {
    path: usize,
    start: usize,
    end: usize,
    depth: usize,
    directory: bool,
}
impl Row {
    fn path<'a>(&self, catalog: &'a Catalog) -> &'a str {
        &catalog.paths[self.path][..self.end]
    }
    fn label<'a>(&self, catalog: &'a Catalog) -> &'a str {
        &catalog.paths[self.path][self.start..self.end]
    }
}

// Catalog paths are sorted. A directory owns a contiguous run, including
// when a file such as "app.rs" sits next to "app/". Keep only offsets.
fn expand(catalog: &Catalog, opened: &HashSet<String>, prefix: &str, depth: usize, rows: &mut Vec<Row>) {
    let start = prefix.len();
    let paths = &catalog.paths;
    let first = paths.partition_point(|p| p.as_str() < prefix);
    let mut dirs = Vec::new();
    let mut i = first;
    while let Some(path) = paths.get(i).filter(|path| path.starts_with(prefix)) {
        let Some(relative) = path[start..].find('/') else {
            i += 1;
            continue;
        };
        let end = start + relative;
        dirs.push(Row {
            path: i,
            start,
            end,
            depth,
            directory: true,
        });
        let sub = &path[..=end];
        i += paths[i..].partition_point(|p| p.starts_with(sub));
    }
    let order = |a: &Row, b: &Row| status::natural(a.label(catalog), b.label(catalog));
    dirs.sort_unstable_by(order);
    for dir in dirs {
        let sub = &paths[dir.path][..=dir.end];
        let show = opened.contains(dir.path(catalog));
        rows.push(dir);
        if show {
            expand(catalog, opened, sub, depth + 1, rows);
        }
    }
    let files_from = rows.len();
    for (j, path) in paths[first..i].iter().enumerate() {
        if !path[start..].contains('/') {
            rows.push(Row {
                path: first + j,
                start,
                end: path.len(),
                depth,
                directory: false,
            });
        }
    }
    rows[files_from..].sort_unstable_by(order);
}

impl Explorer {
    /// Whether its search has the keyboard, as it does while it is open.
    pub(super) fn searching(&self) -> bool {
        self.filter.is_some()
    }

    pub(super) fn catalog(&self, computer: &Connection, bar: &Bar, id: u32) -> Option<Arc<Catalog>> {
        let source = self.source.as_ref()?;
        if source.terminal != id || !source.current(computer, bar) {
            return None;
        }
        self.catalog.clone()
    }

    fn rebuild(&mut self) {
        self.rows.clear();
        self.pressed = None;
        self.hover = None;
        if let Some(catalog) = &self.catalog {
            expand(catalog, &self.expanded, "", 0, &mut self.rows);
        }
    }

    /// Reveal a document opened from a diff, search result or another tab
    /// once. Later typing must respect a manual collapse or scroll.
    fn follow_document(&mut self, file: &crate::app::files::Files, panel: Rect, scale: f64) -> bool {
        if self.revealed == Some(file.tab)
            || self.pressed.is_some()
            || self.menu.is_some()
            || self.filter.is_some()
            || !self.source.as_ref().is_some_and(|s| s.same_folder(&file.connection, &file.folder))
        {
            return false;
        }
        let (Some(path), Some(catalog)) = (file.path(), &self.catalog) else { return false };
        self.revealed = Some(file.tab);
        if catalog.paths.binary_search_by(|p| p.as_str().cmp(path)).is_err() {
            return false;
        }
        self.reveal(&Layout::new(panel, scale), path);
        true
    }

    fn load(&mut self, waker: Waker) {
        let Some(source) = &self.source else { return };
        let computer = source.computer.clone();
        let request = Call::list(source.terminal, &source.folder);
        let (tx, rx) = mpsc::channel();
        self.error = None;
        self.badges_pending = None;
        let (tx_badges, rx_badges) = mpsc::channel();
        let at = source.clone();
        self.pending = Some(Reading {
            status: rx_badges,
            source: source.clone(),
            reply: rx,
        });
        if std::thread::Builder::new()
            .name("explorer".into())
            .spawn(move || {
                let result = computer
                    .stream(false)
                    .map_err(|_| Issue::Offline)
                    .and_then(|s| files::run(s, computer.remote(), request))
                    .and_then(|answer| match answer {
                        Answer::List(catalog) => Ok(catalog),
                        _ => Err(Issue::Changed),
                    });
                let root = result.as_ref().ok().filter(|c| c.git).map(|c| c.root.clone());
                if tx.send(result).is_ok() {
                    waker.wake();
                    if let Some(root) = root
                        && let Some(status) = status::read(&at, &root)
                        && tx_badges.send(status).is_ok()
                    {
                        waker.wake();
                    }
                }
            })
            .is_err()
        {
            self.pending = None;
            self.error = Some(Issue::Busy);
        }
    }

    // A successful save changes Git status even when every file name
    // remains the same. Keep the visible tree, filter and expansion.
    pub(super) fn refresh_changes(&mut self, view: View, computer: &Connection, folder: &str) {
        let Some(source) = self.source.as_ref().filter(|s| s.same_folder(computer,folder)) else { return };
        if self.pending.is_some() {
            self.load(view.waker());
            return;
        }
        let Some(catalog) = self.catalog.as_ref().filter(|c| c.git) else {return};
        let root = catalog.root.clone();
        let at = source.clone();
        let (tx,rx) = mpsc::channel();
        let waker = view.waker();
        self.badges_pending = Some((source.clone(),rx));
        let _ = std::thread::Builder::new().name("file-status".into()).spawn(move || {
            if let Some(status)=status::read(&at,&root) && tx.send(status).is_ok() {
                waker.wake();
            }
        });
    }

    fn clear_details(&mut self) {
        self.badges.clear();
        self.badges_pending = None;
        self.filter = None;
        self.menu = None;
    }
    fn leave(&mut self) {
        self.clear_details();
        self.revealed = None;
        if let Some(source) = self.source.take() {
            self.recent
                .retain(|p| !p.source.computer.retired() && !p.source.computer.stale());
            if !source.computer.retired() && !source.computer.stale() && (!self.expanded.is_empty() || self.offset > 0.)
            {
                self.recent.push_front(Position {
                    source,
                    expanded: std::mem::take(&mut self.expanded),
                    offset: self.offset,
                });
                self.recent.truncate(16);
            }
            self.expanded.clear();
            self.offset = 0.;
            self.error = None;
            self.catalog = None;
            self.rows = vec![];
            self.hover = None;
            self.pressed = None;
        }
    }

    pub(super) fn sync(&mut self, bar: &Bar, computer: &Connection, view: View) {
        if computer.retired() || computer.stale() {
            self.leave();
            self.pending = None;
            return;
        }
        let Some((terminal, folder)) = bar.focus().and_then(|id| Some((id, bar.works_in(id)?))) else {
            self.leave();
            return;
        };
        let branch = bar.projects.branch(terminal);
        if let Some(source) = &mut self.source
            && source.same_folder(computer, folder)
        {
            if source.branch.as_deref() != branch {
                // The first directory read and project listing can race.
                // Only a subsequent switch invalidates file names. Preserve
                // disclosure, scroll position and any open editor draft.
                if source.branch.is_some() {
                    self.catalog = None;
                    self.rows.clear();
                    self.badges.clear();
                    self.badges_pending = None;
                    self.filter = None;
                    self.menu = None;
                    self.pressed = None;
                    self.hover = None;
                    self.error = None;
                } else if let Some(job) = &mut self.pending
                    && job.source.same_folder(computer, folder)
                {
                    job.source.branch = branch.map(str::to_owned);
                }
                source.branch = branch.map(str::to_owned);
            }
            if source.terminal != terminal {
                // File operations still carry the new terminal, the live
                // directory and the host's project and revision keys.
                source.terminal = terminal;
                self.filter = None;
                self.menu = None;
                self.hover = None;
                self.pressed = None;
                self.error = None;
            }
        } else {
            self.leave();
            if let Some(i) = self.recent.iter().position(|p| p.source.same_folder(computer, folder))
                && let Some(pos) = self.recent.remove(i)
            {
                self.expanded = pos.expanded;
                self.offset = pos.offset;
            }
            self.source = Some(Source {
                computer: computer.clone(),
                terminal,
                folder: folder.to_owned(),
                branch: branch.map(str::to_owned),
            });
        }
        // During rapid tab changes keep at most one read in progress on
        // this route. Ignore its result if the source has changed.
        if self
            .pending
            .as_ref()
            .is_some_and(|job| !computer.same(&job.source.computer))
        {
            self.pending = None;
        }
        if let Some(job) = &self.pending {
            let result = match job.reply.try_recv() {
                Err(mpsc::TryRecvError::Empty) => return,
                Err(mpsc::TryRecvError::Disconnected) => Err(Issue::Offline),
                Ok(result) => result,
            };
            let current = job.source.current(computer, bar);
            let job = self.pending.take().unwrap();
            if current {
                self.clear_details();
                match result {
                    Ok(catalog) => {
                        self.catalog = Some(Arc::new(catalog));
                        self.badges_pending = Some((job.source, job.status));
                    }
                    Err(issue) => {
                        self.error = Some(issue);
                        self.catalog = None;
                    }
                }
                self.rebuild();
                view.request_frame();
            }
        }
        if let Some((source, rx)) = &self.badges_pending {
            match rx.try_recv() {
                Ok(status) if source.same_folder(computer, folder) && source.branch.as_deref() == branch => {
                    self.badges = status;
                    self.badges_pending = None;
                    view.request_frame();
                }
                Err(mpsc::TryRecvError::Empty) => {}
                _ => self.badges_pending = None,
            }
        }
        if self.pending.is_none() && self.catalog.is_none() && self.error.is_none() {
            self.load(view.waker());
        }
    }
}

struct Layout {
    title: Rect,
    find: Rect,
    refresh: Rect,
    list: Rect,
    step: i32,
}
impl Layout {
    fn new(panel: Rect, scale: f64) -> Self {
        let px = |n: f64| (scale * n).round() as i32;
        let title = Rect {
            x: panel.x + px(12.),
            y: panel.y + px(48.),
            width: panel.width - px(52.),
            height: px(26.),
        };
        let refresh = Rect {
            x: panel.x + panel.width - px(34.),
            width: px(26.),
            ..title
        };
        let find = Rect {
            x: panel.x + px(10.),
            y: title.y + title.height + px(4.),
            width: panel.width - px(20.),
            height: px(26.),
        };
        let y = find.y + find.height + px(6.);
        let list = Rect {
            x: panel.x + px(6.),
            y,
            width: panel.width - px(12.),
            height: (panel.y + panel.height - y - px(4.)).max(0),
        };
        Self {
            title,
            refresh,
            find,
            list,
            step: px(25.).max(1),
        }
    }
    fn count(&self) -> usize {
        (self.list.height / self.step) as usize
    }
    fn offset(&self, tree: &Explorer) -> usize {
        (tree.offset.round() as usize).min(tree.rows.len().saturating_sub(self.count()))
    }
    fn actions(&self, tree: &Explorer) -> impl Iterator<Item = (Action, Rect)> {
        let skip = self.offset(tree);
        let list = self.list;
        let step = self.step;
        [(Action::Find, self.find), (Action::Refresh, self.refresh)]
            .into_iter()
            .chain((0..self.count().min(tree.rows.len())).map(move |i| {
                (
                    Action::Row(i + skip),
                    Rect {
                        y: list.y + i as i32 * step,
                        height: step,
                        ..list
                    },
                )
            }))
    }
}

impl Explorer {
    pub(super) fn describe(&self, panel: Rect, scale: f64, out: &mut String) {
        let l = Layout::new(panel, scale);
        if let Some(f) = &self.filter {
            return f.describe(&l, out);
        }
        if self.rows.is_empty() && self.pending.is_some() {
            let _ = writeln!(out, "explorer loading {}", l.list);
        }
        for (action, r) in l.actions(self) {
            match action {
                Action::Find => {
                    let _ = writeln!(out, "explorer find {r}");
                }
                Action::Refresh => {
                    let _ = writeln!(out, "explorer refresh {r}");
                }
                Action::Row(i) => {
                    let Some(catalog) = &self.catalog else { continue };
                    let row = &self.rows[i];
                    let kind = if row.directory { "folder" } else { "file" };
                    let _ = writeln!(out, "explorer-{kind} {} {r}", row.path(catalog));
                    if let Some(badge) = self.badges.get(row.path(catalog)) {
                        let _ = writeln!(out, "explorer-status {} {r} {}", row.path(catalog), badge.label());
                    }
                }
            }
        }
    }

    pub(super) fn draw(
        &self,
        view: View,
        panel: Rect,
        selected: Option<&str>,
        scale: f64,
        theme: &Theme,
        marks: &mut Vec<Mark<'_>>,
    ) {
        let mut p = Paint { marks, scale };
        let px = |v: f64| (v * scale).round() as i32;
        let c = &theme.chrome;
        let layout = Layout::new(panel, scale);
        if let Some(f) = &self.filter {
            return f.draw(view, &layout, &mut p, theme);
        }
        let folder = self
            .catalog
            .as_ref()
            .map(|c| c.root.as_str())
            .or_else(|| self.source.as_ref().map(|s| s.folder.as_str()));
        let name = folder
            .and_then(|f| Path::new(f).file_name()?.to_str())
            .unwrap_or("Files");
        p.text(layout.title, name, Style::Title, Align::Start, c.label);
        if self.rows.is_empty() {
            let label = if let Some(error) = self.error {
                error.short()
            } else if self.pending.is_some() {
                "Loading files…"
            } else if self.source.is_none() {
                "Select a terminal to see files"
            } else {
                "No files in this folder"
            };
            p.text(
                Rect {
                    y: layout.list.y + px(8.),
                    height: px(22.),
                    ..layout.list
                },
                label,
                Style::Message,
                Align::Center,
                c.secondary,
            );
        }
        for (a, r) in layout.actions(self) {
            let hover = Some(a) == self.hover;
            let ink = if hover { c.label } else { c.secondary };
            if hover {
                p.fill(r, 5., c.tile);
            }
            match a {
                Action::Find => {
                    if !hover {
                        p.fill(r, 5., c.group);
                    }
                    let key = if cfg!(target_os = "linux") {
                        "Ctrl+Shift+L"
                    } else {
                        "⌘O"
                    };
                    p.find(r, "Find file", key, ink);
                }
                Action::Refresh => p.icon(r, Icon::Refresh, ink),
                Action::Row(i) => {
                    let Some(catalog) = &self.catalog else { continue };
                    let row = &self.rows[i];
                    if !row.directory && Some(row.path(catalog)) == selected {
                        p.fill(r, 5., c.focus);
                    }
                    let offset = (px(13.) * row.depth as i32).min(r.width / 2);
                    let start = r.x + offset + px(2.);
                    if row.directory {
                        let caret = if self.expanded.contains(row.path(catalog)) {
                            Icon::Down
                        } else {
                            Icon::Right
                        };
                        p.icon(
                            Rect {
                                x: start,
                                width: px(16.),
                                ..r
                            },
                            caret,
                            ink,
                        );
                    }
                    let icon = if row.directory { Icon::Folder } else { Icon::File };
                    let color = if row.directory { ink } else { c.secondary };
                    p.icon(
                        Rect {
                            x: start + px(16.),
                            width: px(20.),
                            ..r
                        },
                        icon,
                        color,
                    );
                    let badge = self.badges.get(row.path(catalog));
                    if let Some(b) = badge {
                        b.draw(
                            &mut p,
                            Rect {
                                x: r.x + r.width - px(31.),
                                width: px(27.),
                                ..r
                            },
                            theme,
                        );
                    }
                    p.text(
                        Rect {
                            x: start + px(40.),
                            width: r.width - offset - px(if badge.is_some() { 78. } else { 48. }),
                            ..r
                        },
                        row.label(catalog),
                        Style::Entry,
                        Align::Start,
                        c.label,
                    );
                }
            }
        }
        let list = layout.list;
        if self.rows.len() > layout.count() {
            let h = (list.height * layout.count() as i32 / self.rows.len() as i32).max(px(18.));
            let y = (list.height - h) * layout.offset(self) as i32 / (self.rows.len() - layout.count()) as i32;
            p.fill(
                Rect {
                    x: panel.x + panel.width - px(5.),
                    y: list.y + y,
                    width: px(3.),
                    height: h,
                },
                1.5,
                tint(c.secondary, 95),
            );
        }
    }
}

impl Viewer {
    pub(super) fn sync_explorer(&mut self, view: View) {
        let (behind, reviewing) = (self.behind(), self.reviewing());
        if let Some(bar) = &self.bar {
            if let Some(picker) = &mut self.switching
                && let Some(launch) = &picker.launcher
            {
                self.explorer.sync(bar, &self.connection, view);
                let current = launch.current(&self.connection, bar);
                let catalog = self.explorer.catalog(&self.connection, bar, launch.terminal);
                if picker.update_launch(
                    view,
                    catalog,
                    self.explorer.pending.is_some(),
                    &self.recent_files,
                    current,
                ) {
                    self.switch_to(view, Some(0));
                }
            } else if let Some(panel) = bar.inspector() {
                if !self.pages.visible() && !reviewing {
                    self.explorer.sync(bar, &self.connection, view);
                    if let Some(file) = behind.and_then(|key| self.editors.file(key)).or(self.files.as_deref()) {
                        if self.explorer.follow_document(file, panel, self.glyphs.scale) {
                            view.request_frame();
                        }
                    } else {
                        self.explorer.revealed = None;
                    }
                }
            } else {
                self.explorer.leave();
            }
        }
    }
    pub(super) fn explorer_input(&mut self, view: View, event: &Event) -> bool {
        if self.services.tool().is_some() {
            return false;
        }
        if matches!(
            event,
            Event::Left | Event::Resized { .. } | Event::Focus(false) | Event::Command(_)
        ) {
            self.explorer.hover = None;
            self.explorer.pressed = None;
        }
        if (self.has_dialog() && !self.files.as_ref().is_some_and(|f| f.alongside_tree()))
            || self.pressed.is_some()
            || self.pressed_tool.is_some()
        {
            return false;
        }
        let Some(bar) = &self.bar else { return false };
        let Some(panel) = bar.inspector() else { return false };
        let layout = Layout::new(panel, self.glyphs.scale);
        let tree = &mut self.explorer;
        if let Event::Scroll(scroll) = event
            && panel.contains(scroll.x, scroll.y)
        {
            let delta = if scroll.precise {
                scroll.dy * self.glyphs.scale / f64::from(layout.step)
            } else {
                scroll.dy
            };
            tree.offset = (tree.offset - delta).clamp(0., tree.rows.len().saturating_sub(layout.count()) as f64);
            tree.hover = None;
            tree.pressed = None;
            view.request_frame();
            return true;
        }
        let Event::Mouse(m) = event else { return false };
        let inside = panel.contains(m.x, m.y) && !bar.inspector_grip(m.x, m.y);
        if !inside && tree.pressed.is_none() {
            if tree.hover.take().is_some() {
                view.request_frame();
            }
            return false;
        }
        let hit = layout
            .actions(tree)
            .find_map(|(a, r)| r.contains(m.x, m.y).then_some(a));
        let active = tree
            .source
            .as_ref()
            .filter(|source| source.current(&self.connection, bar))
            .map(|s| s.terminal);
        match m.kind {
            MouseKind::Moved | MouseKind::Dragged => {
                if tree.hover != hit {
                    tree.hover = hit;
                    view.request_frame();
                }
                view.tool_tip(match hit {
                    Some(Action::Refresh) => Some("Refresh files"),
                    Some(Action::Row(i)) => tree.catalog.as_ref().map(|c| tree.rows[i].path(c)),
                    _ => None,
                });
                native::set_pointer(if hit.is_some() { Pointer::Link } else { Pointer::Arrow });
                self.forget_pointer(view);
            }
            MouseKind::Down
                if m.button == 1
                    || cfg!(target_os = "macos") && m.button == 0 && m.modifiers & modifiers::CONTROL != 0 =>
            {
                if let Some(Action::Row(i)) = hit {
                    self.file_menu(view, i);
                }
            }
            MouseKind::Down if m.button == 0 => tree.pressed = hit,
            MouseKind::Up if m.button == 0 => {
                let Some(action) = tree.pressed.take().filter(|a| Some(*a) == hit) else {
                    return true;
                };
                let Some(id) = active else { return true };
                match action {
                    Action::Find => self.find_in_tree(view, None),
                    Action::Refresh if tree.pending.is_none() => tree.load(view.waker()),
                    Action::Refresh => {}
                    Action::Row(i) => {
                        let Some(catalog) = &tree.catalog else { return true };
                        let row = &tree.rows[i];
                        let path = row.path(catalog).to_owned();
                        if row.directory {
                            if !tree.expanded.remove(&path) {
                                tree.expanded.insert(path);
                            }
                            tree.rebuild();
                            tree.offset = layout.offset(tree) as f64;
                        } else {
                            self.hide_inbox();
                            self.open_file(view, id, Some((path, 1)));
                        }
                    }
                }
                view.request_frame();
            }
            _ => {}
        }
        true
    }
}

impl Viewer {
    pub(super) fn launch_tab(&mut self, view: View) {
        let Some(bar) = self.bar.as_ref() else {
            return;
        };
        let Some(launcher) = super::super::switcher::Launcher::new(view, &self.connection, bar) else {
            self.new_tab(view);
            return;
        };
        self.set_aside();
        self.switching = Some(Switcher::launch(launcher));
        self.pressed = None;
        self.sync_explorer(view);
        view.request_frame();
    }

    pub(super) fn launch_choice(
        &mut self,
        view: View,
        launcher: Box<super::super::switcher::Launcher>,
        index: Option<u32>,
    ) {
        use crate::app::switcher::Open;
        let current = self.bar.as_ref().is_some_and(|b| launcher.current(&self.connection, b));
        let source = launcher.terminal;
        let op = index.and_then(|i| launcher.take(i));
        let Some(op) = op.filter(|_| current) else {
            view.request_frame();
            return;
        };
        match op {
            Open::Run(cmd) => self.handle(view, Event::Command(cmd as isize)),
            Open::Tab(id) => {
                if self.bar.as_ref().is_some_and(|b| b.has_terminal(id)) {
                    self.look_at(view, id);
                }
            }
            Open::Agent(name) => {
                self.open_task(view, source);
                if let Some(inbox) = &mut self.inbox {
                    inbox.prefer_agent(view, name);
                }
            }
            Open::File(path, line) => self.open_file(view, source, Some((path, line))),
            Open::Url(url) => {
                self.leave_document();
                if !self.connection.remote()
                    && desktop::browser::available()
                    && let Err(e) = view.browser(&format!("open {source} {url}"))
                {
                    eprintln!("moonship: {e}");
                }
            }
        }
        view.request_frame();
    }
}
