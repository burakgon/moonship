use super::*;

impl Pages {
    fn tip<'a>(&'a self, bar: Option<&'a Bar>) -> Option<&'a str> {
        Some(match self.hover.as_ref()? {
            Action::ChooseWorkspace => "Choose a workspace on this computer",
            Action::TaskWorkspace(id)
            | Action::Project(id)
            | Action::Open(id)
            | Action::TaskShortcut(_, Some(id))
            | Action::Bot(bots::Intent::Pick(bots::Picker::Workspace, id)) => {
                &bar?.projects.workspaces.iter().find(|ws| ws.id == *id)?.folder
            }
            Action::TaskShortcut(_, None) => "Start a new workspace for this task",
            Action::Bot(bots::Intent::Terminal) => "Open this bot’s terminal",
            Action::Bot(bots::Intent::Manage) => "Manage instructions and schedule",
            Action::Bot(bots::Intent::Copy) => "Copy the last message",
            Action::Bot(bots::Intent::CopyMessage(..)) => "Copy this message",
            Action::Bot(bots::Intent::Choose(bots::Picker::Workspace)) => "Choose where this bot runs",
            Action::Bot(bots::Intent::Select(id)) => {
                let catalog = &bar?.projects;
                let bot = catalog.bots.iter().find(|bot| bot.id == *id)?;
                &catalog.workspaces.iter().find(|ws| ws.id == bot.workspace)?.folder
            }
            Action::Task(n, intent) => return self.tasks.tip(*n, *intent),
            Action::NewWorkspace(_) => "Create a new branch and workspace from this checkout",
            Action::BoardTask(..) => "Show the linked issue or pull request in GitHub tasks",
            Action::BackToBoard => "Return to the Workspace board",
            Action::Unlink(..) => "Remove the workspace link. GitHub stays unchanged.",
            Action::Forget(_) => "Forget this workspace and keep its files",
            Action::Refresh => "Refresh",
            Action::Scope if self.scoped => "Show all projects",
            Action::Scope => "Show only the current project",
            Action::ResetFilters => "Clear search and show all results",
            Action::Close => "Close",
            Action::Add => {
                if self.active == Some(Tool::Bots) {
                    "New bot"
                } else {
                    "Open folder"
                }
            }
            _ => return None,
        })
    }

    // A confirmation belongs to the visible item the user selected. It
    // must not come back when a filter is cleared or a search is undone.
    fn filter_changed(&mut self) {
        self.presentation_mut().reset();
        self.keyboard = None;
        self.forgetting = None;
        self.selected = None;
        self.tasks.clear_selection();
    }
}

