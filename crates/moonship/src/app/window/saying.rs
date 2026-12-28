//! Talking into what is neither a chat nor a Terminal, as the window has it:
//! the fields for the message of a commit, a pull request and its comments,
//! and a note on a line, and what is looked for in a conversation. A field is
//! found by its number wherever it is by the time its words come: of another
//! workspace, in a tab behind, under a card.
use super::*;
use crate::app::{
    multiline::Editor,
    voice::{self as talking, Target, fields::{Hears, Took}},
};

/// Where in the window a field is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Place {
    /// The form of a new pull request.
    Request,
    /// The message of a commit, in the panel.
    Message,
    /// The page of a pull request.
    Page,
    File,
    Changes,
    /// A page or a document that is not in front.
    Behind,
}

impl Viewer {
    /// Which of them has the keys, asked in the order of
    /// [`Viewer::typing`].
    fn place_with_keys(&self) -> Option<Place> {
        if self.confirmation.is_some() || self.notes.is_some() || self.opening() || self.setting_up.is_some() || self.screen.is_some() {
            return None;
        }
        if self.starting.choosing() || self.writes() && !self.panel_has_keys() {
            return None;
        }
        if self.pull_request.is_some() {
            return Some(Place::Request);
        }
        if self.finding.is_some() || self.agent_picker.is_some() || self.middle_open() || self.tidying.asks_until() || self.page_typing() {
            return None;
        }
        if self.writing_message() && !self.card_in_front() {
            return Some(Place::Message);
        }
        if self.pull_has_keys() {
            return Some(Place::Page);
        }
        if self.card_in_front() || self.panel_has_keys() {
            return None;
        }
        match self.file_with_keys() {
            Some(_) => Some(Place::File),
            None => self.changes.as_ref().map(|_| Place::Changes),
        }
    }

    /// Each place in this window with fields one can talk into.
    fn said_places(&mut self) -> Vec<(Place, &mut dyn Hears)> {
        let mut all: Vec<(Place, &mut dyn Hears)> = Vec::new();
        all.extend(self.pull_request.iter_mut().map(|form| (Place::Request, form as &mut dyn Hears)));
        all.push((Place::Message, &mut self.shipping));
        all.extend(self.pull_page.iter_mut().map(|page| (Place::Page, page as &mut dyn Hears)));
        all.extend(self.files.iter_mut().map(|file| (Place::File, &mut **file as &mut dyn Hears)));
        all.extend(self.changes.iter_mut().map(|changes| (Place::Changes, changes as &mut dyn Hears)));
        all.extend(self.pull_pages.iter_mut().map(|page| (Place::Behind, page as &mut dyn Hears)));
        all.extend(self.editors.hear().map(|one| (Place::Behind, one)));
        all
    }

    /// The field that has the keys, where it is one of these.
    pub(super) fn field_with_keys(&mut self) -> Option<Target> {
        let place = self.place_with_keys()?;
        self.said_places().into_iter().filter(|(at, _)| *at == place).find_map(|(_, place)| {
            let (named, mut found) = (place.named(), None);
            place.each(&mut |editor, keys| {
                if !keys {
                    return Took::No;
                }
                found = Some(Target::Field(editor.number, named));
                Took::Seen
            });
            found
        })
    }

    /// What is looked for in the Pane in front, where that has the keys.
    pub(super) fn find_with_keys(&self) -> Option<Target> {
        let pane = self.panes.get(self.focused).filter(|pane| pane.finding().is_some() && !pane.copying())?;
        Some(Target::Find(self.connection.clone(), pane.id))
    }

    /// Finds the field of this number, and does `with` it what is to be done
    /// there: where it is, if it is still in this window.
    fn said_into(&mut self, number: u64, with: &mut dyn FnMut(&mut Editor) -> Took) -> Option<Place> {
        let mut take = |editor: &mut Editor, _: bool| if editor.number == number { with(editor) } else { Took::No };
        self.said_places().into_iter().find_map(|(at, place)| place.each(&mut take).then_some(at))
    }

