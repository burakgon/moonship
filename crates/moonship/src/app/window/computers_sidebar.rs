//! A computer has its own subscription, writer and navigation history.
//! Only the visible one attaches to screens. Looking at a Sidebar must
//! never dial a saved SSH address or create a new Terminal.
use super::super::sidebar::machines::{Action, Group};
use super::*;
use crate::bridge::{self, Computer};

#[derive(Default)]
pub(super) struct Fleet {
    hosts: Vec<Computer>,
    others: HashMap<String, Parked>,
    due: Option<Instant>,
    scan: Option<mpsc::Receiver<Option<Scan>>>,
    pressed: Option<Action>,
    jobs: HashMap<String, mpsc::Receiver<Result<(), String>>>,
    errors: HashMap<String, String>,
    after: Option<(String, bool, Instant)>,
}

struct Parked {
    connection: Connection,
    bar: Bar,
    pages: pages::Pages,
    requests: mpsc::Sender<Ask>,
    alerts: Alerts,
    trail: Trail<Spot>,
    told: bool,
}

impl Parked {
    fn open(view: View, connection: Connection, writer: UnixStream) -> Self {
        let (requests, queue) = mpsc::channel();
        let told = sidebar::Shared::default();
        let bar = Bar::new(told.clone());
        let route = connection.clone();
        let waker = view.waker();
        std::thread::spawn(move || sidebar::follow(&told, &waker, &route, false));
        let route = connection.clone();
        let replies = view.waker();
        std::thread::spawn(move || write(writer, &queue, route.remote(), || route.reconnect(|| true), || replies.wake()));
        Self {
            connection,
            bar,
            pages: pages::Pages::default(),
            requests,
            alerts: Alerts::default(),
            trail: Trail::default(),
            told: false,
        }
    }

    fn ready(&self) -> bool {
        self.told && !self.connection.stale()
    }
}

// File systems, process checks and Unix listeners can stall. A slow
// profile must never hold up the event thread, even on a different host.
struct Scan {
    hosts: Vec<Computer>,
    opened: Vec<(Connection, UnixStream)>,
    obsolete: Vec<Connection>,
}
impl Scan {
    fn read(known: HashMap<String, Connection>, active: String, requested: Option<String>) -> Option<Self> {
        let mut hosts = bridge::computers().ok()?;
        hosts.retain(|h| !h.name.starts_with('@'));
        let mut obsolete = Vec::new();
        for (name, c) in &known {
            if c.outdated() || (c.remote() && !hosts.iter().any(|h| h.name == *name && h.state != "offline")) {
                obsolete.push(c.clone());
            }
        }
        let mut opened = Vec::new();
        for name in std::iter::once("local").chain(hosts.iter().filter(|h| h.state == "online").map(|h| h.name.as_str())) {
            if name == active && requested.as_deref() != Some(name) {
                continue;
            }
            if let Some(route) = known.get(name)
                && !obsolete.iter().any(|old| old.same(route))
            {
                continue;
            }
            let host = if name == "local" {
                None
            } else {
                let Ok(Some(host)) = bridge::online(name) else {
                    continue;
                };
                Some(host)
            };
            let c = Connection::new(host, false);
            if let Ok(writer) = c.stream(false) {
                opened.push((c, writer));
            }
        }
        Some(Self { hosts, opened, obsolete })
    }
}

impl Fleet {
    pub(super) fn has_bot_drafts(&self) -> bool {
        self.others.values().any(|other| other.pages.has_bot_drafts())
    }

    pub(super) fn pressing(&self) -> bool {
        self.pressed.is_some()
    }

    pub(super) fn connecting_to(&self) -> Option<&str> {
        self.after.as_ref().map(|(name, ..)| name.as_str())
    }

    pub(super) fn cancel_visit(&mut self) {
        self.after = None;
    }

    pub(super) fn bar(&self, route: &Connection) -> Option<&Bar> {
        self.others.get(route.name()).filter(|p| p.connection.same(route)).map(|p| &p.bar)
    }