impl Viewer {
    fn perform(&mut self, view: View, action: Action, double: bool) {
        let p = &mut self.pages;
        let confirmation = p.forgetting.take();
        p.editing = action == Action::Query;
        if !p.editing {
            p.search.clear_composing();
        }
        match action {
            Action::Close => p.close(),
            Action::ResetFilters => {
                p.search = TextField::default();
                if !p.tasks.picking() {
                    p.tasks.status = None;
                    p.tasks.filter = tasks::Filter::All;
                }
                p.filter_changed();
            }
            Action::Refresh | Action::Retry => {
                p.notice = None;
                if p.active == Some(Tool::Bots) {
                    p.bots.invalidate();
                }
                if p.active == Some(Tool::Tasks) && !p.tasks.picking() {
                    p.tasks.reload();
                }
                if let Some(bar) = &mut self.bar {
                    bar.projects.refresh();
                }
                view.waker().wake();
            }
            Action::Bot(a) => self.bot_action(view, a),
            Action::Task(n, intent) => self.task_action(view, n, intent, double),
            Action::TaskShortcut(n, id) => {
                if let Some(id) = id {
                    self.perform(view, Action::Open(id), false);
                } else {
                    self.task_action(view, n, tasks::Intent::Select, false);
                    self.task_action(view, n, tasks::Intent::New, false);
                }
            }
            Action::ChooseWorkspace => self.pick_workspace(view, None),
            Action::TaskWorkspace(id) => self.pick_workspace(view, Some(id)),
            Action::TaskFilter(filter) => {
                p.tasks.filter = filter;
                p.filter_changed();
            }
            Action::TaskStatus(status) => {
                p.tasks.status = status;
                if status.is_some() {
                    p.issues.list = true;
                }
                p.filter_changed();
            }
            Action::Query | Action::Keep => {}
            Action::Unlink(id, issue) => {
                if let Some(bar) = &self.bar
                    && bar.projects.ready
                    && !bar.projects.busy()
                    && bar
                        .projects
                        .workspaces
                        .iter()
                        .any(|ws| ws.id == id && ws.issue == issue && !issue.is_empty())
                {
                    p.send(view, &self.connection, Job::Update, &["link", &id, ""]);
                }
            }
            Action::Forget(id) => p.forgetting = Some(id),
            Action::ConfirmForget(id) if confirmation.as_ref() == Some(&id) => {
                if let Some(bar) = &self.bar
                    && !bar.projects.busy()
                    && bar.projects.ready
                    && bar
                        .projects
                        .workspaces
                        .iter()
                        .any(|ws| ws.id == id && ws.terminals.is_empty())
                {
                    p.send(view, &self.connection, Job::Update, &["forget", &id]);
                } else {
                    p.notice = Some("The workspace changed. Check its open terminals.".into());
                }
            }
            Action::ConfirmForget(_) => {}
            Action::List(list) => {
                if !list && p.active == Some(Tool::Tasks) && p.tasks.status.take().is_some() {
                    p.filter_changed();
                }
                let presentation = p.presentation_mut();
                presentation.list = list;
                presentation.follow = true;
            }
            Action::Scope => {
                p.scoped = !p.scoped;
                p.board.reset();
                p.selected = None;
            }
            Action::NewWorkspace(id) => self.new_workspace(view, id),
            Action::BoardTask(id, link) => self.board_task(view, id, link),
            Action::BackToBoard => self.back_to_board(view),
            Action::Project(id) if !double => {
                p.board.follow = true;
                p.selected = Some(id);
            }
            Action::Open(id) | Action::Project(id) => {
                p.close();
                self.resume_workspace(view, &id);
            }

            Action::Stage(id, i) => {
                p.board.follow = true;
                p.selected = Some(id.clone());
                p.send(view, &self.connection, Job::Update, &["move", &id, STAGES[i].0]);
            }
            Action::Add if p.active == Some(Tool::Bots) => self.bot_action(view, bots::Intent::New),
            Action::Add | Action::OpenFolder => {
                p.close();
                self.handle(view, Event::Command(Command::OpenFolder as isize));
            }
        }
    }

    // Up and Down move between cards. Tab steps through their actions
    // and the visible page controls. Only activate an exact, visible hit.
    pub(super) fn action_key(&mut self, view: View, key: &native::Key) -> bool {
        let current = self.pages.keyboard.take();
        if key.code == 0x35 && current.is_some() {
            self.pages.tasks.cancel_confirmation();
            self.pages.forgetting = None;
            return true;
        }
        if key.code != 0x30 && (current.is_none() || !matches!(key.code, 0x24 | 0x4c | 0x31)) {
            return false;
        }
        let Some(scene) = self.page_scene() else { return false };
        let mut actions = Vec::new();
        let mut cards = false;
        for (action, r) in scene.hits {
            let header = match action {
                Action::Project(_) | Action::TaskWorkspace(_) | Action::Task(_, tasks::Intent::Select) => {
                    cards = true;
                    continue;
                }
                Action::Query | Action::Bot(_) | Action::TaskShortcut(..) => continue,
                Action::Refresh
                | Action::BackToBoard
                | Action::Close
                | Action::Add
                | Action::ChooseWorkspace
                | Action::List(_)
                | Action::TaskFilter(_)
                | Action::TaskStatus(_)
                | Action::Scope => true,
                _ => false,
            };
            actions.push((header, r.y, r.x, action));
        }
        if current.is_none() && cards && key.modifiers & modifiers::SHIFT == 0 && actions.iter().all(|a| a.0) {
            return false;
        }
        // Walk the selected card's footer first, then the toolbar. Within
        // each row follow the visible order, even in a narrow window.
        actions.sort_by_key(|a| (a.0, a.1, a.2));
        if key.code == 0x30 {
            let index = actions.iter().position(|a| Some(&a.3) == current.as_ref());
            if let Some((i, _)) = selection(key, index, actions.len()) {
                self.pages.editing = false;
                self.pages.search.clear_composing();
                self.pages.keyboard = Some(actions[i].3.clone());
            }
        } else if let Some(action) = current
            && actions.iter().any(|a| a.3 == action)
        {
            let cancel = match action {
                Action::Task(n, tasks::Intent::Change) => Some(Action::Task(n, tasks::Intent::Cancel)),
                Action::Forget(_) => Some(Action::Keep),
                _ => None,
            };
            self.perform(view, action, false);
            self.pages.keyboard = cancel;
        }
        true
    }

