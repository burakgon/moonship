use super::*;
use crate::app::files::{Files, Outcome};
use crate::app::menus::Reach;

impl Viewer {
    pub(super) fn file_area(&self) -> Rect {
        if self.files.as_ref().is_some_and(|f| f.picking()) {
            Rect {
                x: 0,
                y: 0,
                width: self.size.0 as i32,
                height: self.size.1 as i32,
            }
        } else {
            self.bar
                .as_ref()
                .map(Bar::file_area)
                .unwrap_or_else(|| self.main_workspace())
        }
    }

    pub(super) fn open_file(&mut self, view: View, id: u32, initial: Option<(String, usize)>) {
        if let Some((path, line)) = &initial
            && self.return_to_file(view, id, path, *line)
        {
            return;
        }
        let Some(bar) = &self.bar else { return };
        let folder = bar.works_in(id).unwrap_or_default().to_owned();
        let tree = self.explorer.catalog(&self.connection, bar, id);
        if let Some(f) = &mut self.files {
            if f.id == id
                && f.folder == folder
                && f.connection.same(&self.connection)
                && let Some(catalog) = tree
            {
                f.select(
                    view,
                    catalog,
                    &self.recent_files,
                    initial.as_ref().map(|(path, line)| (path.as_str(),*line)),
                );
                view.request_frame();
            }
            return;
        }
        self.files = Some(Box::new(Files::open(
            view,
            id,
            folder,
            self.connection.clone(),
            initial,
            tree.map(|c| (c, &self.recent_files)),
        )));
        self.pressed = None;
        view.request_frame();
    }

    // A project card owns all text and composition until dismissed. Losing
    // the terminal disables operations but leaves unsaved text selectable.
    pub(super) fn file_input(&mut self, view: View, event: &Event) -> bool {
        if self.for_terminal(event) || self.for_window(event) {
            return false;
        }
        let area = self.file_area();
        let Some(f) = &mut self.files else {
            return false;
        };
        f.attached = self.connection.same(&f.connection)
            && !self.connection.retired()
            && !self.connection.stale()
            && self
                .bar
                .as_ref()
                .is_some_and(|bar| bar.has_terminal(f.id) && bar.works_in(f.id).unwrap_or_default() == f.folder);
        if f.suspended {
            if self.renaming.is_none() {
                f.suspended = false;
                view.request_frame();
            } else {
                match event {
                    Event::Close => {
                        f.suspended = false;
                        self.renaming = None
                    }
                    Event::Command(n) if Command::numbered(*n) == Some(Command::Quit) => {
                        f.suspended = false;
                        self.renaming = None
                    }
                    Event::Command(n)
                        if !matches!(Command::numbered(*n), Some(Command::SelectAll | Command::CloseTerminal)) =>
                    {
                        return true;
                    }
                    _ => return false,
                }
            }
        }
        let (result, handled) = match event {
            Event::Wake => (f.wake(view, &mut self.recent_files), false),
            Event::Close => (f.command(Command::Quit as isize), true),
            Event::Command(n)
                if Command::numbered(*n)
                    .is_none_or(|c| c == Command::Quit || c != Command::OpenFile && c.reach() != Reach::Document) =>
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
            | Event::Copy
            | Event::Command(_) => (f.input(view, event, area, self.glyphs.scale, &self.theme), true),
            _ => return false,
        };
        if std::mem::take(&mut f.saved) {
            self.explorer.refresh_changes(view, &f.connection, &f.folder);
        }
        if matches!(event, Event::Copy) && std::mem::take(&mut self.copy_wanted) {
            reply_text(&view.pasteboard_text().unwrap_or_default())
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
            Outcome::Selected(path, line) => {
                let id = f.id;
                if !self.return_to_file(view, id, &path, line) && let Some(f) = &mut self.files {
                    f.open_path(view, path, line);
                }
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
            Outcome::Draft(provider, text) => {
                let mut prompt = Prompt::provider(f.id, provider, &f.folder);
                prompt.source = Some(crate::app::changes::Origin {
                    id: f.id,
                    folder: f.folder.clone(),
                    connection: f.connection.clone(),
                });
                prompt.type_in(&text, false);
                let waker = view.waker();
                prompt
                    .message
                    .as_mut()
                    .unwrap()
                    .load(self.connection.clone(), move || waker.wake());
                self.renaming = Some(prompt);
            }
        }
        native::set_pointer(Pointer::Arrow);
        view.request_frame();
        handled
    }
}
