//! Find in Project over the window: opened on the project of the tab in
//! front, put away with its words kept, and where a line found leads.
use super::*;
use crate::app::project_find::{Outcome, Place, ProjectFind};

impl Viewer {
    /// The project of the tab in front, by its workspace and the Terminal
    /// that opens its files.
    fn project_in_front(&self) -> Option<Place> {
        let bar = self.bar.as_ref()?;
        let terminal = bar.focus()?;
        let id = bar.workspace_id(terminal)?;
        let workspace = bar.projects.workspaces.iter().find(|ws| ws.id == id)?;
        let title = match self.connection.name() {
            "local" => workspace.project.clone(),
            computer => format!("{} on {computer}", workspace.project),
        };
        Some(Place { terminal, workspace: workspace.id.clone(), title })
    }

    /// ⇧⌘F: opens it on the project in front, or puts it away if it shows.
    pub(super) fn find_in_project(&mut self, view: View) {
        view.request_frame();
        if self.project_find.as_ref().is_some_and(|card| card.open) {
            self.put_project_find_away(view);
            return;
        }
        self.finding = None;
        let Some(place) = self.project_in_front() else {
            self.opening_failed(view, "Open a project to search its files.");
            return;
        };
        let connection = self.connection.clone();
        match &mut self.project_find {
            Some(card) => card.reopen(view, place, connection, None),
            None => self.project_find = Some(Box::new(ProjectFind::new(place, connection).with_words(view, None))),
        }
        self.pressed = None;
        self.forget_pointer(view);
    }

    pub(super) fn put_project_find_away(&mut self, view: View) {
        if let Some(card) = &mut self.project_find {
            card.open = false;
        }
        native::set_pointer(Pointer::Arrow);
        view.request_frame();
    }

    pub(super) fn project_find_input(&mut self, view: View, event: &Event) -> bool {
        let Some(card) = self.project_find.as_mut() else { return false };
        if let Event::Wake = event {
            if card.wake() && card.open {
                view.request_frame();
            }
            return false;
        }
        if !card.open {
            return false;
        }
        match event {
            Event::Command(number) => match Command::numbered(*number) {
                Some(Command::SelectAll) => {
                    card.select_all();
                    view.request_frame();
                    return true;
                }
                Some(Command::FindInProject) => return false,
                Some(Command::CloseTerminal) => {
                    self.put_project_find_away(view);
                    return true;
                }
                Some(Command::ClearScrollback) => return true,
                Some(Command::Bigger | Command::Smaller | Command::ActualSize) | None => return false,
                Some(_) => {
                    self.put_project_find_away(view);
                    return false;
                }
            },
            Event::Copy => {
                if let Some(text) = card.selected() {
                    let _ = view.set_pasteboard_text(text);
                }
                if std::mem::take(&mut self.copy_wanted) {
                    reply_text(&view.pasteboard_text().unwrap_or_default());
                }
                return true;
            }
            Event::Mouse(_) | Event::Key(_) | Event::Paste(_) | Event::Text(_) | Event::Marked { .. } | Event::Scroll(_) | Event::Left => {}
            Event::Drop { .. } => return true,
            _ => return false,
        }
        let (size, scale) = (self.size, self.glyphs.scale);
        let area = ProjectFind::card(size, scale);
        let outcome = card.input(view, event, area, scale);
        if let Event::Mouse(mouse) = event {
            self.pointer = card.pointer(area, scale, mouse.x, mouse.y);
        }
        view.request_frame();
        match outcome {
            Outcome::Stay => {}
            Outcome::Close => self.put_project_find_away(view),
            Outcome::Open(path, line) => {
                let terminal = card.place.terminal;
                self.put_project_find_away(view);
                if self.bar.as_ref().is_some_and(|bar| bar.has_terminal(terminal)) {
                    self.open_file(view, terminal, path, line);
                } else {
                    self.opening_failed(view, "The project’s tab was closed. Open it again to open its files.");
                }
            }
            Outcome::Editor(path, line) => {
                let root = self.bar.as_ref().and_then(|bar| bar.projects.workspaces.iter().find(|ws| ws.id == card.place.workspace)).map(|ws| ws.root.clone());
                self.put_project_find_away(view);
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
        let Some(card) = self.project_find.as_ref().filter(|card| card.open) else { return };
        let area = ProjectFind::card(self.size, self.glyphs.scale);
        // A card over the window: what floats, over its scrim.
        let mut p = crate::app::card::Paint { marks: &mut *marks, scale: self.glyphs.scale };
        crate::app::look::scrim(&mut p, self.size, &self.theme);
        crate::app::look::float(&mut p, area, crate::app::look::Float::Card, &self.theme);
        if let Some(at) = card.draw(area, self.glyphs.scale, &self.theme, marks) {
            view.set_text_cursor(at.x.max(0) as usize, at.y.max(0) as usize, at.width.max(1) as usize, at.height.max(1) as usize);
        }
    }

    pub(super) fn describe_project_find(&self) -> String {
        let Some(card) = self.project_find.as_ref().filter(|card| card.open) else { return String::new() };
        card.describe(ProjectFind::card(self.size, self.glyphs.scale), self.glyphs.scale)
    }
}