    pub(super) fn waiting(&self) -> usize {
        self.others.values().filter(|p| p.ready()).map(|p| p.bar.waiting()).sum()
    }
    fn change(&mut self, view: View, name: String, connect: bool) {
        if self.jobs.contains_key(&name) {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.errors.remove(&name);
        self.jobs.insert(name.clone(), rx);
        self.due = None;
        let waker = view.waker();
        std::thread::spawn(move || {
            let result = if name == "local" {
                cli::local_connection(true).map(|_| ()).map_err(|e| e.to_string())
            } else {
                bridge::change(if connect { "connect" } else { "disconnect" }, &name, "")
            };
            let _ = tx.send(result);
            waker.wake();
        });
    }

    fn poll(
        &mut self,
        view: View,
        active: &Connection,
        forwards: &mut super::super::forwards::Forwards,
    ) -> bool {
        self.jobs.retain(|name, rx| {
            let result = match rx.try_recv() {
                Ok(result) => result,
                Err(mpsc::TryRecvError::Empty) => return true,
                Err(mpsc::TryRecvError::Disconnected) => Err("Connection stopped".into()),
            };
            self.due = None;
            if let Err(reason) = result {
                if self.after.as_ref().is_some_and(|(n, ..)| n == name) {
                    self.after = None;
                }
                self.errors.insert(name.clone(), reason);
            }
            false
        });
        let mut dirty = false;
        if let Some(job) = &self.scan {
            match job.try_recv() {
                Ok(Some(scan)) => {
                    self.scan = None;
                    self.hosts = scan.hosts;
                    for old in scan.obsolete {
                        forwards.stop_route(&old);
                        let name = old.name();
                        if self.others.get(name).is_some_and(|p| p.connection.same(&old)) {
                            self.pressed = None;
                            self.others.remove(name);
                            old.retire();
                        }
                    }
                    for (route, writer) in scan.opened {
                        let name = route.name().to_owned();
                        if name == active.name() && !self.after.as_ref().is_some_and(|(n, ..)| *n == name) {
                            continue;
                        }
                        if !self.others.contains_key(&name) {
                            self.pressed = None;
                            self.errors.remove(&name);
                            self.others.insert(name, Parked::open(view, route, writer));
                        }
                    }
                    dirty = true;
                }
                Ok(None) | Err(mpsc::TryRecvError::Disconnected) => self.scan = None,
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        if self.scan.is_none() && self.due.is_none_or(|at| Instant::now() >= at) {
            let interval = Duration::from_secs(1);
            self.due = Some(Instant::now() + interval);
            view.waker().wake_after(interval + Duration::from_millis(2));
            let (tx, rx) = mpsc::channel();
            self.scan = Some(rx);
            let mut known = HashMap::from([(active.name().to_owned(), active.clone())]);
            known.extend(self.others.iter().map(|(name, p)| (name.clone(), p.connection.clone())));
            let active = active.name().to_owned();
            let requested = self.after.as_ref().map(|(n, ..)| n.clone());
            let waker = view.waker();
            std::thread::spawn(move || {
                let _ = tx.send(Scan::read(known, active, requested));
                waker.wake();
            });
        }
        for computer in self.others.values_mut() {
            let changed = computer.bar.take().is_some();
            if changed || computer.told {
                dirty |= computer.bar.sync_projects(&computer.connection, view);
            }
            if changed {
                computer.told = true;
                let bar = &computer.bar;
                if computer.alerts.hear(&bar.ids(), bar.heard(), |_| false, Instant::now()) {
                    view.waker().wake_after(alerts::MERGE);
                }
                dirty = true;
            }
        }
        dirty
    }
    fn groups(&self, active: &Connection, grouped: bool) -> Vec<Group> {
        let rows =
            |name: &str| self.others.get(name).filter(|p| p.ready()).map_or_else(Vec::new, |p| p.bar.previews(grouped));
        let mut local = Group::local();
        local.rows = rows("local");
        let mut groups = vec![local];
        for h in &self.hosts {
            let (status, detail) = if self.jobs.contains_key(&h.name) {
                ("connecting", "Updating…".to_owned())
            } else if let Some(reason) = self.errors.get(&h.name) {
                ("offline", format!("Failed · {reason}"))
            } else if h.name == active.name() && h.state == "online" && active.stale() {
                ("retrying", "Reconnecting…".into())
            } else {
                match h.state.as_str() {
                    "online" => (
                        "online",
                        if h.detail.is_empty() {
                            "Online".into()
                        } else {
                            format!("Online · {}", h.detail)
                        },
                    ),
                    "connecting" => ("connecting", "Connecting…".into()),
                    "retrying" => ("retrying", "Reconnecting…".into()),
                    _ => (
                        "offline",
                        if h.detail.is_empty() {
                            "Offline".into()
                        } else {
                            format!("Offline · {}", h.detail)
                        },
                    ),
                }
            };
            groups.push(Group {
                name: h.name.clone(),
                status: status.into(),
                detail,
                rows: rows(&h.name),
            });
        }
        if active.remote() && !groups.iter().any(|g| g.name == active.name()) {
            groups.push(Group {
                name: active.name().into(),
                status: "removed".into(),
                detail: "Removed".into(),
                rows: vec![],
            });
        }
        groups
    }
}

impl Viewer {
    pub(super) fn refresh_machines(&mut self, view: View) {
        if self.bar.is_none() {
            return;
        }
        let connecting = self.fleet.after.is_some();
        if self.fleet.poll(view, &self.connection, &mut self.forwards) {
            self.update_groups(view);
            if let Some(picker) = self.switching.as_mut().filter(|s| s.has_ports()) {
                picker.refresh_ports(self.forwards.list());
            }
        }
        if connecting && self.fleet.after.is_none() {
            self.opening_failed(view, "Could not connect · input paused");
        }
        let due: Vec<_> = self
            .fleet
            .others
            .values_mut()
            .filter_map(|p| p.alerts.due(Instant::now()).map(|alert| (p.connection.clone(), alert)))
            .collect();
        for (route, alert) in due {
            self.deliver_alert(view, &route, alert);
        }
        if self.machine_blocked() {
            self.fleet.after = None;
        }
        if let Some((name, create, until)) = self.fleet.after.clone() {
            if Instant::now() > until {
                self.fleet.after = None;
                self.opening_failed(view, "Connection timed out · input paused");
            } else if !self.fleet.jobs.contains_key(&name) && self.activate(view, &name, None) {
                self.fleet.after = None;
                if create {
                    self.new_tab(view);
                }
            }
        }
    }
    pub(super) fn update_groups(&mut self, view: View) {
        let grouped = self.bar.as_ref().is_some_and(|bar| !bar.projects.list_terminals);
        let groups = self.fleet.groups(&self.connection, grouped);
        if let Some(bar) = &mut self.bar
            && bar.groups_changed(self.connection.name(), groups)
        {
            view.request_frame();
        }
    }

    pub(super) fn terminal_switcher(&self) -> Option<Switcher> {
        let bar = self.bar.as_ref()?;
        let mut entries = Vec::new();
        let mut saved = Vec::new();
        let mut include = |route: &Connection, source: &Bar, trail: &Trail<Spot>| {
            use super::super::switcher::Jump;
            let recent: HashMap<_, _> = source.projects.workspaces.iter()
                .filter_map(|ws| source.workspace_terminal(ws).map(|terminal| (terminal, ws)))
                .collect();
            for id in source.ids() {
                let mut jump = Jump::new(route, source, id);
                if let Some(ws) = recent.get(&id) {
                    if let Some(key) = trail.recent(|s| s.terminal == id).and_then(|s| s.document)
                        && let Some(doc) = self.document_at(route, source, id, key)
                    {
                        entries.push(Jump::document(route, id, ws, doc));
                    } else {
                        jump = jump.last_used(ws);
                    }
                }
                entries.push(jump);
            }
            if source.projects.ready {
                saved.extend(
                    source
                        .projects
                        .workspaces
                        .iter()
                        .filter(|ws| ws.terminals.is_empty())
                        .map(|ws| super::super::switcher::Jump::saved(route, source, ws)),
                );
            }
        };
        // This is the sidebar order even if a computer is collapsed.
        for name in std::iter::once("local").chain(self.fleet.hosts.iter().map(|h| h.name.as_str()))
        {
            if name == self.connection.name() {
                include(&self.connection, bar, &self.trail);
            } else if let Some(other) = self.fleet.others.get(name).filter(|p| p.ready()) {
                include(&other.connection, &other.bar, &other.trail);
            }
        }
        entries.extend(saved);
        entries.extend(super::super::switcher::Jump::commands(&self.connection));
        Some(Switcher::terminals(entries))
    }

    pub(super) fn sync_inbox(&mut self, view: View) {
        let Some(inbox) = &mut self.inbox else { return };
        if !inbox.ticking() { return; }
        let Some(bar) = &self.bar else { return };
        let mut sources = vec![(&self.connection, bar)];
        for name in std::iter::once("local").chain(self.fleet.hosts.iter().map(|h| h.name.as_str())) {
            if name != self.connection.name()
                && let Some(p) = self.fleet.others.get(name).filter(|p| p.ready())
            {
                sources.push((&p.connection, &p.bar));
            }
        }
        inbox.sync(view, &sources);
        if let Some(id) = inbox.opened() {
            native::set_pointer(Pointer::Arrow);
            let _ = self.requests.send((Request::Focus { id }, None));
            view.request_frame();
        }
        if !inbox.visible && !inbox.retain_drafts() { self.inbox = None; }
    }

    pub(super) fn show_waiting(&mut self, view: View) {
        let next = |route: &Connection, bar: &Bar| {
            let id = bar.attention().first().copied()?;
            Some((!bar.needs_reply(id), route.clone(), id))
        };
        let current = self
            .bar
            .as_ref()
            .filter(|_| !self.connection.stale())
            .and_then(|bar| next(&self.connection, bar));
        let others = std::iter::once("local")
            .chain(self.fleet.hosts.iter().map(|h| h.name.as_str()))
            .filter_map(|name| {
                let p = self.fleet.others.get(name).filter(|p| p.ready())?;
                next(&p.connection, &p.bar)
            });
        if let Some((_, route, id)) = current.into_iter().chain(others).min_by_key(|e| e.0) {
            self.visit_terminal(view, &route, id);
        }
    }

    pub(super) fn local_preview(&self) -> Option<super::super::switcher::Local> {
        if !desktop::browser::available() {
            return None;
        }
        let (route, bar) = if self.connection.remote() {
            let local = self.fleet.others.get("local").filter(|p| p.ready())?;
            (&local.connection, &local.bar)
        } else {
            (&self.connection, self.bar.as_ref()?)
        };
        let anchor = bar.browser_target()?;
        (!route.stale() && !route.remote()).then(|| super::super::switcher::Local {
            route: route.clone(),
            anchor,
            name: bar.name(anchor).into_owned(),
        })
    }

    pub(super) fn visit_terminal(&mut self, view: View, route: &Connection, id: u32) {
        if self.machine_blocked() || route.stale() {
            return;
        }
        if self.connection.same(route) {
            if self.bar.as_ref().is_some_and(|b| b.ids().contains(&id)) {
                if let Some(bar) = &mut self.bar {
                    bar.expand_active();
                }
                self.look_at(view, id);
            }
        } else if self.fleet.bar(route).is_some() {
            self.activate(view, route.name(), Some(id));
        }
    }

    pub(super) fn visit_saved(&mut self, view: View, computer: &str, id: &str) {
        if self.machine_blocked() || !self.activate(view, computer, None) {
            return;
        }
        self.resume_workspace(view, id);
    }

    // A workspace opens on its last document or review. Explicit terminal
    // choices (including individual search hits) still select the shell.
    pub(super) fn resume_workspace(&mut self, view: View, id: &str) {
        let Some(bar) = &self.bar else { return };
        let Some(ws) = bar.projects.workspaces.iter().find(|ws| ws.id == id) else { return };
        // Another window may have reopened this while the picker or board was up.
        if let Some(t) = bar.workspace_terminal(ws) {
            self.look_at(view, t);
            self.restore_workspace(view, t);
        } else if bar.projects.ready {
            self.open_workspace_tab(view, id.to_owned());
        }
    }

    fn activate(&mut self, view: View, name: &str, id: Option<u32>) -> bool {
        let Some(current) = &mut self.bar else {
            return false;
        };
        if name == self.connection.name() && !self.connection.stale() {
            current.expand_active();
            view.request_frame();
            return true;
        }
        if !self
            .fleet
            .others
            .get(name)
            .is_some_and(|p| p.ready() && id.is_none_or(|id| p.bar.ids().contains(&id)))
        {
            return false;
        }
        let mut next = self.fleet.others.remove(name).unwrap();
        if let Some(id) = self.heard.take() {
            let _ = self.requests.send((Request::Focused { id, focused: false }, None));
        }
        current.look(None);
        current.browsers.sync(view, true, self.glyphs.scale, false);
        if current.browsers.active.is_some() {
            let _ = view.browser("focus-terminal");
        }
        current.point_at(None);
        for pane in &self.panes {
            current.park_reading(pane.id, pane.reading_position());
        }
        next.bar.inherit(current);
        std::mem::swap(&mut self.connection, &mut next.connection);
        std::mem::swap(current, &mut next.bar);
        self.pages.close();
        std::mem::swap(&mut self.pages, &mut next.pages);
        std::mem::swap(&mut self.requests, &mut next.requests);
        std::mem::swap(&mut self.trail, &mut next.trail);
        std::mem::swap(&mut self.alerts, &mut next.alerts);
        std::mem::swap(&mut self.told, &mut next.told);
        if next.connection.name() == name {
            next.connection.retire();
        } else {
            self.fleet.others.insert(next.connection.name().to_owned(), next);
        }
        #[cfg(target_os = "linux")]
        {
            view.cancel_paste();
            view.set_desktop_commands(!self.connection.remote(), self.updater.is_some());
        }
        self.panes.clear();
        self.pressed = None;
        self.marked = Default::default();
        self.link = None;
        self.context = None;
        self.copied = Arc::default();
        self.foregrounds = Arc::default();
        if std::mem::take(&mut self.copy_wanted) {
            reply_text("");
        }
        self.focused = 0;
        self.update_groups(view);
        if let Some(bar) = &mut self.bar {
            bar.expand_active();
            bar.lay_out(self.size, self.glyphs.scale);
        }
        if let Some(id) = id {
            self.select(view, id, true);
        } else {
            self.show(view);
        }
        self.hear(view);
        true
    }
    fn machine_action(&mut self, view: View, action: Action) {
        use super::super::computers::Map;
        self.fleet.after = None;
        let create = matches!(action, Action::New(_));
        match action {
            Action::Add => self.computers = Some(Map::adding(view)),
            Action::Manage(name) => self.computers = Some(Map::manage(view, &name)),
            Action::Fold(name) => {
                if let Some(bar) = &mut self.bar {
                    bar.fold_machine(name);
                }
            }
            Action::Toggle(name, connect) => {
                self.fleet.change(view, name, connect);
                self.refresh_machines(view);
            }
            Action::Terminal(name, id) => {
                if self.activate(view, &name, Some(id)) {
                    self.restore_workspace(view, id);
                }
            }
            Action::Tab(name, id) => {
                self.activate(view, &name, Some(id));
            }
            Action::Saved(name, id) => {
                self.visit_saved(view, &name, &id);
            }
            Action::Select(name) | Action::New(name) => {
                if self.activate(view, &name, None) {
                    if create {
                        self.new_tab(view);
                    }
                } else {
                    if name == "local" || self.fleet.hosts.iter().any(|h| h.name == name && h.state == "offline") {
                        self.fleet.change(view, name.clone(), true);
                    }
                    self.fleet.due = None;
                    self.fleet.after = Some((name, create, Instant::now() + Duration::from_secs(20)));
                    view.waker().wake_after(Duration::from_millis(20001));
                    self.refresh_machines(view);
                }
            }
        }
        view.request_frame();
    }

    fn machine_blocked(&self) -> bool {
        self.bar.is_none()
            || self.screen.is_some()
            || self.hooking.is_some()
            || self.closing.is_some()
            || self.switching.is_some()
            || self.renaming.is_some()
            || self.changes.is_some()
            || self.computers.is_some()
            || self.inbox.as_ref().is_some_and(|i| i.visible)
    }
    pub(super) fn machine_input(&mut self, view: View, event: &Event) -> bool {
        if self.machine_blocked() {
            self.fleet.pressed = None;
            self.fleet.after = None;
            return false;
        }
        let Event::Mouse(mouse) = event else { return false };
        if mouse.kind == MouseKind::Down {
            self.fleet.after = None;
            self.fleet.pressed = None;
        }
        if self.pressed.is_some() {
            return false;
        }
        let hit = self.bar.as_ref().and_then(|bar| bar.machine_at(mouse.x, mouse.y));
        match mouse.kind {
            MouseKind::Down if mouse.button == 1 => match hit {
                Some(Action::Manage(name) | Action::Select(name) | Action::New(name) | Action::Toggle(name, _))
                    if name != "local" && self.fleet.hosts.iter().any(|h| h.name == name) =>
                {
                    self.machine_action(view, Action::Manage(name));
                    true
                }
                _ => false,
            },
            MouseKind::Down if mouse.button == 0 && hit.is_some() => {
                self.fleet.pressed = hit;
                self.context = None;
                self.point_bar(view, mouse.x, mouse.y);
                true
            }
            MouseKind::Up if mouse.button == 0 && self.fleet.pressed.is_some() => {
                let pressed = self.fleet.pressed.take();
                if let Some(action) = hit
                    && pressed.as_ref() == Some(&action)
                    && (mouse.clicks <= 1 || matches!(action, Action::New(_)))
                {
                    self.machine_action(view, action);
                }
                true
            }
            MouseKind::Dragged if self.fleet.pressed.is_some() => true,
            MouseKind::Moved if hit.is_some() => {
                self.fleet.pressed = None;
                self.hover(view, mouse.x, mouse.y, mouse.modifiers);
                self.point_bar(view, mouse.x, mouse.y);
                true
            }
            _ => false,
        }
    }
}