    /// Does `with` the field words go in what is to be done there, if it is
    /// still there. Whether it was.
    pub(super) fn voice_into(&mut self, target: &Target, with: &mut dyn FnMut(&mut Editor) -> Took) -> bool {
        match target {
            Target::Chat(route, id) => self.talks.hears_in(route, *id).map(with).is_some(),
            Target::NewWork(draft) => self.starting.card_with(*draft).map(|card| with(&mut card.composer.editor)).is_some(),
            Target::Field(number, _) => self.said_into(*number, with).is_some(),
            Target::Terminal(..) | Target::Find(..) | Target::Test => false,
        }
    }

    /// Whether the field that is talked into has gone: closed, or with its
    /// workspace to another window.
    pub(super) fn voice_field_gone(&mut self) -> bool {
        match self.voice.target().cloned() {
            Some(target @ Target::Field(..)) => !self.voice_into(&target, &mut |_| Took::Seen),
            Some(Target::Find(route, id)) => self.finds_in(&route, id).is_none(),
            _ => false,
        }
    }

    /// Whether something lies over the field that is talked into and its
    /// level, so that a press there is not for that.
    pub(super) fn voice_field_covered(&mut self) -> bool {
        let Some(&Target::Field(number, _)) = self.voice.shown.as_ref() else { return self.voice_covered() };
        match self.said_into(number, &mut |_| Took::Seen) {
            Some(Place::Request) => self.confirmation.is_some() || self.screen.is_some(),
            Some(Place::Behind) | None => true,
            Some(_) => self.card_in_front() || self.middle_open() || self.usage_popover.is_some(),
        }
    }

    /// The Pane of this window in which something is looked for, by its
    /// Terminal.
    fn finds_in(&self, route: &Connection, id: u32) -> Option<usize> {
        self.panes.iter().position(|pane| pane.id == id && pane.finding().is_some() && !pane.copying()).filter(|_| route.same(&self.connection))
    }

    /// What was said is looked for, without the full stop it ends with as
    /// words said do. Whether it fits; none where nothing is looked for there
    /// any more.
    pub(super) fn said_into_find(&mut self, view: View, route: &Connection, id: u32, text: &str) -> Option<bool> {
        let index = self.finds_in(route, id)?;
        let text = text.trim_end_matches(['.', ',', '!', '?', '…']);
        let mut fits = true;
        self.panes[index].edit_finding(view, |field| {
            let start = field.selection().map_or(field.cursor, |(start, _)| start);
            let (lead, _) = talking::words::spacing(field.value.get(..start).unwrap_or_default(), text, "");
            fits = field.insert(&format!("{lead}{text}"), false);
            fits
        });
        if index == self.focused {
            self.chat_find(view, None);
        }
        Some(fits)
    }

    /// The words stand in the field of this number, and what was asked for
    /// there while they were said is done: Return is pressed in it, with the
    /// keys that ask for it. Whether it could be.
    pub(super) fn said_goes_on(&mut self, view: View, number: u64, held: usize) -> bool {
        let primary = if cfg!(target_os = "linux") { modifiers::CONTROL } else { modifiers::COMMAND };
        let enter = Event::Key(native::Key { kind: Some(KeyKind::Down), code: 0x24, modifiers: primary | held, ..native::Key::default() });
        match self.said_into(number, &mut |_| Took::Keys) {
            Some(Place::Request) => self.request_input(view, &enter),
            Some(Place::Message) => {
                let pressed = self.shipping.after_words(view);
                self.shipped_press(view, pressed);
                true
            }
            Some(Place::Page) => {
                let had = std::mem::replace(&mut self.pull_focus, true);
                let took = self.pull_has_keys() && self.pull_page_input(view, &enter);
                self.pull_focus = had;
                took
            }
            Some(Place::File) => {
                let had = self.files.as_mut().map(|file| std::mem::replace(&mut file.terminal_focus, false));
                let took = self.file_input(view, &enter);
                if let (Some(had), Some(file)) = (had, &mut self.files) {
                    file.terminal_focus = had;
                }
                took
            }
            Some(Place::Changes) => self.changes_input(view, &enter),
            Some(Place::Behind) | None => false,
        }
    }

    /// Something in a field waits for what is being said into it: talking
    /// ends for it.
    pub(super) fn said_waits(&mut self, view: View) {
        let Some(held) = talking::fields::waits() else { return };
        let now = Instant::now();
        self.voice.waited_for(held, now);
        self.voice_after(view, now);
        view.request_frame();
    }
}
