//! What a key means where text has the keyboard, and where it has not.
use super::*;
use crate::app::{files::Files, text_keys};

impl Viewer {
    /// What a key is to the window. Text answers some keys that the menus,
    /// or AppKit, have everywhere else ([`native::for_text`]), and on a Mac
    /// it answers ⌃N and ⌃P as it does Down and Up, as does a list that
    /// text filters. A key of the window that the menus do not know, told by
    /// its place on the keyboard, is its command wherever theirs are: over a
    /// page, in a field. None is a key that does nothing here, as one that puts
    /// a row away and is still held down.
    pub(super) fn meant(&self, view: View, event: Event) -> Option<Event> {
        let once = |number: isize| Command::numbered(number).is_some_and(super::tidying::puts_away);
        let Event::Key(key) = event else {
            return Some(event).filter(|event| !matches!(event, Event::Command(number) if once(*number) && view.repeats()));
        };
        if key.kind != Some(KeyKind::Down) {
            return Some(Event::Key(key));
        }
        if let Some(arrow) = text_keys::arrow(&key)
            && self.typing()
        {
            return Some(Event::Key(arrow));
        }
        if !native::for_text(&key) {
            // A key being set in Settings is no command yet, and the one
            // that talks may be held.
            let setting = self.screen.as_ref().and_then(|card| card.keys.as_ref()).is_some_and(|page| page.recording());
            let command = shortcut_of(&key).filter(|command| self.bar.is_some() && !key.composing && !setting && !(*command == Command::Talk && crate::app::voice::is_held(&key)));
            if key.repeat && command.is_some_and(|command| once(command as isize)) {
                return None;
            }
            return Some(command.map_or(Event::Key(key), |command| Event::Command(command as isize)));
        }
        if self.typing() {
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
        self.chat_find(view, None);
        true
    }

    /// Whether text has the keyboard. It asks what is in front in the order
    /// [`Viewer::handle`] gives it a key.
    pub(super) fn typing(&self) -> bool {
        if self.confirmation.is_some() || self.notes.is_some() || self.opening() || self.setting_up.is_some() || self.list_has_keys() {
            return false;
        }
        if let Some(screen) = &self.screen {
            // The computer form over Settings has the keys before it.
            if self.over_settings() == Some(setting_card::Over::Computer) {
                return self.computers.as_ref().is_some_and(|card| card.typing());
            }
            // So have the pages it shows in its place, and a project's
            // actions over it.
            return screen.typing() || self.page_typing();
        }
        if self.starting.choosing() || self.writes() && !self.panel_has_keys() || self.pull_request.is_some() || self.finding.is_some() || self.recents.card.is_some() || self.agent_picker.is_some() || self.agents_card.is_some() || self.tasks_page.is_some() || self.pulls_page.is_some() || self.tidying.asks_until() || self.page_typing() {
            return true;
        }
        if !self.chrome_blocked() && (self.explorer.searching() || self.devices_have_keys()) {
            return true;
        }
        if self.writing_message() && !self.card_in_front() {
            return true;
        }
        if self.pull_has_keys() {
            return self.pull_page.as_ref().is_some_and(|page| page.text_has_keys());
        }
        if let Some(file) = self.file_with_keys() {
            return file.typing();
        }
        if let Some(changes) = &self.changes {
            return changes.typing();
        }
        if let Some(computers) = &self.computers {
            return computers.typing();
        }
        if self.renaming.is_some() {
            return true;
        }
        self.bar.as_ref().is_some_and(|bar| self.talks.typing(&self.connection, bar))
            || self.panes.get(self.focused).and_then(Pane::says).is_some_and(|says| says.text.is_some())
    }

    /// Whether a field has it of a page that also stands in Settings
    /// (Projects, Agents, MCP Servers, the browser's), of a project's
    /// actions, or of the
    /// elements pointed at.
    pub(super) fn page_typing(&self) -> bool {
        self.projects_page.as_ref().is_some_and(|page| page.typing())
            || self.agents_card.as_ref().is_some_and(|page| page.typing())
            || self.desk.page.as_ref().is_some_and(|page| page.typing())
            || self.browser_card_typing()
            || self.mcp_page.typing()
    }

    /// Whether the keyboard moves through what nothing is typed in: What's
    /// New, the list, the files of the right panel, a preview, or a Terminal
    /// in copy mode.
    fn reading(&self) -> bool {
        if self.notes.is_some() {
            return self.confirmation.is_none();
        }
        if self.list_has_keys() || self.explorer.focused && self.panel_has_keys() && !self.card_in_front() {
            return true;
        }
        match self.file_with_keys() {
            Some(file) => file.reading(),
            None => !self.starting.writing()
                && !self.tool_in_front()
                && self.changes.is_none()
                && self.panes.get(self.focused).is_some_and(Pane::copying),
        }
    }

    /// The file in front, unless a Terminal beside it has the keyboard.
    pub(super) fn file_with_keys(&self) -> Option<&Files> {
        let key = Event::Key(native::Key::default());
        self.files.as_deref().filter(|_| !self.for_terminal(&key))
    }
}
