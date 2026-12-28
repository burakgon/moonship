use super::*;
use crate::app::files::{Files, Outcome, Within};
use crate::app::menus::Reach;

impl Viewer {
    pub(super) fn file_area(&self) -> Rect {
        self.bar.as_ref().map(Bar::file_area).unwrap_or_else(|| self.main_workspace())
    }

    /// What the button that gives chosen lines to an agent says: the one
    /// agent of the workspace by its name, or a choice still to make.
    pub(super) fn ask_label(&self, id: u32) -> String {
        let agents = self.agents_beside(id);
        let app = match agents.as_slice() {
            [(agent, _)] => self.bar.as_ref().and_then(|bar| bar.terminal_facts(*agent)).map(|facts| facts.agent().to_owned()),
            _ => None,
        };
        match app.filter(|app| !app.is_empty()) {
            Some(app) => format!("Ask {}", crate::app::new_workspace::title(&app)),
            None => "Ask an agent".into(),
        }
    }

    /// A file of the project Terminal `id` is in, by its path from the folder
    /// that works in, or its whole one. Where the files go by repository it is
    /// read in its own, as the tree of files opens it.
    pub(super) fn open_file(&mut self, view: View, id: u32, path: String, line: usize) {
        let Some(bar) = &self.bar else { return };
        let at = if id == 0 { bar.files_in_front().unwrap_or_default() } else { bar.stands_at(id) };
        match bar.holds_file(&at, &path) {
            Some((at, path)) => {
                let within = Within(at.folder.clone());
                self.open_within(view, at, path, line, Some(within));
            }
            None => self.open_within(view, at, path, line, None),
        }
    }

    /// The same file over the chat of Terminal `id` (0.53): what is in front
    /// beside that stays there.
    pub(super) fn glance_file(&mut self, view: View, id: u32, path: String, line: usize) {
        let Some(bar) = &self.bar else { return };
        let stands = bar.stands_at(id);
        let (at, named, within) = match bar.holds_file(&stands, &path) {
            Some((at, named)) => {
                let within = Within(at.folder.clone());
                (at, named, Some(within))
            }
            None => (stands.clone(), path.clone(), None),
        };
        crate::app::talk::mentions::opened(self.connection.name(), &at.folder, &named);
        let way = if at.folder == stands.folder { String::new() } else { crate::app::projects::way(&stands.folder, &at.folder) };
        let project = bar.called_at(&at);
        let tree = self.explorer.catalog(&self.connection, bar, &at);
        let mut file = Files::open(view, at, self.connection.clone(), (named, line), tree, within);
        file.project = project;
        self.talks.put_glance(&self.connection, id, crate::app::talk::glance::Looked { file: file.over_chat("Add to Chat"), path, line, way });
        view.request_frame();
    }

    /// A file of a workspace, by its path there. It opens through a Terminal
    /// that stands in the workspace, the one given if that does: its shell
    /// can have gone to another project since. Where the files go by
    /// repository, one is read by the id of its own.
    pub(super) fn open_file_of(&mut self, view: View, workspace: &str, id: u32, path: String, line: usize) {
        let Some(bar) = &self.bar else { return };
        let Some(ws) = bar.projects.row_of(workspace) else { return self.open_file(view, id, path, line) };
        if ws.by_repository() {
            // Beside a Terminal of the workspace, wherever in it that stands:
            // its agent is the one asked.
            let beside = Some(id).filter(|&id| bar.workspace_of(id).is_some_and(|of| of.id == ws.id)).or(ws.terminals.first().copied()).unwrap_or(0);
            let at = ws.repository(workspace).map_or_else(|| sidebar::Stand { terminal: beside, ..Bar::stands_in(ws) }, |one| Bar::stands_with(beside, one));
            let within = Within(at.folder.clone());
            return self.open_within(view, at, path, line, Some(within));
        }
        let stands = |id: &u32| bar.works_in(*id).is_some_and(|folder| std::path::Path::new(folder).starts_with(&ws.folder));
        let through = if stands(&id) { Some(id) } else { ws.terminals.iter().copied().find(stands) };
        let at = match through {
            None if id == 0 => Bar::stands_in(ws),
            _ => bar.stands_at(through.unwrap_or(id)),
        };
        let within = Within(ws.folder.clone());
        self.open_within(view, at, path, line, Some(within));
    }

