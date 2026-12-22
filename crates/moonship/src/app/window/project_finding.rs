//! Find in Files, the right panel's third tab: opened by ⇧⌘F or the tab on
//! the project of the tab in front, put away with its words kept, and where
//! a line found leads: its file in the middle, the list staying where it is.
use super::*;
use crate::app::project_find::{Outcome, Place, ProjectFind};

impl Viewer {
    /// The project of the tab in front, by its workspace and the Terminal
    /// that opens its files.
    fn project_in_front(&self) -> Option<Place> {
        let bar = self.bar.as_ref()?;
        let terminal = bar.focus()?;
        Place::of(&bar.projects, bar.workspace_id(terminal)?, terminal, self.connection.name())
    }

    /// The computer in front may have told its projects just now: what was
    /// asked of one before that is looked for. And where another project
    /// came in front, the tab is of that one, as Changes and Files beside it
    /// are: nothing is replaced, or opened, in one that is out of sight.
    pub(super) fn project_find_follows(&mut self, view: View) {
        let place = self.find_area().is_some().then(|| self.project_in_front()).flatten();
        if let (Some(find), Some(bar)) = (&mut self.project_find, &self.bar) {
            let told = find.follow(view, &bar.projects, &self.connection);
            let moved = place.is_some_and(|place| find.go_to(view, place, &self.connection));
            if told || moved {
                view.request_frame();
            }
        }
    }

    /// ⇧⌘F: Find in Files on the project in front, its words chosen; put
    /// away where it has the keys.
    pub(super) fn find_in_project(&mut self, view: View) {
        view.request_frame();
        let shown = self.bar.as_ref().is_some_and(|bar| bar.panel == sidebar::Panel::FindInFiles && bar.panel().is_some());
        if shown && self.project_find.as_ref().is_some_and(|find| find.keys) {
            self.put_project_find_away(view);
            return;
        }
        self.open_project_find(view);
    }

    /// The panel's tab, pressed: Find in Files on the project in front,
    /// its words chosen, as ⇧⌘F opens it.
    pub(super) fn open_project_find(&mut self, view: View) {
        view.request_frame();
        self.finding = None;
        let Some(place) = self.project_in_front() else {
            self.opening_failed(view, "Open a project to search its files.");
            return;
        };
        self.show_panel(view, sidebar::Panel::FindInFiles);
        let connection = self.connection.clone();
        match &mut self.project_find {
            Some(find) => find.reopen(view, place, connection, None),
            None => self.project_find = Some(Box::new(ProjectFind::new(place, connection).with_words(view, None))),
        }
        self.explorer.focused = false;
        self.pressed = None;
        self.forget_pointer(view);
    }

    /// Puts it away with its words kept: the files come back in its
    /// place, as they were before it was asked for.
    pub(super) fn put_project_find_away(&mut self, view: View) {
        if let Some(find) = &mut self.project_find {
            find.keys = false;
        }
        if let Some(bar) = &mut self.bar
            && bar.panel == sidebar::Panel::FindInFiles
        {
            bar.panel = sidebar::Panel::Files;
        }
        native::set_pointer(Pointer::Arrow);
        view.request_frame();
    }

    /// Where Find in Files is while its tab shows: the panel under its
    /// tabs, its field a little under them.
    fn find_area(&self) -> Option<Rect> {
        let bar = self.bar.as_ref().filter(|bar| bar.panel == sidebar::Panel::FindInFiles)?;
        let panel = bar.panel_area()?;
        self.project_find.as_ref()?;
        let top = (12. * self.glyphs.scale).round() as i32;
        Some(Rect { y: panel.y + top, height: (panel.height - top).max(0), ..panel })
    }

