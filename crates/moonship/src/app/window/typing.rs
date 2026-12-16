//! What a key means where text has the keyboard, and where it has not.
use super::*;
use crate::app::{files::Files, text_keys};

impl Viewer {
    /// What a key is to the window. Text answers some keys that the menus,
    /// or AppKit, have everywhere else ([`native::for_text`]), and on a Mac
    /// it answers ⌃N and ⌃P as it does Down and Up, as does a list that
    /// text filters. None is a key that does nothing here.
    pub(super) fn meant(&self, event: Event) -> Option<Event> {
        let Event::Key(key) = event else { return Some(event) };
        if key.kind != Some(KeyKind::Down) {
            return Some(Event::Key(key));
        }
        if let Some(arrow) = text_keys::arrow(&key)
            && self.typing()
        {
            return Some(Event::Key(arrow));
        }
        if !native::for_text(&key) || self.typing() {
            return Some(Event::Key(key));
        }
        match key.menu {
            Some(command) => Some(Event::Command(command)),
            // A program in a Terminal gets it on Linux; AppKit keeps it.
            None => (cfg!(target_os = "linux") || self.reading()).then_some(Event::Key(key)),
        }
    }

    /// Text typed or pasted goes in the field of the card in front or of the
    /// find bar, and no further. Whether there is one.
    pub(super) fn enter(&mut self, view: View, text: &str, pasted: bool) -> bool {
        if let Some(screen) = &mut self.screen {
            if screen.filter_choices(text) || screen.type_in(text, pasted) {
                self.lay_out_settings();
                view.request_frame();
            }
            return true;
        }
        let line = text.lines().next().unwrap_or_default().chars().filter(|c| !c.is_control());
        if let Some(switcher) = &mut self.switching {
            let text = switcher.text.chars().chain(line).collect();
            switcher.set_text(text);
            view.request_frame();
            return true;
        }
        if let Some(renaming) = &mut self.renaming {
            renaming.type_in(text, pasted);
            view.request_frame();
            return true;
        }
        let Some(pane) = self.panes.get_mut(self.focused) else { return false };
        if pane.copying() {
            pane.copy_typed(view, text.to_owned(), pasted);
            return true;
        }
        if pane.finding().is_none() {
            return false;
        }
        pane.edit_finding(view, |field| field.insert(text, pasted));
        true
    }

    /// Whether text has the keyboard. It asks what is in front in the order
    /// [`Viewer::handle`] gives it a key.
    fn typing(&self) -> bool {
        let scale = self.glyphs.scale;
        if self.confirmation.is_some() || self.notes.is_some() || self.opening() {
            return false;
        }
        let choosing = self.workspaces.as_ref().filter(|w| w.visible);
        if self.pages.visible() && choosing.is_none() {
            return self.page_scene().is_some_and(|page| page.cursor.is_some());
        }
        if !self.blocking_dialog() && (self.explorer.searching() || self.services.typing()) {
            return true;
        }
        if let Some(file) = self.file_with_keys() {
            return file.typing();
        }
        if let Some(inbox) = self.inbox.as_ref().filter(|i| i.visible) {
            return inbox.typing(self.main_workspace(), scale, &self.theme);
        }
        if let Some(choosing) = choosing {
            return self.bar.as_ref().is_some_and(|bar| choosing.typing(bar, self.size, scale, &self.theme));
        }
        if let Some(changes) = &self.changes {
            return changes.typing(self.review_surface(), scale, &self.theme);
        }
        if let Some(computers) = &self.computers {
            return computers.typing();
        }
        if self.hooking.is_some() || self.closing.is_some() {
            return false;
        }
        if let Some(screen) = &self.screen {
            return screen.typing().is_some();
        }
        if let Some(switcher) = &self.switching {
            return switcher.details.is_none();
        }
        if let Some(renaming) = &self.renaming {
            return renaming.message.as_ref().is_none_or(|m| !m.picking());
        }
        self.bar.as_ref().is_some_and(|bar| self.chats.typing(&self.connection, bar))
            || self.panes.get(self.focused).and_then(Pane::says).is_some_and(|says| says.text.is_some())
    }

    /// Whether the keyboard moves through text that nothing can be typed
    /// in: a preview, or a Terminal in copy mode.
    fn reading(&self) -> bool {
        match self.file_with_keys() {
            Some(file) => file.reading(),
            None => !self.tool_in_front()
                && self.changes.is_none()
                && self.panes.get(self.focused).is_some_and(Pane::copying),
        }
    }

    /// The file in front, unless a Terminal beside it has the keyboard.
    fn file_with_keys(&self) -> Option<&Files> {
        let key = Event::Key(native::Key::default());
        self.files.as_deref().filter(|file| !file.suspended && !self.for_terminal(&key))
    }
}