    fn open_within(&mut self, view: View, at: sidebar::Stand, path: String, line: usize, within: Option<Within>) {
        self.unveil();
        // It has the keys from now, and no message in the panel.
        self.shipping.let_go();
        crate::app::talk::mentions::opened(self.connection.name(), &at.folder, &path);
        if self.return_to_file(view, &at, &path, line, within.as_ref()) {
            return;
        }
        let Some(bar) = &self.bar else { return };
        let tree = self.explorer.catalog(&self.connection, bar, &at);
        if let Some(f) = &mut self.files {
            // It is in front already, opened from elsewhere: through another
            // Terminal, or from a folder around its repository.
            if f.stand() != at && f.connection.same(&self.connection) && f.attached && f.is_file(&at.folder, &path) {
                f.terminal_focus = false;
                f.come_to(line);
                view.request_frame();
                return;
            }
            // It has something to ask, or words for a file still on its way:
            // that comes first, and is said.
            if f.path().is_some() && !f.can_switch() || f.path().is_none() && f.unsaved() {
                f.stays();
                view.request_frame();
                return;
            }
            // One that is being saved goes on with that behind its tab.
            if f.stand() == at && f.connection.same(&self.connection) && f.attached && f.is_within(within.as_ref()) && !f.saving() {
                match tree {
                    Some(catalog) => f.select(view, catalog, &path, line),
                    None => f.select_own(view, path, line),
                }
                view.request_frame();
                return;
            }
            // One of another Terminal or folder waits in its tab.
            self.park_editor();
        }
        self.files = Some(Box::new(Files::open(
            view,
            at,
            self.connection.clone(),
            (path, line),
            tree,
            within,
        )));
        self.pressed = None;
        view.request_frame();
    }

    /// A file there has something else in it now.
    pub(super) fn file_saved(&mut self, view: View, connection: &Connection, at: &sidebar::Stand) {
        self.explorer.refresh_changes(view, connection, &at.folder);
        // The panel is read again with it: the last of Git's markers may
        // have gone.
        if let Some(ws) = self.bar.as_ref().filter(|_| connection.same(&self.connection)).and_then(|bar| bar.workspace_at(at)) {
            self.shipping.files_changed(connection, &ws.id);
        }
    }