    pub(super) fn project_find_input(&mut self, view: View, event: &Event) -> bool {
        if let Event::Wake = event {
            let shown = self.find_area().is_some();
            if let Some(find) = self.project_find.as_mut()
                && find.wake(view)
                && shown
            {
                view.request_frame();
            }
            return false;
        }
        if self.project_find.is_none() {
            return false;
        }
        // Settings, or a card that has its events after this, has what is
        // pressed, typed and chosen, also where it covers the panel.
        if (self.screen.is_some() || self.computers.is_some() || self.hooking.is_some()) && !matches!(event, Event::Left) {
            return false;
        }
        let Some(area) = self.find_area() else { return false };
        // A press can come before the wake that follows another project.
        self.project_find_follows(view);
        let Some(find) = self.project_find.as_mut() else { return false };
        // A press elsewhere takes the keys from it, and goes on; one on the
        // panel's edge is the window's, and leaves them. A drag that began
        // elsewhere is not its own where it comes over it, nor is its end.
        let edge = |x, y| self.bar.as_ref().is_some_and(|bar| bar.panel_grip(x, y));
        if let Event::Mouse(mouse) = event
            && find.held_none()
            && (!area.contains(mouse.x, mouse.y) || edge(mouse.x, mouse.y) || matches!(mouse.kind, MouseKind::Dragged | MouseKind::Up))
        {
            if mouse.kind == MouseKind::Down && !edge(mouse.x, mouse.y) && std::mem::take(&mut find.keys) {
                view.request_frame();
            }
            return false;
        }
        // The wheel turns what the pointer is over, not what has the keys.
        if let Event::Scroll(scroll) = event
            && !area.contains(scroll.x, scroll.y)
        {
            return false;
        }
        match event {
            Event::Command(number) if find.keys => match Command::numbered(*number) {
                Some(Command::SelectAll) => {
                    find.select_all();
                    view.request_frame();
                    return true;
                }
                Some(Command::CloseTerminal) => {
                    self.put_project_find_away(view);
                    return true;
                }
                _ => return false,
            },
            Event::Copy if find.keys => {
                if let Some(text) = find.selected() {
                    let _ = view.set_pasteboard_text(text);
                }
                if std::mem::take(&mut self.copy_wanted) {
                    reply_text(&view.pasteboard_text().unwrap_or_default());
                }
                return true;
            }
            Event::Key(_) | Event::Paste(_) | Event::Text(_) | Event::Marked { .. } if find.keys => {}
            Event::Mouse(_) | Event::Scroll(_) | Event::Left => {}
            _ => return false,
        }
        let scale = self.glyphs.scale;
        let outcome = find.input(view, event, area, scale);
        if let Event::Mouse(mouse) = event {
            self.pointer = find.pointer(area, scale, mouse.x, mouse.y);
            if mouse.kind == MouseKind::Moved {
                view.tool_tip(find.tip(area, scale, mouse.x, mouse.y).as_deref());
            }
        }
        view.request_frame();
        match outcome {
            Outcome::Stay => {}
            Outcome::Close => self.put_project_find_away(view),
            Outcome::Open(path, line) => {
                let (terminal, workspace, root) = (find.place.terminal, find.place.workspace.clone(), find.root());
                let here = find.is_on(&self.connection);
                // The file takes the keys; the list stays.
                find.keys = false;
                if here && self.bar.as_ref().is_some_and(|bar| bar.has_terminal(terminal)) {
                    self.open_file_of(view, &workspace, terminal, root, path, line);
                } else {
                    self.opening_failed(view, "The project’s tab was closed. Open it again to open its files.");
                }
            }
            Outcome::Editor(path, line) => {
                let folder = || self.bar.as_ref().and_then(|bar| bar.projects.find(&find.place.workspace)).map(|ws| ws.folder.clone());
                let root = find.root().or_else(folder).filter(|_| find.is_on(&self.connection));
                self.open_found_in_editor(view, root, &path, line);
            }
        }
        true
    }

    /// A line found, in the person's own editor: the one Open In used last
    /// where it opens a file, else the first found (`window/actions.rs`),
    /// over SSH for a file of another computer where the editor can.
    fn open_found_in_editor(&mut self, view: View, root: Option<String>, path: &str, line: usize) {
        let Some(root) = root else { return };
        let Some(full) = std::path::Path::new(&root).join(path).to_str().map(str::to_owned) else { return };
        let target = crate::app::editors::Target { path: full, line: u32::try_from(line).ok(), folder: false, root: Some(root) };
        match self.editor_for(false) {
            Some((id, ..)) => self.open_in(view, id, target),
            None if self.connection.remote() => self.opening_failed(view, "No editor here opens a file of another computer: VS Code, Cursor and Zed do, over SSH. Return opens it here."),
            None => self.opening_failed(view, "No editor was found on this computer. Return opens it here."),
        }
    }

    pub(super) fn draw_project_find(&self, view: View, marks: &mut Vec<Mark<'_>>) {
        let (Some(area), Some(find)) = (self.find_area(), self.project_find.as_ref()) else { return };
        // What is in front takes the keys, and shows that: one field alone
        // has the caret.
        let keys = find.keys && !self.tool_in_front();
        if let Some(at) = find.draw(area, self.glyphs.scale, &self.theme, keys, marks) {
            view.set_text_cursor(at.x.max(0) as usize, at.y.max(0) as usize, at.width.max(1) as usize, at.height.max(1) as usize);
        }
    }

    pub(super) fn describe_project_find(&self) -> String {
        let (Some(area), Some(find)) = (self.find_area(), self.project_find.as_ref()) else { return String::new() };
        find.describe(area, self.glyphs.scale)
    }
}