    fn page_key(&mut self, view: View, key: &native::Key) {
        if self.action_key(view, key) {
            return;
        }
        if self.pages.active == Some(Tool::Tasks) && self.task_key(view, key) {
            return;
        }
        let p = &mut self.pages;
        let Some(bar) = &self.bar else { return };
        match key.code {
            0x35 if p.forgetting.take().is_some() => {}
            0x35 if !p.search.value.is_empty() => {
                p.search = TextField::default();
                p.filter_changed();
            }
            0x35 if p.tasks.status.take().is_some() => p.filter_changed(),
            0x35 if p.tasks.filter != tasks::Filter::All => {
                p.tasks.filter = tasks::Filter::All;
                p.filter_changed();
            }
            0x35 if p.from_board.is_some() => self.back_to_board(view),
            0x35 => p.close(),
            0x7e | 0x7d | 0x30 | 0x24 | 0x4c => {
                let mut work = p.workspaces(bar);
                p.board.reading_order(&mut work, &STAGES, |ws| &ws.stage);
                let index = work.iter().position(|w| Some(&w.id) == p.selected.as_ref());
                let Some((i, open)) = selection(key, index, work.len()) else {
                    return;
                };
                let id = work[i].id.clone();
                self.perform(view, Action::Project(id), open);
            }
            0x7b | 0x7c if !p.editing && p.active == Some(Tool::Board) => {
                if let Some(ws) = p
                    .workspaces(bar)
                    .into_iter()
                    .find(|w| Some(&w.id) == p.selected.as_ref())
                    && let Some(i) = STAGES.iter().position(|s| s.0 == ws.stage)
                {
                    let stage = if key.code == 0x7b {
                        i.saturating_sub(1)
                    } else {
                        (i + 1).min(STAGES.len() - 1)
                    };
                    if stage != i {
                        self.perform(view, Action::Stage(ws.id.clone(), stage), false);
                    }
                }
            }
            _ => {
                p.editing = true;
                if p.search.edit_key(view, key) {
                    p.filter_changed();
                }
            }
        }
    }

