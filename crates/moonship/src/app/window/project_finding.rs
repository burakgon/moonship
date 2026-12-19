//! Find in files in the right panel's Files (0.31): opened by ⇧⌘F or the
//! magnifier in the panel's head on the project of the tab in front, put
//! away with its words kept, and where a line found leads: its file in the
//! middle, the list staying where it is.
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

    /// ⇧⌘F, or the magnifier: Find in files in the panel's Files on the
    /// project in front, its words chosen; put away where it has the keys.
    pub(super) fn find_in_project(&mut self, view: View) {
        view.request_frame();
        let files_shown = self.bar.as_ref().is_some_and(|bar| bar.panel == sidebar::Panel::Files && bar.panel().is_some());
        if files_shown && self.project_find.as_ref().is_some_and(|find| find.open && find.keys) {
            self.put_project_find_away(view);
            return;
        }
        self.finding = None;
        let Some(place) = self.project_in_front() else {
            self.opening_failed(view, "Open a project to search its files.");
            return;
        };
        self.show_panel(view, sidebar::Panel::Files);
        let connection = self.connection.clone();
        match &mut self.project_find {
            Some(find) => find.reopen(view, place, connection, None),
            None => self.project_find = Some(Box::new(ProjectFind::new(place, connection).with_words(view, None))),
        }
        self.explorer.focused = false;
        self.pressed = None;
        self.forget_pointer(view);
    }

    pub(super) fn put_project_find_away(&mut self, view: View) {
        if let Some(find) = &mut self.project_find {
            (find.open, find.keys) = (false, false);
        }
        native::set_pointer(Pointer::Arrow);
        view.request_frame();
    }

    /// Where Find in files is, while it shows: under the head of the
    /// panel's Files.
    fn find_area(&self) -> Option<Rect> {
        let bar = self.bar.as_ref().filter(|bar| bar.panel == sidebar::Panel::Files)?;
        let panel = bar.panel_area()?;
        self.project_find.as_ref().filter(|find| find.open)?;
        Some(self.explorer.find_area(panel, self.glyphs.scale))
    }

    pub(super) fn project_find_input(&mut self, view: View, event: &Event) -> bool {
        let Some(find) = self.project_find.as_mut() else { return false };
        if let Event::Wake = event {
            if find.wake(view) && find.open {
                view.request_frame();
            }
            return false;
        }
        let Some(area) = self.find_area() else { return false };
        let Some(find) = self.project_find.as_mut() else { return false };
        // A press elsewhere takes the keys from it, and goes on.
        if let Event::Mouse(mouse) = event
            && !area.contains(mouse.x, mouse.y)
            && find.held_none()
        {
            if mouse.kind == MouseKind::Down && std::mem::take(&mut find.keys) {
                view.request_frame();
            }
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
        }
        view.request_frame();
        match outcome {
            Outcome::Stay => {}
            Outcome::Close => self.put_project_find_away(view),
            Outcome::Open(path, line) => {
                let terminal = find.place.terminal;
                // The file takes the keys; the list stays.
                find.keys = false;
                if self.bar.as_ref().is_some_and(|bar| bar.has_terminal(terminal)) {
                    self.open_file(view, terminal, path, line);
                } else {
                    self.opening_failed(view, "The project’s tab was closed. Open it again to open its files.");
                }
            }
            Outcome::Editor(path, line) => {
                let root = self.bar.as_ref().and_then(|bar| bar.projects.workspaces.iter().find(|ws| ws.id == find.place.workspace)).map(|ws| ws.root.clone());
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
        if let Some(at) = find.draw(area, self.glyphs.scale, &self.theme, marks) {
            view.set_text_cursor(at.x.max(0) as usize, at.y.max(0) as usize, at.width.max(1) as usize, at.height.max(1) as usize);
        }
    }

    pub(super) fn describe_project_find(&self) -> String {
        let (Some(area), Some(find)) = (self.find_area(), self.project_find.as_ref()) else { return String::new() };
        find.describe(area, self.glyphs.scale)
    }
}
