use super::*;
use crate::app::files::{Files, Outcome};

impl Viewer {
    pub(super) fn open_file(&mut self, view: View, id: u32, initial: Option<(String, usize)>) {
        let Some(bar) = &self.bar else { return };
        let folder = bar.works_in(id).unwrap_or_default().to_owned();
        self.files = Some(Box::new(Files::open(
            view,
            id,
            folder,
            self.connection.clone(),
            initial,
        )));
        self.pressed = None;
        view.request_frame();
    }

    // A project card owns all text and composition until dismissed. Losing
    // the terminal disables operations but leaves unsaved text selectable.
    pub(super) fn file_input(&mut self, view: View, event: &Event) -> bool {
        let Some(f) = &mut self.files else {
            return false;
        };
        f.attached = self.connection.same(&f.connection)
            && !self.connection.retired()
            && !self.connection.stale()
            && self.bar.as_ref().is_some_and(|bar| {
                bar.has_terminal(f.id) && bar.works_in(f.id).unwrap_or_default() == f.folder
            });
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
                        if !matches!(
                            Command::numbered(*n),
                            Some(Command::SelectAll | Command::CloseTerminal)
                        ) =>
                    {
                        return true;
                    }
                    _ => return false,
                }
            }
        }
        let (result, handled) = match event {
            Event::Wake => (f.wake(view, &mut self.recent_files), false),
            Event::Close => (f.command(view, Command::Quit as isize), true),
            Event::Command(n)
                if !matches!(
                    Command::numbered(*n),
                    Some(
                        Command::OpenFile
                            | Command::CloseTerminal
                            | Command::Find
                            | Command::FindNext
                            | Command::FindPrevious
                            | Command::SelectAll
                            | Command::PageUp
                            | Command::PageDown
                    )
                ) =>
            {
                (f.command(view, *n), true)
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
            | Event::Command(_) => (
                f.input(view, event, self.size, self.glyphs.scale, &self.theme),
                true,
            ),
            _ => return false,
        };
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
            Outcome::Close => self.files = None,
            Outcome::Command(n) => {
                self.files = None;
                self.handle(view, Event::Command(n));
            }
            Outcome::Draft(provider, text) => {
                let mut prompt = Prompt::provider(f.id, provider, &f.folder);
                prompt.source = Some(crate::app::changes::Origin {
                    id: f.id,
                    folder: f.folder.clone(),
                    connection: f.connection.clone(),
                });
                prompt.type_in(&text);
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