    pub(in super::super) fn page_input(&mut self, view: View, event: &Event) -> bool {
        if matches!(event, Event::Wake) {
            self.check_page_job(view);
        }
        if !self.pages.visible() || self.workspaces.as_ref().is_some_and(|w| w.visible) {
            return false;
        }
        if !self.pages.route.as_ref().is_some_and(|r| r.same(&self.connection)) {
            self.pages.close();
            view.request_frame();
            return false;
        }
        // Return can commit text from an input method. Only a fresh
        // key press can activate a button or confirm a change.
        let committed;
        let event = match event {
            Event::Key(k) if k.kind == Some(KeyKind::Down) && k.composing => {
                committed = Event::Text(k.text.clone());
                &committed
            }
            Event::Key(k) if k.repeat && matches!(k.code, 0x24 | 0x4c | 0x35) => return true,
            Event::Key(k) if k.repeat && k.code == 0x31 && self.pages.keyboard.is_some() => return true,
            _ => event,
        };
        if self.pages.active == Some(Tool::Bots) && self.bot_input(view, event) {
            view.request_frame();
            return true;
        }
        match event {
            Event::Command(n) => match Command::numbered(*n) {
                Some(Command::Find | Command::SelectAll) => {
                    self.pages.editing = true;
                    self.pages.search.select_all();
                }
                Some(Command::CloseTerminal) => self.pages.close(),
                _ => {
                    self.pages.close();
                    view.request_frame();
                    return false;
                }
            },
            Event::Mouse(m) => {
                let inside = self.page_rect().contains(m.x, m.y);
                if !inside && self.pages.pressed.is_none() {
                    if m.kind == MouseKind::Down {
                        self.pages.close();
                        view.request_frame();
                    } else if self.pages.hover.take().is_some() {
                        view.request_frame();
                    }
                    return false;
                }
                let Some(scene) = self.page_scene() else { return false };
                let hit = if inside { scene.hit(m.x, m.y) } else { None };
                let lane = scene.lanes.iter().find_map(|&(i, r)| r.contains(m.x, m.y).then_some(i));
                let p = &mut self.pages;
                match m.kind {
                    MouseKind::Down if m.button == 0 => {
                        p.keyboard = None;
                        p.editing = hit == Some(Action::Query);
                        if p.editing
                            && let Some(r) = scene.query
                        {
                            p.search
                                .locate(m.x, r, scene.scale, m.modifiers & modifiers::SHIFT != 0, m.clicks);
                        }
                        p.pressed = hit;
                    }
                    MouseKind::Moved | MouseKind::Dragged => {
                        if m.kind == MouseKind::Dragged {
                            if matches!(p.pressed, Some(Action::Project(_))) {
                                p.drag = lane;
                            } else if p.pressed == Some(Action::Query)
                                && let Some(r) = scene.query
                            {
                                p.search.locate(m.x, r, scene.scale, true, 1);
                            }
                        }
                        let changed = p.hover != hit || p.pressed.is_some();
                        native::set_pointer(match &hit {
                            Some(Action::Query) => Pointer::Text,
                            Some(_) => Pointer::Link,
                            None => Pointer::Arrow,
                        });
                        p.hover = hit;
                        self.forget_pointer(view);
                        view.tool_tip(self.pages.tip(self.bar.as_ref()));
                        if !changed {
                            return true;
                        }
                    }
                    MouseKind::Up if m.button == 0 => {
                        let pressed = p.pressed.take();
                        if let Some(target) = p.drag.take().filter(|s| Some(*s) == lane)
                            && let Some(Action::Project(id)) = &pressed
                        {
                            self.perform(view, Action::Stage(id.clone(), target), false);
                        } else if let Some(a) = pressed.filter(|a| Some(a) == hit.as_ref()) {
                            self.perform(view, a, m.clicks > 1);
                        }
                    }
                    _ => {}
                }
            }
            Event::Scroll(s) => {
                if !self.page_rect().contains(s.x, s.y) {
                    return false;
                }
                let Some(scene) = self.page_scene() else { return false };
                let delta = s.dy * if s.precise { 1. } else { 38. };
                if self.pages.active == Some(Tool::Bots) {
                    self.pages.scroll = (self.pages.scroll - delta).clamp(0., scene.max_scroll);
                } else if let Some(&(_, index, max)) = scene.scroll_regions.iter().find(|(r, ..)| r.contains(s.x, s.y))
                {
                    let view = self.pages.presentation_mut();
                    view.follow = false;
                    let offset = &view.positions[index];
                    offset.set((offset.get() - delta).clamp(0., max));
                }
                self.pages.hover = None;
            }
            Event::Text(s) | Event::Paste(s) => {
                let p = &mut self.pages;
                p.editing = true;
                p.search.clear_composing();
                if p.search.insert(s, matches!(event, Event::Paste(_))) {
                    p.filter_changed();
                }
            }
            Event::Marked { text, selected } => {
                self.pages.editing = true;
                self.pages.search.composing = text.clone();
                self.pages.search.composing_cursor = *selected;
            }
            Event::Copy => {
                if let Some(text) = self.pages.search.selected_text() {
                    let _ = view.set_pasteboard_text(text);
                }
                if std::mem::take(&mut self.copy_wanted) {
                    reply_text(&view.pasteboard_text().unwrap_or_default());
                }
            }
            Event::Key(k) if k.kind == Some(KeyKind::Down) => self.page_key(view, k),
            Event::Key(_) | Event::Drop { .. } => {}
            Event::Left | Event::Resized { .. } | Event::Focus(false) => {
                let p = &mut self.pages;
                p.pressed = None;
                p.drag = None;
                p.hover = None;
                view.request_frame();
                return false;
            }
            Event::Open(_) => {
                self.pages.close();
                return false;
            }
            _ => return false,
        }
        view.request_frame();
        true
    }
}