    // A project card owns all text and composition until dismissed. Losing
    // the terminal disables operations but leaves unsaved text selectable.
    pub(super) fn file_input(&mut self, view: View, event: &Event) -> bool {
        // What makes the text larger makes a picture larger that is in front.
        if let Event::Command(n) = event
            && let Some(how) = crate::app::lens::Zoom::asked(*n)
            && self.files.as_deref_mut().is_some_and(|f| f.zoom_picture(view, how))
        {
            return true;
        }
        if self.for_terminal(event) || self.for_window(event) {
            return false;
        }
        let area = self.file_area();
        // On a picture it is what "…" offers.
        if let Event::Mouse(m) = event
            && m.kind == MouseKind::Down
            && m.second()
            && self.files.as_deref().is_some_and(|f| f.picture_at(m.x, m.y))
        {
            self.more_menu(view, None);
            return true;
        }
        // A right press, or Control and a press on a Mac, over its text:
        // the menu of what can be done there.
        if let Event::Mouse(m) = event
            && m.kind == MouseKind::Down
            && m.second()
            && let Some(f) = self.files.as_deref_mut()
            && {
                f.lies_in(area, self.glyphs.scale);
                f.menu_at(m.x, m.y).is_some()
            }
        {
            f.caret_for_menu(area, self.glyphs.scale, m.x, m.y);
            view.request_frame();
            return self.context_menu(view, m.x, m.y, m.modifiers);
        }
        let Some(f) = &mut self.files else {
            return false;
        };
        f.attached = self.connection.same(&f.connection)
            && !self.connection.retired()
            && !self.connection.stale()
            && self
                .bar
                .as_ref()
                .is_some_and(|bar| bar.stands(&f.stand()));
        let (result, handled) = match event {
            Event::Wake => (f.wake(view, &mut self.recent_files), false),
            Event::Close => (f.command(Command::Quit as isize), true),
            Event::Command(n)
                if Command::numbered(*n)
                    .is_none_or(|c| c == Command::Quit || c.reach() != Reach::Document) =>
            {
                (f.command(*n), true)
            }
            Event::Mouse(_)
            | Event::Key(_)
            | Event::Paste(_)
            | Event::Marked { .. }
            | Event::Text(_)
            | Event::Drop { .. }
            | Event::Left
            | Event::Scroll(_)
            | Event::Pinch(_)
            | Event::Copy
            | Event::Command(_) => (f.input(view, event, area, self.glyphs.scale, &self.theme), true),
            _ => return false,
        };
        if std::mem::take(&mut f.saved) {
            let (connection, at) = (f.connection.clone(), f.stand());
            self.file_saved(view, &connection, &at);
        }
        let Some(f) = &mut self.files else { return handled };
        if matches!(event, Event::Copy) && std::mem::take(&mut self.copy_wanted) {
            reply_text(&view.private_pasteboard_text().unwrap_or_default())
        }
        match result {
            Outcome::Stay => {
                if matches!(event, Event::Close | Event::Command(_)) {
                    view.request_frame()
                }
                return handled;
            }
            Outcome::Close => {
                let closed = f.tab;
                self.files = None;
                self.document_closed(closed);
            }
            Outcome::Opened(previous, line) => self.document_opened(view, previous, line),
            Outcome::Command(n) => {
                // Quit has asked about this draft. Anything else leaves the
                // file in its tab.
                if Command::numbered(n) == Some(Command::Quit) {
                    self.files = None;
                } else {
                    self.set_aside();
                }
                self.handle(view, Event::Command(n));
            }
            Outcome::Ask(text) => {
                let (id, at) = (f.id, f.stand());
                let text = self.about(at.workspace.as_ref().unwrap_or(&at.folder), text);
                self.ask_agent(view, id, super::handing::Words { text, notes: None, files: Vec::new() });
            }
            Outcome::Notes(press) => {
                self.notes_pressed(view, press);
                return handled;
            }
            Outcome::Menu(under) => {
                self.more_menu(view, Some(under));
                return handled;
            }
            Outcome::Picture(file) => {
                self.copy_picture(view, file);
                return handled;
            }
            Outcome::Reveal(full) => {
                self.show_file(&full);
                return handled;
            }
            // As the tree's menu opens a file elsewhere.
            Outcome::OpenIn(under) => {
                let Some(target) = self.files.as_deref().and_then(|file| self.file_target(file)) else { return handled };
                match under {
                    Some(under) => self.editors_menu(view, target, Some(under)),
                    None => {
                        if let Some((id, ..)) = self.editor_for(false) {
                            self.open_in(view, id, target);
                        }
                    }
                }
                return handled;
            }
            Outcome::Link(url) => {
                let id = f.id;
                self.open_link(view, Some(id), &url);
                return handled;
            }
            // Only over a chat, which does it itself.
            Outcome::InFiles => return handled,
            // Beside the one that names it, in the same project.
            Outcome::File(path, line) => {
                let at = f.stand();
                self.open_within(view, at, path, line, None);
            }
        }
        native::set_pointer(Pointer::Arrow);
        view.request_frame();
        handled
    }
}
